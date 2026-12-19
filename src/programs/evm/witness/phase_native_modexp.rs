//! Strict scheduling for the existing Osaka MODEXP admission/modular engine.
//! Quote reconstruction selects resource preflight only; actual source kernels
//! validate the header, caps, gas and every arithmetic certificate.
use super::{invalid, phase_native::NativeFragment, require};
use crate::{
    Result,
    dsl::Program,
    programs::evm::{
        copy::MemoryWord,
        modexp::AdmissionJob,
        modexp_engine, validate,
        witness::resources::{self, ResourceKey},
    },
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
type Key = (u64, u64, u64);
// The authored engine addresses eight64-word banks with9-bit workspace indices.
const WORKSPACE_WORDS: u64 = 8 * 64;
fn key(k: Key) -> ResourceKey {
    ResourceKey::Memory {
        namespace: k.0,
        owner: k.1,
        index: k.2,
    }
}
fn read(
    k: Key,
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let r = lookup(&key(k))?
        .ok_or_else(|| invalid(format!("MODEXP lacks actual current RAM {k:?}")))?;
    require(
        resources::ram_key(&r)? == k,
        "MODEXP lookup supplied another RAM key",
    )?;
    Ok(r)
}
fn control(p: &[u64]) -> Result<[u64; 11]> {
    let r = resources::native_control(p)?;
    require(
        r[4..7] == [5, 0, 0] && r[2] != 0 && r[3] != 0 && r[7] <= u64::from(u32::MAX),
        "MODEXP actual native request domain differs",
    )?;
    Ok(r)
}
fn descriptor(
    r: &[u64; 11],
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let d = read((4, r[2], 0x100), lookup)?;
    require(
        d[4] < r[3]
            && matches!(d[8], 0 | 2)
            && (d[8] != 0 || d[5] != r[2])
            && (d[7] == 0 || d[6].checked_add(d[7]).is_some()),
        "MODEXP descriptor is not actual prior source history",
    )?;
    Ok(d)
}
fn range(ks: &mut BTreeSet<Key>, d: &[u64], start: u64, length: u64) -> Result<()> {
    let count = length.min(d[7].saturating_sub(start));
    if count != 0 {
        let begin = d[6]
            .checked_add(start)
            .ok_or_else(|| invalid("MODEXP source start overflow"))?;
        let end = begin
            .checked_add(count)
            .ok_or_else(|| invalid("MODEXP source end overflow"))?;
        ks.extend((begin / 32..end.div_ceil(32)).map(|i| (d[8], d[5], i)));
    }
    Ok(())
}
fn byte(
    d: &[u64],
    relative: u64,
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<u8> {
    // Bytes beyond the actual descriptor length are source-defined right padding,
    // not claims of a missing physical RAM history.
    if relative >= d[7] {
        return Ok(0);
    }
    let address = d[6]
        .checked_add(relative)
        .ok_or_else(|| invalid("MODEXP source byte overflow"))?;
    let row = read((d[8], d[5], address / 32), lookup)?;
    let offset = (address % 32) as usize;
    Ok((row[5 + 3 - offset / 8] >> (8 * (7 - offset % 8))) as u8)
}
fn lengths(
    d: &[u64],
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Option<[u64; 3]>> {
    let mut result = [0; 3];
    for (i, n) in result.iter_mut().enumerate() {
        let mut bytes = [0; 32];
        for (j, b) in bytes.iter_mut().enumerate() {
            *b = byte(d, (i * 32 + j) as u64, lookup)?;
        }
        if bytes[..24].iter().any(|&b| b != 0) {
            return Ok(None);
        }
        *n = u64::from_be_bytes(bytes[24..].try_into().unwrap());
        if *n > 1024 {
            return Ok(None);
        }
    }
    Ok(Some(result))
}
fn quote(
    d: &[u64],
    ls: [u64; 3],
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<u64> {
    let head = ls[1].min(32);
    let mut bits = 0;
    for i in 0..head {
        let b = byte(d, 96 + ls[0] + i, lookup)?;
        if b != 0 && bits == 0 {
            bits = 8 * (head - i - 1) + u64::from(8 - b.leading_zeros());
        }
    }
    let iterations = (16 * ls[1].saturating_sub(32) + bits.saturating_sub(1)).max(1);
    let maximum = ls[0].max(ls[2]);
    let words = maximum.div_ceil(8);
    let complexity = if maximum <= 32 { 16 } else { 2 * words * words };
    Ok((complexity * iterations).max(500))
}
fn keys(
    r: &[u64; 11],
    d: &[u64],
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<BTreeSet<Key>> {
    let mut ks = BTreeSet::from([(4, r[2], 0x100)]);
    if r[7] < 500 {
        return Ok(ks);
    }
    range(&mut ks, d, 0, 96)?;
    for &k in &ks {
        if lookup(&key(k))?.is_none() {
            return Ok(ks);
        }
    }
    let Some(ls) = lengths(d, lookup)? else {
        return Ok(ks);
    };
    range(&mut ks, d, 96 + ls[0], ls[1].min(32))?;
    for &k in &ks {
        if lookup(&key(k))?.is_none() {
            return Ok(ks);
        }
    }
    if quote(d, ls, lookup)? > r[7] {
        return Ok(ks);
    }
    if ls[2] != 0 {
        let mut start = 96;
        for n in ls {
            range(&mut ks, d, start, n)?;
            start += n;
        }
        // These zeroes must come from the actual child RAM demand/declarations.
        // Providing the complete bounded bank domain prevents engine RAM0 fallback.
        ks.extend((0..WORKSPACE_WORDS).map(|i| (0, r[2], i)));
    }
    Ok(ks)
}
pub fn required_resources(
    p: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<ResourceKey>> {
    let r = control(p)?;
    let d = descriptor(&r, &mut lookup)?;
    Ok(keys(&r, &d, &mut lookup)?.into_iter().map(key).collect())
}
fn record(w: &MemoryWord) -> Vec<u64> {
    let mut r = vec![1, w.namespace, w.owner, w.index, w.timestamp];
    r.extend(w.value);
    r
}
pub fn execute(
    program: &Program,
    names: &[String],
    p: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<NativeFragment> {
    let r = control(p)?;
    let d = descriptor(&r, &mut lookup)?;
    let required = keys(&r, &d, &mut lookup)?;
    let mut provided = BTreeMap::new();
    for k in required {
        let row = read(k, &mut lookup)?;
        require(row[4] < r[3], "MODEXP initial history is not prior")?;
        if k.0 == 0 && k.1 == r[2] {
            require(
                row[4..9] == [0; 5],
                "MODEXP workspace is not genuinely cleared",
            )?;
        }
        provided.insert(k, row);
    }
    require(
        provided[&(4, r[2], 0x100)] == d,
        "MODEXP descriptor changed during preflight",
    )?;
    let job = AdmissionJob {
        run: r[1],
        frame: r[2],
        clock: r[3],
        gas: r[7],
        source_namespace: d[8],
        source_owner: d[5],
        source_address: d[6],
        byte_count: d[7],
        descriptor_timestamp: d[4],
        memory: provided
            .iter()
            .filter(|(k, _)| **k != (4, r[2], 0x100))
            .map(|(&(namespace, owner, index), row)| MemoryWord {
                namespace,
                owner,
                index,
                timestamp: row[4],
                value: row[5..9].try_into().unwrap(),
            })
            .collect(),
    };
    let recipe = serde_json::to_value(&job)?;
    let e = modexp_engine::execute(program, names, job)?;
    require(
        resources::native_control(&e.report.request)? == r,
        "MODEXP engine consumed another actual native request",
    )?;
    let messages = validate::word_messages(&program.source, &e.frames)?;
    require(
        resources::native_control(&resources::frontier(
            &messages.receives,
            &messages.sends,
            30,
        )?)? == r,
        "MODEXP native receive differs",
    )?;
    let halt = resources::frontier(&messages.sends, &messages.receives, 16)?;
    require(
        halt == e.report.completion
            && halt.len() == 9
            && halt[1..3] == r[1..3]
            && halt[3] > r[3]
            && halt[5] <= r[7],
        "MODEXP actual halt identity/clock/gas differs",
    )?;
    require(
        (halt[4] == 0
            && ((halt[8] == 0 && halt[6..8] == [0, 0])
                || (halt[8] != 0 && halt[6] == r[2] && halt[8] <= 1024)))
            || (halt[4] == 2 && halt[5..9] == [0; 4]),
        "MODEXP actual halt/output domain differs",
    )?;
    let mut before = BTreeMap::new();
    for w in &e.report.initial_memory {
        let row = record(w);
        let k = resources::ram_key(&row)?;
        require(
            provided.get(&k) == Some(&row) && before.insert(k, row).is_none(),
            "MODEXP engine invented an initial memory history",
        )?;
    }
    let mut after = BTreeMap::new();
    for w in &e.report.final_memory {
        let row = record(w);
        let k = resources::ram_key(&row)?;
        let old = before
            .get(&k)
            .ok_or_else(|| invalid("MODEXP emitted an unknown final history"))?;
        require(
            row[4] > old[4]
                && row[4] < halt[3]
                && (k.0 == 0 && k.1 == r[2] || row[5..9] == old[5..9])
                && after.insert(k, row).is_none(),
            "MODEXP final source/history differs",
        )?;
    }
    require(
        before.keys().eq(after.keys()),
        "MODEXP lost a final history",
    )?;
    let mut output = vec![];
    let end = halt[7]
        .checked_add(halt[8])
        .ok_or_else(|| invalid("MODEXP output end overflow"))?;
    for address in halt[7]..end {
        let row = after
            .get(&(0, halt[6], address / 32))
            .ok_or_else(|| invalid("MODEXP output lacks actual final RAM"))?;
        let o = (address % 32) as usize;
        output.push((row[5 + 3 - o / 8] >> (8 * (7 - o % 8))) as u8);
    }
    require(
        output == e.report.output,
        "MODEXP output bytes differ from actual final RAM",
    )?;
    Ok(NativeFragment {
        steps: vec![
            json!({"replacement_key":null,"operation":{"kind":"modexp_precompile","job":recipe}}),
        ],
        frames: e.frames,
        report: json!({"phase":"native_modexp","native_control":p,"engine":e.report,"all_initial_histories_matched":true}),
        receipt: None,
        native_receipt_v2: None,
        halt,
        initial_resources: before.into_values().collect(),
        final_resources: after.into_values().collect(),
    })
}
