//! Full 1…32-digit products in a native frame's private RAM. Actual Comba
//! components and native receipts establish the result; no host product oracle.
use super::{copy::MemoryWord, validate};
use crate::{
    Error, ErrorPath, Result,
    dsl::{Execution, Program, Request},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductJob {
    pub run: u64,
    pub frame: u64,
    pub clock: u64,
    pub digits: u64,
    pub bank_a: u64,
    pub bank_b: u64,
    pub bank_out: u64,
    pub memory: Vec<MemoryWord>,
}
#[derive(Serialize)]
pub struct ProductReport {
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub output_digits: Vec<[u64; 4]>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
    pub component_visits: BTreeMap<String, usize>,
}
pub struct ProductExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: ProductReport,
}
fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}
fn record(word: &MemoryWord) -> Vec<u64> {
    let mut t = vec![1, 0, word.owner, word.index, word.timestamp];
    t.extend(word.value);
    t
}
fn from_record(t: &[u64]) -> MemoryWord {
    MemoryWord {
        namespace: t[1],
        owner: t[2],
        index: t[3],
        timestamp: t[4],
        value: t[5..9].try_into().unwrap(),
    }
}
struct CachedProduct {
    target: u32,
    arguments: Vec<u64>,
    execution: Execution,
}
pub(super) struct Coordinator<'a> {
    program: &'a Program,
    names: &'a [String],
    frame: u64,
    output_start: u64,
    output_end: u64,
    memory: BTreeMap<u64, MemoryWord>,
    before: BTreeMap<u64, MemoryWord>,
    frames: Vec<Vec<Vec<u64>>>,
    cached: Option<CachedProduct>,
}
impl<'a> Coordinator<'a> {
    pub(super) fn word(&self, index: u64) -> MemoryWord {
        self.memory.get(&index).cloned().unwrap_or(MemoryWord {
            namespace: 0,
            owner: self.frame,
            index,
            timestamp: 0,
            value: [0; 4],
        })
    }
    pub(super) fn invoke(&mut self, name: &str, inputs: &[u64]) -> Result<Vec<u64>> {
        let id = self
            .names
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| invalid("missing wide-product component"))?;
        let mut cached = self.cached.take();
        let execution =
            self.program
                .run_with(id as u32, inputs, |_, request, needed, frames| {
                    let Request::Call { target, arguments } = request else {
                        return Err(invalid("unexpected wide-product advice"));
                    };
                    let saved = cached
                        .take()
                        .ok_or_else(|| invalid("unexpected wide-product call"))?;
                    if *target != saved.target
                        || *arguments != saved.arguments
                        || needed != saved.execution.outputs.len()
                    {
                        return Err(invalid("wide-product native cache identity/arity mismatch"));
                    }
                    for (all, next) in frames.iter_mut().zip(saved.execution.frames) {
                        all.extend(next);
                    }
                    Ok(Some(saved.execution.outputs))
                })?;
        if cached.is_some() {
            return Err(invalid("wide-product native frame was not consumed"));
        }
        validate::local_frames(&self.program.source, &execution.frames)?;
        let messages = validate::word_messages(&self.program.source, &execution.frames)?;
        let mut sent: Vec<_> = messages
            .sends
            .iter()
            .filter(|t| t.len() == 9 && t[0] == 1)
            .cloned()
            .collect();
        let mut received: Vec<_> = messages
            .receives
            .iter()
            .filter(|t| t.len() == 9 && t[0] == 1)
            .cloned()
            .collect();
        received.retain(|t| {
            if let Some(i) = sent.iter().position(|s| s == t) {
                sent.remove(i);
                false
            } else {
                true
            }
        });
        let mut updates = BTreeMap::new();
        for t in received {
            if t[1] != 0 || t[2] != self.frame || t[3] >= 512 {
                return Err(invalid("wide-product leaves owned frame workspace"));
            }
            let previous = self.word(t[3]);
            if record(&previous) != t {
                return Err(invalid("wide-product actual memory endpoint mismatch"));
            }
            let i = sent
                .iter()
                .position(|s| s[1..4] == t[1..4])
                .ok_or_else(|| invalid("unpaired wide-product memory record"))?;
            let next = from_record(&sent.remove(i));
            if next.timestamp <= previous.timestamp
                || updates.contains_key(&next.index)
                || (!(self.output_start..self.output_end).contains(&next.index)
                    && next.value != previous.value)
            {
                return Err(invalid("wide-product source mutation or repeated history"));
            }
            self.before.entry(previous.index).or_insert(previous);
            updates.insert(next.index, next);
        }
        if !sent.is_empty() {
            return Err(invalid("unpaired wide-product memory output"));
        }
        self.memory.extend(updates);
        for (all, next) in self.frames.iter_mut().zip(execution.frames) {
            all.extend(next);
        }
        let mut controls: Vec<_> = messages
            .sends
            .into_iter()
            .filter(|t| matches!(t.first(), Some(124 | 125 | 127 | 128 | 130 | 131 | 133)))
            .collect();
        if controls.len() != 1 {
            return Err(invalid("wide-product continuation count"));
        }
        let mut control = controls.remove(0);
        // The shared certifier port appends a literal zero in old mode.
        // Keep the original external 11-word completion report unchanged.
        if control.first() == Some(&128) && control.len() == 12 && control[11] == 0 {
            control.pop();
        }
        Ok(control)
    }
    pub(super) fn resume_readonly(
        program: &'a Program,
        names: &'a [String],
        frame: u64,
        memory: Vec<MemoryWord>,
        before: Vec<MemoryWord>,
        after: Vec<MemoryWord>,
        frames: Vec<Vec<Vec<u64>>>,
    ) -> Result<Self> {
        let mut current = BTreeMap::new();
        for word in memory {
            if word.namespace != 0
                || word.owner != frame
                || word.index >= 512
                || current.insert(word.index, word).is_some()
            {
                return Err(invalid("invalid private integer workspace snapshot"));
            }
        }
        for word in after {
            current.insert(word.index, word);
        }
        Ok(Self {
            program,
            names,
            frame,
            output_start: 0,
            output_end: 0,
            memory: current,
            before: before.into_iter().map(|word| (word.index, word)).collect(),
            frames,
            cached: None,
        })
    }

    pub(super) fn endpoints(&self) -> (Vec<MemoryWord>, Vec<MemoryWord>) {
        (
            self.before.values().cloned().collect(),
            self.before
                .keys()
                .map(|index| self.memory[index].clone())
                .collect(),
        )
    }

    pub(super) fn visits(&self) -> BTreeMap<String, usize> {
        self.names
            .iter()
            .zip(&self.frames)
            .filter(|(_, frames)| !frames.is_empty())
            .map(|(name, frames)| (name.clone(), frames.len()))
            .collect()
    }

    pub(super) fn into_frames(self) -> Vec<Vec<Vec<u64>>> {
        self.frames
    }

    pub(super) fn close(
        &self,
        initial_controls: &[Vec<u64>],
        final_controls: &[Vec<u64>],
    ) -> Result<()> {
        let messages = validate::word_messages(&self.program.source, &self.frames)?;
        let (before, after) = self.endpoints();
        let initial: Vec<_> = initial_controls
            .iter()
            .cloned()
            .chain(before.iter().map(record))
            .collect();
        let final_: Vec<_> = final_controls
            .iter()
            .cloned()
            .chain(after.iter().map(record))
            .collect();
        let mut delta = BTreeMap::<Vec<u64>, i64>::new();
        for (rows, sign) in [
            (messages.sends.as_slice(), 1),
            (messages.receives.as_slice(), -1),
            (initial.as_slice(), 1),
            (final_.as_slice(), -1),
        ] {
            for row in rows {
                let mut key = row.clone();
                key.resize(64, 0);
                *delta.entry(key).or_default() += sign;
            }
        }
        if delta.values().any(|&count| count != 0) {
            return Err(invalid(
                "private integer request/RAM/native-receipt boundary does not close",
            ));
        }
        Ok(())
    }

    pub(super) fn start_product(
        program: &'a Program,
        names: &'a [String],
        frame: u64,
        memory: Vec<MemoryWord>,
        output_start: u64,
        output_end: u64,
    ) -> Result<Self> {
        if output_start >= output_end || output_end > 512 {
            return Err(invalid("invalid private product output range"));
        }
        let mut machine = Self::resume_readonly(
            program,
            names,
            frame,
            memory,
            vec![],
            vec![],
            vec![vec![]; names.len()],
        )?;
        machine.output_start = output_start;
        machine.output_end = output_end;
        Ok(machine)
    }

    pub(super) fn cache_product(&mut self, arguments: Vec<u64>) -> Result<Vec<u64>> {
        if self.cached.is_some() {
            return Err(invalid("previous native product was not consumed"));
        }
        let target = self
            .names
            .iter()
            .position(|name| name == "integer_mul256_wide")
            .ok_or_else(|| invalid("missing native full product"))? as u32;
        let execution = self.program.run(target, &arguments, |_, _, _, _| {
            Err(invalid("native full-product advice"))
        })?;
        let outputs = execution.outputs.clone();
        self.cached = Some(CachedProduct {
            target,
            arguments,
            execution,
        });
        Ok(outputs)
    }

    fn term(&mut self, cursor: &[u64]) -> Result<Vec<u64>> {
        let packed = cursor[13];
        let column = packed >> 12 & 63;
        let term = packed >> 18 & 63;
        let bank_a = packed >> 30 & 7;
        let bank_b = packed >> 33 & 7;
        let other = column
            .checked_sub(term)
            .ok_or_else(|| invalid("wide-product negative term index"))?;
        let a = self.word(64 * bank_a + term);
        let b = self.word(64 * bank_b + other);
        let mut arguments = a.value.to_vec();
        arguments.extend(b.value);
        let outputs = self.cache_product(arguments)?;
        let mut inputs = cursor[1..].to_vec();
        inputs.extend(a.value);
        inputs.extend(b.value);
        inputs.extend([a.timestamp, b.timestamp]);
        inputs.extend(outputs);
        self.invoke(
            if bank_a != bank_b {
                "wide_product_term"
            } else if term == other {
                "wide_product_square_diagonal"
            } else {
                "wide_product_square_off_diagonal"
            },
            &inputs,
        )
    }
}

