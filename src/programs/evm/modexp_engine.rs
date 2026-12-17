//! Complete funded MODEXP witness assembly. All arithmetic advice is written
//! through actual components and certified by actual product/remainder frames.
use super::{
    copy::{self, MemoryWord},
    modexp::{self, AdmissionJob},
    validate,
    wide_products::{self, ProductJob},
    wide_rect_products::RectProductJob,
    wide_remainder::{self, RectRemainderJob, RemainderJob},
};
use crate::{Error, ErrorPath, Result, dsl::Program};
use num_bigint::BigUint;
use serde::Serialize;
use std::{borrow::Cow, collections::BTreeMap};

type Key = (u64, u64, u64);
fn invalid(reason: impl Into<Cow<'static, str>>) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}
fn key(word: &MemoryWord) -> Key {
    (word.namespace, word.owner, word.index)
}
fn record(word: &MemoryWord) -> Vec<u64> {
    let mut t = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    t.extend(word.value);
    t
}
fn canonical(tuple: &[u64]) -> Vec<u64> {
    let mut result = tuple.to_vec();
    result.resize(64, 0);
    result
}
fn from_record(tuple: &[u64]) -> MemoryWord {
    MemoryWord {
        namespace: tuple[1],
        owner: tuple[2],
        index: tuple[3],
        timestamp: tuple[4],
        value: tuple[5..9].try_into().unwrap(),
    }
}

#[derive(Serialize)]
pub struct EngineReport {
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub operand_lengths: Option<[u64; 3]>,
    pub quoted_gas: Option<u64>,
    pub output: Vec<u8>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
    pub component_visits: BTreeMap<String, usize>,
}
pub struct EngineExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: EngineReport,
}
struct Machine<'a> {
    program: &'a Program,
    names: &'a [String],
    frame: u64,
    memory: BTreeMap<Key, MemoryWord>,
    before: BTreeMap<Key, MemoryWord>,
    pending: BTreeMap<Vec<u64>, (Vec<u64>, usize)>,
    frames: Vec<Vec<Vec<u64>>>,
}
impl Machine<'_> {
    fn word(&self, space: u64, owner: u64, index: u64) -> Result<MemoryWord> {
        if let Some(word) = self.memory.get(&(space, owner, index)) {
            return Ok(word.clone());
        }
        if space != 0 {
            return Err(invalid("MODEXP source has no immutable declaration"));
        }
        Ok(MemoryWord {
            namespace: space,
            owner,
            index,
            timestamp: 0,
            value: [0; 4],
        })
    }
    fn fact(&self, flag: u64) -> Option<Vec<u64>> {
        self.pending
            .values()
            .find(|(tuple, count)| *count > 0 && tuple[0] == flag)
            .map(|(tuple, _)| tuple.clone())
    }
    fn apply(&mut self, frames: Vec<Vec<Vec<u64>>>, checked: bool) -> Result<()> {
        if !checked {
            validate::local_frames(&self.program.source, &frames)?;
        }
        let messages = validate::word_messages(&self.program.source, &frames)?;
        let mut sent = BTreeMap::<Vec<u64>, Vec<Vec<u64>>>::new();
        for tuple in messages.sends {
            sent.entry(canonical(&tuple)).or_default().push(tuple);
        }
        let mut received = vec![];
        for tuple in messages.receives {
            if let Some(values) = sent.get_mut(&canonical(&tuple)) {
                if values.pop().is_some() {
                    continue;
                }
            }
            received.push(tuple);
        }
        let mut sends: Vec<_> = sent.into_values().flatten().collect();
        let mut updates = BTreeMap::new();
        for tuple in received {
            if tuple[0] == 1 {
                if tuple.len() != 9 {
                    return Err(invalid("MODEXP memory tuple shape"));
                }
                let previous = from_record(&tuple);
                let current = self.word(previous.namespace, previous.owner, previous.index)?;
                if record(&current) != tuple {
                    return Err(invalid(format!(
                        "MODEXP current memory mismatch at {:?}",
                        key(&current)
                    )));
                }
                let index = sends
                    .iter()
                    .position(|next| next.len() == 9 && next[0] == 1 && next[1..4] == tuple[1..4])
                    .ok_or_else(|| invalid("MODEXP memory history has no output"))?;
                let next = from_record(&sends.remove(index));
                if next.timestamp <= previous.timestamp || updates.contains_key(&key(&next)) {
                    return Err(invalid(
                        "MODEXP repeated memory key or non-increasing timestamp",
                    ));
                }
                if (previous.namespace != 0 || previous.owner != self.frame)
                    && next.value != previous.value
                {
                    return Err(invalid("MODEXP changes an unowned input/descriptor"));
                }
                if previous.namespace == 0 && previous.owner == self.frame && previous.index >= 512
                {
                    return Err(invalid("MODEXP private RAM leaves the eight owned banks"));
                }
                self.before.entry(key(&previous)).or_insert(previous);
                updates.insert(key(&next), next);
            } else {
                let id = canonical(&tuple);
                let entry = self.pending.get_mut(&id).ok_or_else(|| {
                    invalid(format!(
                        "MODEXP consumed an unavailable control {}",
                        tuple[0]
                    ))
                })?;
                if entry.1 == 0 {
                    return Err(invalid("MODEXP control was already consumed"));
                }
                entry.1 -= 1;
                if entry.1 == 0 {
                    self.pending.remove(&id);
                }
            }
        }
        self.memory.extend(updates);
        for tuple in sends {
            if tuple[0] == 1 {
                return Err(invalid("MODEXP unpaired memory output"));
            }
            let entry = self.pending.entry(canonical(&tuple)).or_insert((tuple, 0));
            entry.1 += 1;
        }
        for (saved, produced) in self.frames.iter_mut().zip(frames) {
            saved.extend(produced)
        }
        Ok(())
    }
    fn invoke(&mut self, name: &str, args: &[u64]) -> Result<()> {
        let id = self
            .names
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| invalid(format!("missing MODEXP component {name}")))?;
        let execution = self.program.run(id as u32, args, |_, _, _, _| {
            Err(invalid("unexpected MODEXP driver advice"))
        })?;
        self.apply(execution.frames, false)
            .map_err(|error| invalid(format!("{name}: {error}")))
    }
    fn private_memory(&self) -> Vec<MemoryWord> {
        self.memory
            .values()
            .filter(|word| word.namespace == 0 && word.owner == self.frame)
            .cloned()
            .collect()
    }
    fn integer(&self, bank: u64, count: u64) -> Result<BigUint> {
        let mut bytes = Vec::with_capacity(count as usize * 32);
        for index in 0..count {
            for limb in self.word(0, self.frame, 64 * bank + index)?.value {
                bytes.extend(limb.to_le_bytes());
            }
        }
        Ok(BigUint::from_bytes_le(&bytes))
    }
    fn digits(value: BigUint, count: u64) -> Result<Vec<[u64; 4]>> {
        let limbs = value.to_u64_digits();
        if limbs.len() > 4 * count as usize {
            return Err(invalid("MODEXP advice exceeds its checked width"));
        }
        let mut result = vec![[0; 4]; count as usize];
        for (i, limb) in limbs.into_iter().enumerate() {
            result[i / 4][i % 4] = limb
        }
        Ok(result)
    }
}

