//! Checked-receipt native transport, not an implementation of native functions.
//! Every byte comes from an actual descriptor/current RAM row or candidate
//! output advice. Source workers publish the complete I/O and bind the halt;
//! an independent native checker must discharge every public V2 receipt.
use super::{invalid, phase_native::NativeFragment, require};
use crate::{
    Result,
    dsl::Program,
    programs::evm::{
        native_receipt::{NativeOutputV2, NativeReceiptV2},
        validate,
        witness::resources::{self, MemoryKey, ResourceKey},
    },
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const INPUT_CURSOR: u64 = 0x4e41_5449_5645_4931;
const OUTPUT_CURSOR: u64 = 0x4e41_5449_5645_4f31;

fn key(k: MemoryKey) -> ResourceKey {
    ResourceKey::Memory {
        namespace: k.0,
        owner: k.1,
        index: k.2,
    }
}
fn control(packet: &[u64]) -> Result<[u64; 11]> {
    let raw = resources::native_control(packet)?;
    require(
        matches!(raw[4], 1 | 6 | 7 | 8 | 10)
            && raw[5..7] == [0; 2]
            && raw[2] != 0
            && raw[3] != 0
            && raw[7] <= u64::from(u32::MAX),
        "native V2 request is outside the installed external-native domain",
    )?;
    Ok(raw)
}
fn read(
    k: MemoryKey,
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let row = lookup(&key(k))?
        .ok_or_else(|| invalid(format!("native V2 requires genuine current RAM {k:?}")))?;
    require(
        resources::ram_key(&row)? == k,
        "native V2 lookup supplied a different key",
    )?;
    Ok(row)
}
fn descriptor(
    raw: &[u64; 11],
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let d = read((4, raw[2], 0x100), lookup)?;
    require(
        d[4] < raw[3] && matches!(d[8], 0 | 2) && (d[7] == 0 || d[6].checked_add(d[7]).is_some()),
        "native V2 descriptor is not a genuine prior ordinary input view",
    )?;
    Ok(d)
}
fn input_count(d: &[u64]) -> u64 {
    if d[7] == 0 {
        0
    } else {
        (u128::from(d[6] % 32) + u128::from(d[7])).div_ceil(32) as u64
    }
}
fn input_keys(raw: &[u64; 11], d: &[u64]) -> Result<BTreeSet<MemoryKey>> {
    let mut keys = BTreeSet::from([(4, raw[2], 0x100)]);
    for i in 0..input_count(d) {
        keys.insert((
            d[8],
            d[5],
            (d[6] / 32)
                .checked_add(i)
                .ok_or_else(|| invalid("native V2 source word index overflow"))?,
        ));
    }
    Ok(keys)
}
fn candidate(raw: &[u64; 11], output: &NativeOutputV2) -> Result<u64> {
    let length = u64::try_from(output.output.len())
        .map_err(|_| invalid("native V2 output length does not fit its source carrier"))?;
    require(
        output.status <= 1
            && output.gas_out <= raw[7]
            && (output.status != 0 || (output.gas_out == 0 && length == 0)),
        "native V2 candidate status/gas/output shape differs",
    )?;
    Ok(length)
}

/// Descriptor and covering input keys only. Output keys depend on candidate
/// bytes and are requested separately before executing any native component.
pub fn required_resources(
    packet: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<ResourceKey>> {
    let raw = control(packet)?;
    let d = descriptor(&raw, &mut lookup)?;
    Ok(input_keys(&raw, &d)?.into_iter().map(key).collect())
}
pub fn required_output_resources(
    packet: &[u64],
    output: &NativeOutputV2,
) -> Result<Vec<ResourceKey>> {
    let raw = control(packet)?;
    let len = candidate(&raw, output)?;
    Ok((0..len.div_ceil(32)).map(|i| key((0, raw[2], i))).collect())
}

/// Reconstruct only the actual descriptor slice. Missing covering words fail;
/// an empty slice reads no source words, regardless of its offset/owner.
pub fn input(
    packet: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<([u64; 3], u64, Vec<u8>)> {
    let raw = control(packet)?;
    let d = descriptor(&raw, &mut lookup)?;
    let len =
        usize::try_from(d[7]).map_err(|_| invalid("native input length exceeds host usize"))?;
    let mut bytes = Vec::with_capacity(len);
    for i in 0..input_count(&d) {
        let row = read((d[8], d[5], d[6] / 32 + i), &mut lookup)?;
        require(
            row[4] < raw[3],
            "native input has a non-prior current history",
        )?;
        let word: Vec<_> = row[5..9]
            .iter()
            .rev()
            .flat_map(|w| w.to_be_bytes())
            .collect();
        let first = if i == 0 { (d[6] % 32) as usize } else { 0 };
        let count = (len - bytes.len()).min(32 - first);
        bytes.extend_from_slice(&word[first..first + count]);
    }
    require(
        bytes.len() == len,
        "native input covering words are incomplete",
    )?;
    Ok((raw[4..7].try_into().unwrap(), raw[7], bytes))
}
fn output_words(bytes: &[u8]) -> Vec<[u64; 4]> {
    bytes
        .chunks(32)
        .map(|chunk| {
            let mut padded = [0; 32];
            padded[..chunk.len()].copy_from_slice(chunk);
            std::array::from_fn(|limb| {
                u64::from_be_bytes(padded[8 * (3 - limb)..8 * (4 - limb)].try_into().unwrap())
            })
        })
        .collect()
}
fn sorted(mut rows: Vec<Vec<u64>>) -> Vec<Vec<u64>> {
    rows.sort();
    rows
}
struct Runner<'a> {
    program: &'a Program,
    names: &'a [String],
    frames: Vec<Vec<Vec<u64>>>,
    steps: Vec<Value>,
}
impl Runner<'_> {
    fn run(
        &mut self,
        name: &str,
        inputs: Vec<u64>,
        receives: Vec<Vec<u64>>,
        sends: Vec<Vec<u64>>,
    ) -> Result<()> {
        let id = self
            .names
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| invalid(format!("native V2 source component missing: {name}")))?;
        let e = self.program.run(id as u32, &inputs, |_, _, _, _| {
            Err(invalid("unexpected native V2 advice site"))
        })?;
        validate::local_frames(&self.program.source, &e.frames)?;
        let actual = validate::word_messages(&self.program.source, &e.frames)?;
        require(
            sorted(actual.receives) == sorted(receives) && sorted(actual.sends) == sorted(sends),
            format!(
                "native V2 component {name} has a different actual resource/cursor/public boundary"
            ),
        )?;
        for (to, mut from) in self.frames.iter_mut().zip(e.frames) {
            to.append(&mut from);
        }
        self.steps.push(json!({"replacement_key":null,"operation":{"kind":"kernel","component":name,"inputs":inputs}}));
        Ok(())
    }
}
fn cursor(tag: u64, payload: &[u64]) -> Vec<u64> {
    std::iter::once(tag)
        .chain(payload.iter().copied())
        .collect()
}
fn word_row(raw: &[u64; 11], direction: u64, index: u64, value: &[u64]) -> Vec<u64> {
    let mut row = vec![
        crate::programs::evm::native_receipt::NATIVE_RECEIPT_V2_TAG,
        2,
        raw[1],
        raw[2],
        raw[3],
        direction,
        index,
    ];
    row.extend(value);
    row
}
fn boundary(rows: &[Vec<u64>], opposite: &[Vec<u64>]) -> BTreeMap<Vec<u64>, i64> {
    let mut balance = BTreeMap::new();
    for (side, sign) in [(rows, 1), (opposite, -1)] {
        for row in side {
            *balance.entry(row.clone()).or_default() += sign;
        }
    }
    balance.retain(|_, n| *n != 0);
    balance
}