pub fn execute(program: &Program, names: &[String], job: ProductJob) -> Result<ProductExecution> {
    if job.clock == 0
        || !(1..=32).contains(&job.digits)
        || job.bank_a > 7
        || job.bank_b > 7
        || job.bank_out > 7
        || job.bank_out == job.bank_a
        || job.bank_out == job.bank_b
    {
        return Err(invalid("invalid wide-product request domain"));
    }
    let request = vec![
        123,
        job.run,
        job.frame,
        job.clock,
        job.digits,
        job.bank_a,
        job.bank_b,
        job.bank_out,
    ];
    let mut machine = Coordinator::start_product(
        program,
        names,
        job.frame,
        job.memory,
        64 * job.bank_out,
        64 * job.bank_out + 2 * job.digits,
    )?;
    let mut cursor = machine.invoke("wide_product_begin", &request[1..])?;
    let term_count = if job.bank_a == job.bank_b {
        job.digits * (job.digits + 1) / 2
    } else {
        job.digits * job.digits
    };
    let expected_steps = term_count + 2 * job.digits;
    for _ in 0..expected_steps {
        if cursor.len() != 14 || cursor[0] != 124 {
            return Err(invalid("wide-product cursor shape"));
        }
        let packed = cursor[13];
        let column = packed >> 12 & 63;
        let term = packed >> 18 & 63;
        let end = packed >> 24 & 63;
        if term <= end {
            cursor = machine.term(&cursor)?;
        } else {
            let output = machine.word(64 * job.bank_out + column);
            let mut inputs = cursor[1..].to_vec();
            inputs.extend(output.value);
            inputs.push(output.timestamp);
            cursor = machine.invoke(
                if column == 2 * job.digits - 1 {
                    "wide_product_finish"
                } else {
                    "wide_product_column"
                },
                &inputs,
            )?;
        }
    }
    let clock = job
        .clock
        .checked_add(expected_steps)
        .ok_or_else(|| invalid("wide-product clock overflow"))?;
    if cursor
        != [
            125,
            job.run,
            job.frame,
            job.clock,
            job.digits,
            job.bank_a,
            job.bank_b,
            job.bank_out,
            clock,
        ]
    {
        return Err(invalid(
            "wide-product full completion identity/clock mismatch",
        ));
    }
    // Every invocation already checked its local matrices, including cached native frames.
    let (initial_memory, final_memory) = machine.endpoints();
    machine.close(&[request.clone()], &[cursor.clone()])?;
    let output_digits = (0..2 * job.digits)
        .map(|i| machine.memory[&(64 * job.bank_out + i)].value)
        .collect();
    let component_visits = names
        .iter()
        .zip(&machine.frames)
        .filter(|(_, f)| !f.is_empty())
        .map(|(n, f)| (n.clone(), f.len()))
        .collect();
    Ok(ProductExecution {
        frames: machine.frames,
        report: ProductReport {
            request,
            completion: cursor,
            output_digits,
            initial_memory,
            final_memory,
            component_visits,
        },
    })
}

pub fn execute_json(program: &Program, names: &[String], json: &str) -> Result<ProductExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