struct Advice {
    start: u64,
    quotient: Vec<[u64; 4]>,
    remainder: Vec<[u64; 4]>,
}

pub fn execute(program: &Program, names: &[String], job: AdmissionJob) -> Result<EngineExecution> {
    let frame = job.frame;
    let mut memory = BTreeMap::new();
    for word in &job.memory {
        if word.namespace == 0
            && word.owner == frame
            && (word.timestamp != 0 || word.value != [0; 4])
        {
            return Err(invalid(
                "MODEXP native workspace must begin at its owned zero declarations",
            ));
        }
        if memory.insert(key(word), word.clone()).is_some() {
            return Err(invalid("duplicate MODEXP input key"));
        }
    }
    let descriptor = MemoryWord {
        namespace: 4,
        owner: frame,
        index: 0x100,
        timestamp: job.descriptor_timestamp,
        value: [
            job.source_owner,
            job.source_address,
            job.byte_count,
            job.source_namespace,
        ],
    };
    if memory.insert(key(&descriptor), descriptor).is_some() {
        return Err(invalid("duplicate MODEXP descriptor"));
    }
    let admission = modexp::admit(program, names, job)?;
    let request = admission.report.request;
    let operand_lengths = admission.report.operand_lengths;
    let quoted_gas = admission.report.quoted_gas;
    let mut machine = Machine {
        program,
        names,
        frame,
        memory,
        before: BTreeMap::new(),
        pending: BTreeMap::from([(canonical(&request), (request.clone(), 1))]),
        frames: vec![vec![]; names.len()],
    };
    machine.apply(admission.frames, true)?;
    let mut advice: Option<Advice> = None;
    let mut completed = false;
    // At most 8,192 exponent bits, two modular operations per bit, 32 advice
    // writes and fewer than ten joins/services per operation, plus preparation.
    for _ in 0..(2 * 8192 * (32 + 10) + 1024) {
        if machine.fact(16).is_some() {
            completed = true;
            break;
        }
        if let Some(funded) = machine.fact(122) {
            machine.invoke(
                if funded[11] == 0 {
                    "native_modexp_empty_output"
                } else {
                    "native_modexp_engine_begin"
                },
                &funded[1..],
            )?;
            continue;
        }
        if let Some(cursor) = machine.fact(17) {
            let copy = copy::execute(
                program,
                names,
                copy::CopyJob {
                    run: cursor[1],
                    token: cursor[2],
                    clock: cursor[3],
                    source_namespace: cursor[4],
                    source_owner: cursor[5],
                    source_address: cursor[6],
                    target_owner: cursor[7],
                    target_address: cursor[8],
                    byte_count: cursor[9],
                    valid_bytes: cursor[10],
                    memory: machine.memory.values().cloned().collect(),
                },
            )?;
            if canonical(&copy.report.initial_cursor) != canonical(&cursor) {
                return Err(invalid("MODEXP copy request mismatch"));
            }
            machine.apply(copy.frames, true)?;
            continue;
        }
        if let Some(completion) = machine.fact(6) {
            if let Some(context) = machine.fact(135) {
                let mut args = context[1..].to_vec();
                args.push(completion[3]);
                machine.invoke("native_modexp_prepare_copy_complete", &args)?;
                continue;
            }
            if let Some(context) = machine.fact(138) {
                let mut args = context[1..].to_vec();
                args.push(completion[3]);
                machine.invoke("native_modexp_initial_copy_complete", &args)?;
                continue;
            }
        }
        if let Some(cursor) = machine.fact(136) {
            let packed = cursor[5];
            let role = packed >> 1 & 3;
            let count = packed >> 3 & 63;
            let index = packed >> 9 & 63;
            if packed & 1 == 0 {
                let mut args = cursor[1..].to_vec();
                let name;
                if count == 0 {
                    name = "native_modexp_normalize_empty"
                } else {
                    let bank = 2u64
                        .checked_sub(role)
                        .ok_or_else(|| invalid("MODEXP normalization role"))?;
                    let other = count
                        .checked_sub(index + 1)
                        .ok_or_else(|| invalid("MODEXP normalization index"))?;
                    let a = machine.word(0, frame, bank * 64 + index)?;
                    args.extend(a.value);
                    if index == other {
                        name = "native_modexp_normalize_center";
                        args.push(a.timestamp)
                    } else {
                        let b = machine.word(0, frame, bank * 64 + other)?;
                        name = "native_modexp_normalize_swap";
                        args.extend(b.value);
                        args.extend([a.timestamp, b.timestamp]);
                    }
                }
                machine.invoke(name, &args)?;
                continue;
            }
            let context = machine
                .fact(135)
                .ok_or_else(|| invalid("MODEXP normalized operand has no preparation context"))?;
            let high = packed >> 15 & 63;
            let low = packed >> 21 & 63;
            let significant = if high != 0 { high } else { low };
            let mut args = context[1..].to_vec();
            args.extend([cursor[4], packed]);
            let case = if role == 0 {
                if significant == 0 {
                    "modulus_zero"
                } else {
                    let word = machine.word(0, frame, 128)?;
                    if significant == 1 && word.value == [1, 0, 0, 0] {
                        args.push(word.timestamp);
                        "modulus_one"
                    } else {
                        args.extend(word.value);
                        args.push(word.timestamp);
                        "modulus_general"
                    }
                }
            } else if role == 1 {
                if significant == 0 {
                    "exponent_zero"
                } else {
                    "exponent_positive"
                }
            } else if role == 2 {
                if significant == 0 {
                    "base_zero"
                } else {
                    let word = machine.word(0, frame, 0)?;
                    if significant == 1 && word.value == [1, 0, 0, 0] {
                        args.push(word.timestamp);
                        "base_one"
                    } else if significant < (context[8] >> 36 & 63) {
                        "base_small"
                    } else {
                        "base_reduce"
                    }
                }
            } else {
                return Err(invalid("MODEXP normalized operand role"));
            };
            if matches!(
                case,
                "modulus_zero" | "modulus_one" | "exponent_zero" | "base_zero" | "base_one"
            ) {
                args.push(
                    machine
                        .fact(134)
                        .ok_or_else(|| invalid("MODEXP missing retained gas/size"))?[3],
                );
            }
            machine.invoke(&format!("native_modexp_prepared_{case}"), &args)?;
            continue;
        }
        if let Some(cursor) = machine.fact(139) {
            let packed = cursor[5];
            let q = packed >> 1 & 63;
            let m = packed >> 7 & 63;
            let index = packed >> 13 & 63;
            let bank = packed >> 19 & 7;
            if packed & 1 != 0 {
                let context = machine
                    .fact(138)
                    .ok_or_else(|| invalid("MODEXP advice has no continuation"))?;
                let mut args = context[1..].to_vec();
                args.push(cursor[4]);
                machine.invoke(
                    if context[8] & 3 == 0 {
                        "native_modexp_initial_advice_complete"
                    } else {
                        "native_modexp_advice_complete"
                    },
                    &args,
                )?;
                advice = None;
                continue;
            }
            if advice.as_ref().is_none_or(|plan| plan.start != cursor[3]) {
                let context = machine
                    .fact(138)
                    .ok_or_else(|| invalid("MODEXP advice has no owned numerator"))?;
                let initial = context[8] & 3 == 0;
                let numerator = machine.integer(if initial { 0 } else { 5 }, q + m)?;
                let modulus = machine.integer(2, m)?;
                if modulus.bits() == 0 {
                    return Err(invalid("MODEXP zero modulus reached quotient advice"));
                }
                let quotient = &numerator / &modulus;
                let remainder = &numerator - &quotient * &modulus;
                advice = Some(Advice {
                    start: cursor[3],
                    quotient: Machine::digits(quotient, q)?,
                    remainder: Machine::digits(remainder, m)?,
                });
            }
            let plan = advice.as_ref().unwrap();
            let mut args = cursor[1..].to_vec();
            let name;
            if index < q && index < m {
                let old_q = machine.word(0, frame, 192 + index)?;
                let old_r = machine.word(0, frame, 64 * bank + index)?;
                args.extend(plan.quotient[index as usize]);
                args.extend(plan.remainder[index as usize]);
                args.extend(old_q.value);
                args.extend(old_r.value);
                args.extend([old_q.timestamp, old_r.timestamp]);
                name = "native_modexp_advice_both";
            } else if index < q {
                let old = machine.word(0, frame, 192 + index)?;
                args.extend(plan.quotient[index as usize]);
                args.extend(old.value);
                args.push(old.timestamp);
                name = "native_modexp_advice_quotient";
            } else if index < m {
                let old = machine.word(0, frame, 64 * bank + index)?;
                args.extend(plan.remainder[index as usize]);
                args.extend(old.value);
                args.push(old.timestamp);
                name = "native_modexp_advice_remainder";
            } else {
                return Err(invalid("MODEXP advice cursor exceeds both counts"));
            }
            machine.invoke(name, &args)?;
            continue;
        }
        if let Some(product) = machine.fact(129) {
            let certificate = machine
                .fact(132)
                .ok_or_else(|| invalid("MODEXP rectangular product has no certificate request"))?;
            let execution = wide_remainder::execute_rectangular(
                program,
                names,
                RectRemainderJob {
                    product: RectProductJob {
                        run: product[1],
                        frame: product[2],
                        clock: product[3],
                        digits_a: product[4],
                        digits_b: product[5],
                        bank_a: product[6],
                        bank_b: product[7],
                        bank_out: product[8],
                        memory: machine.private_memory(),
                    },
                    numerator_bank: certificate[6],
                    remainder_bank: certificate[9],
                },
            )?;
            if canonical(&execution.report.product_request) != canonical(&product)
                || canonical(&execution.report.request) != canonical(&certificate)
            {
                return Err(invalid("MODEXP rectangular request mismatch"));
            }
            machine.apply(execution.frames, true)?;
            continue;
        }
        if let Some(product) = machine.fact(123) {
            let job = ProductJob {
                run: product[1],
                frame: product[2],
                clock: product[3],
                digits: product[4],
                bank_a: product[5],
                bank_b: product[6],
                bank_out: product[7],
                memory: machine.private_memory(),
            };
            if let Some(certificate) = machine.fact(126) {
                let execution = wide_remainder::execute(
                    program,
                    names,
                    RemainderJob {
                        product: job,
                        numerator_bank: certificate[5],
                        remainder_bank: certificate[8],
                    },
                )?;
                if canonical(&execution.report.product_request) != canonical(&product)
                    || canonical(&execution.report.request) != canonical(&certificate)
                {
                    return Err(invalid("MODEXP modular request mismatch"));
                }
                machine.apply(execution.frames, true)?;
            } else {
                let execution = wide_products::execute(program, names, job)?;
                if canonical(&execution.report.request) != canonical(&product) {
                    return Err(invalid("MODEXP numerator product request mismatch"));
                }
                machine.apply(execution.frames, true)?;
            }
            continue;
        }
        if let Some(completion) = machine.fact(125) {
            let context = machine
                .fact(138)
                .ok_or_else(|| invalid("MODEXP numerator result has no continuation"))?;
            let mut args = context[1..].to_vec();
            args.push(completion[8]);
            machine.invoke("native_modexp_numerator_complete", &args)?;
            continue;
        }
        if let Some(completion) = machine.fact(133).or_else(|| machine.fact(128)) {
            let context = machine
                .fact(138)
                .ok_or_else(|| invalid("MODEXP certificate has no continuation"))?;
            let packed = context[8];
            let name = if packed & 3 == 0 {
                "native_modexp_initial_certificate_complete"
            } else if packed & 3 == 2 && packed >> 4 & 1 == 1 {
                "native_modexp_square_multiply"
            } else {
                "native_modexp_certificate_complete"
            };
            let mut args = context[1..].to_vec();
            args.push(completion[10]);
            machine.invoke(name, &args)?;
            continue;
        }
        if let Some(cursor) = machine.fact(137) {
            let packed = cursor[8];
            let head = packed & 1 != 0;
            let index = packed >> 1 & 63;
            let bits = packed >> 7 & 511;
            let mut args = cursor[1..].to_vec();
            let name;
            if head || bits == 0 && index > 0 {
                let source_index = if head { index } else { index - 1 };
                let word = machine.word(0, frame, 64 + source_index)?;
                args.extend(word.value);
                args.push(word.timestamp);
                if head {
                    let bytes: Vec<_> = word.value.into_iter().flat_map(u64::to_le_bytes).collect();
                    let value = BigUint::from_bytes_le(&bytes);
                    if value.bits() == 0 {
                        return Err(invalid("MODEXP significant exponent head is zero"));
                    }
                    let shift = 256 - value.bits();
                    let aligned = Machine::digits(value << shift as usize, 1)?;
                    args.push(shift);
                    args.extend(aligned[0]);
                }
                name = if head {
                    "native_modexp_exponent_head"
                } else {
                    "native_modexp_exponent_load"
                };
            } else if bits > 0 {
                name = "native_modexp_exponent_bit"
            } else {
                args.push(
                    machine
                        .fact(134)
                        .ok_or_else(|| invalid("MODEXP output has no retained context"))?[3],
                );
                name = "native_modexp_output_begin"
            }
            machine.invoke(name, &args)?;
            continue;
        }
        if let Some(cursor) = machine.fact(140) {
            let packed = cursor[5];
            let mut args = cursor[1..].to_vec();
            if packed & 1 != 0 {
                args.push(
                    machine.fact(134).ok_or_else(|| {
                        invalid("MODEXP output completion has no retained context")
                    })?[3],
                );
                machine.invoke("native_modexp_output_complete", &args)?;
                continue;
            }
            let kind = packed >> 1 & 3;
            let count = packed >> 3 & 63;
            let index = packed >> 9 & 63;
            let width = packed >> 15 & 63;
            let bank = packed >> 21 & 7;
            let digit = count
                .checked_sub(index + 1)
                .ok_or_else(|| invalid("MODEXP output index"))?;
            let old = machine.word(0, frame, 320 + index)?;
            args.extend(old.value);
            args.push(old.timestamp);
            let name = if kind == 2 && digit < width {
                let word = machine.word(0, frame, 64 * bank + digit)?;
                args.extend(word.value);
                args.push(word.timestamp);
                "native_modexp_output_ram"
            } else if kind == 1 && digit == 0 {
                "native_modexp_output_one"
            } else {
                "native_modexp_output_zero"
            };
            machine.invoke(name, &args)?;
            continue;
        }
        return Err(invalid(format!(
            "MODEXP stalled with controls {:?}",
            machine
                .pending
                .values()
                .map(|(tuple, _)| tuple[0])
                .collect::<Vec<_>>()
        )));
    }
    if !completed {
        return Err(invalid("MODEXP exceeded its bounded protocol rank"));
    }
    let completion = machine.fact(16).unwrap();
    if machine.pending.len() != 1 || machine.pending.values().next().unwrap().1 != 1 {
        return Err(invalid("MODEXP leaves internal continuations open"));
    }
    let initial_memory: Vec<_> = machine.before.values().cloned().collect();
    let final_memory: Vec<_> = machine
        .before
        .keys()
        .map(|key| machine.memory[key].clone())
        .collect();
    let messages = validate::word_messages(&program.source, &machine.frames)?;
    let initial: Vec<_> = std::iter::once(request.clone())
        .chain(initial_memory.iter().map(record))
        .collect();
    let final_: Vec<_> = std::iter::once(completion.clone())
        .chain(final_memory.iter().map(record))
        .collect();
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    for (tuples, sign) in [
        (messages.sends.as_slice(), 1),
        (messages.receives.as_slice(), -1),
        (initial.as_slice(), 1),
        (final_.as_slice(), -1),
    ] {
        for tuple in tuples {
            *balance.entry(canonical(tuple)).or_default() += sign;
        }
    }
    if balance.values().any(|&count| count != 0) {
        return Err(invalid(
            "MODEXP complete native/RAM/control boundary does not close",
        ));
    }
    let mut output = vec![];
    for address in completion[7]..completion[7] + completion[8] {
        let word = machine.word(0, completion[6], address / 32)?;
        let position = (address % 32) as usize;
        output.push((word.value[3 - position / 8] >> (8 * (7 - position % 8))) as u8);
    }
    let component_visits = names
        .iter()
        .zip(&machine.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    Ok(EngineExecution {
        frames: machine.frames,
        report: EngineReport {
            request,
            completion,
            operand_lengths,
            quoted_gas,
            output,
            initial_memory,
            final_memory,
            component_visits,
        },
    })
}
pub fn execute_json(program: &Program, names: &[String], json: &str) -> Result<EngineExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