pub fn execute(
    program: &Program,
    names: &[String],
    packet: &[u64],
    output: NativeOutputV2,
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<NativeFragment> {
    require(
        names.len() == program.source.components.len()
            && names.iter().collect::<BTreeSet<_>>().len() == names.len(),
        "native V2 directory is not exact",
    )?;
    let raw = control(packet)?;
    let d = descriptor(&raw, &mut lookup)?;
    let outlen = candidate(&raw, &output)?;
    let outputs = output_words(&output.output);
    let mut keys = input_keys(&raw, &d)?;
    keys.extend((0..outlen.div_ceil(32)).map(|i| (0, raw[2], i)));
    let mut before = BTreeMap::new();
    for k in keys {
        let row = read(k, &mut lookup)?;
        require(
            row[4] < raw[3],
            "native V2 initial RAM history is not strictly prior",
        )?;
        before.insert(k, row);
    }
    require(
        before[&(4, raw[2], 0x100)] == d,
        "native V2 descriptor changed during preflight",
    )?;
    let mut current = before.clone();
    let count = input_count(&d);
    let end = raw[3]
        .checked_add(1)
        .and_then(|x| x.checked_add(count))
        .and_then(|x| x.checked_add(outlen.div_ceil(32)))
        .ok_or_else(|| invalid("native V2 cursor clock overflow"))?;
    let input_words = (0..count)
        .map(|i| {
            before[&(d[8], d[5], d[6] / 32 + i)][5..9]
                .try_into()
                .unwrap()
        })
        .collect();
    let receipt = NativeReceiptV2 {
        run: raw[1],
        child: raw[2],
        start_clock: raw[3],
        end_clock: end,
        address: raw[4..7].try_into().unwrap(),
        gas_in: raw[7],
        gas_out: output.gas_out,
        status: output.status,
        input_offset_low5: d[6] % 32,
        input_len: d[7],
        output_len: outlen,
        input_words,
        output_words: outputs.clone(),
    };
    receipt.check_shape()?;
    let mut runner = Runner {
        program,
        names,
        frames: vec![vec![]; names.len()],
        steps: vec![],
    };
    let mut payload = vec![
        raw[1],
        raw[2],
        raw[3],
        raw[3] + 1,
        raw[4],
        raw[5],
        raw[6],
        raw[7],
        output.gas_out,
        output.status,
        d[6] % 32,
        d[7],
        outlen,
        d[8],
        d[5],
        d[6] / 32,
        count,
        outlen.div_ceil(32),
        0,
    ];
    let mut new_d = d.clone();
    new_d[4] = raw[3];
    runner.run(
        &format!("native_external_v2_begin_{}", raw[4]),
        vec![
            raw[1],
            raw[2],
            raw[3],
            raw[7],
            d[8],
            d[5],
            d[6],
            d[7],
            d[4],
            output.status,
            output.gas_out,
            outlen,
        ],
        vec![raw.to_vec(), d],
        vec![new_d.clone(), cursor(INPUT_CURSOR, &payload)],
    )?;
    current.insert((4, raw[2], 0x100), new_d);
    for i in 0..count {
        let k = (payload[13], payload[14], payload[15] + i);
        let old = current[&k].clone();
        let mut new = old.clone();
        new[4] = payload[3];
        let previous = cursor(INPUT_CURSOR, &payload);
        let public = word_row(&raw, 0, i, &old[5..9]);
        let mut inputs = payload.clone();
        inputs.extend(&old[5..9]);
        inputs.push(old[4]);
        payload[3] += 1;
        payload[18] += 1;
        runner.run(
            "native_external_v2_read",
            inputs,
            vec![previous, old],
            vec![cursor(INPUT_CURSOR, &payload), new.clone(), public],
        )?;
        current.insert(k, new);
    }
    let previous = cursor(INPUT_CURSOR, &payload);
    let inputs = payload.clone();
    payload[18] = 0;
    runner.run(
        "native_external_v2_inputs_done",
        inputs,
        vec![previous],
        vec![cursor(OUTPUT_CURSOR, &payload)],
    )?;
    for (i, value) in outputs.iter().enumerate() {
        let k = (0, raw[2], i as u64);
        let old = current[&k].clone();
        let mut new = old.clone();
        new[4] = payload[3];
        new[5..9].copy_from_slice(value);
        let previous = cursor(OUTPUT_CURSOR, &payload);
        let public = word_row(&raw, 1, i as u64, value);
        let mut inputs = payload.clone();
        inputs.extend(&old[5..9]);
        inputs.push(old[4]);
        inputs.extend(value);
        payload[3] += 1;
        payload[18] += 1;
        runner.run(
            "native_external_v2_write",
            inputs,
            vec![previous, old],
            vec![cursor(OUTPUT_CURSOR, &payload), new.clone(), public],
        )?;
        current.insert(k, new);
    }
    require(payload[3] == end, "native V2 actual cursor end differs")?;
    let halt = vec![
        16,
        raw[1],
        raw[2],
        end,
        if output.status == 1 { 0 } else { 2 },
        output.gas_out,
        if outlen == 0 { 0 } else { raw[2] },
        0,
        outlen,
    ];
    runner.run(
        "native_external_v2_finish",
        payload.clone(),
        vec![cursor(OUTPUT_CURSOR, &payload)],
        vec![receipt.header_tuple(), halt.clone()],
    )?;
    let actual = validate::word_messages(&program.source, &runner.frames)?;
    let mut expected_receives: Vec<_> = before.values().cloned().collect();
    expected_receives.push(raw.to_vec());
    let mut expected_sends: Vec<_> = current.values().cloned().collect();
    expected_sends.extend(receipt.to_tuples()?);
    expected_sends.push(halt.clone());
    require(
        boundary(&actual.sends, &actual.receives) == boundary(&expected_sends, &expected_receives),
        "native V2 fragment leaves an unexpected private/public resource endpoint",
    )?;
    Ok(NativeFragment {
        steps: runner.steps,
        frames: runner.frames,
        report: json!({"native_control":packet,"receipt":receipt,"halt":halt,"pending_native_checks":1,
            "scope":"actual native I/O transport; mandatory independent public receipt check pending"}),
        receipt: None,
        native_receipt_v2: Some(receipt),
        halt,
        initial_resources: before.into_values().collect(),
        final_resources: current.into_values().collect(),
    })
}
