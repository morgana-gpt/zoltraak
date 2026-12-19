//! Identity scheduling uses its existing native start, exact copy cursor and
//! actual resume. It never exposes suspended-parent input as mutable output.
use super::{invalid, phase_native::NativeFragment, require};
use crate::{
    Result,
    dsl::Program,
    programs::evm::{
        copy::{self, MemoryWord},
        validate,
        witness::resources::{self, ResourceKey},
    },
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
type Key = (u64, u64, u64);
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
        .ok_or_else(|| invalid(format!("identity lacks actual current RAM {k:?}")))?;
    require(
        resources::ram_key(&r)? == k,
        "identity lookup supplied another key",
    )?;
    Ok(r)
}
fn control(p: &[u64]) -> Result<[u64; 11]> {
    let r = resources::native_control(p)?;
    require(
        r[4..7] == [4, 0, 0]
            && r[2] != 0
            && r[3] != 0
            && r[7] <= u64::from(u32::MAX)
            && r[3].checked_add(1).is_some(),
        "identity native control domain differs",
    )?;
    Ok(r)
}
fn descriptor(
    r: &[u64; 11],
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let d = read((4, r[2], 0x100), lookup)?;
    require(
        d[4] < r[3] && d[8] == 0 && d[5] != r[2] && d[7] < 1 << 26,
        "identity requires actual borrowed namespace0 descriptor",
    )?;
    Ok(d)
}
fn price(d: &[u64]) -> u64 {
    15 + 3 * d[7].div_ceil(32)
}
fn keys(r: &[u64; 11], d: &[u64]) -> Result<BTreeSet<Key>> {
    let mut ks = BTreeSet::from([(4, r[2], 0x100)]);
    if r[7] >= price(d) && d[7] != 0 {
        let end = d[6]
            .checked_add(d[7])
            .ok_or_else(|| invalid("identity source range overflow"))?;
        require(
            end < 1 << 26,
            "identity source exceeds existing copy geometry",
        )?;
        ks.extend((d[6] / 32..end.div_ceil(32)).map(|i| (0, d[5], i)));
        ks.extend((0..d[7].div_ceil(32)).map(|i| (0, r[2], i)));
    }
    Ok(ks)
}
pub fn required_resources(
    p: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<ResourceKey>> {
    let r = control(p)?;
    let d = descriptor(&r, &mut lookup)?;
    Ok(keys(&r, &d)?.into_iter().map(key).collect())
}
pub fn execute(
    program: &Program,
    names: &[String],
    p: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<NativeFragment> {
    let r = control(p)?;
    let d = descriptor(&r, &mut lookup)?;
    let mut before = BTreeMap::new();
    for k in keys(&r, &d)? {
        let row = read(k, &mut lookup)?;
        require(row[4] < r[3], "identity history is not strictly prior")?;
        before.insert(k, row);
    }
    require(
        before[&(4, r[2], 0x100)] == d,
        "identity descriptor changed during lookup",
    )?;
    let invoke = |name: &str, args: Vec<u64>| -> Result<_> {
        let ids: Vec<_> = names
            .iter()
            .enumerate()
            .filter(|(_, n)| n.as_str() == name)
            .map(|(i, _)| i)
            .collect();
        require(
            names.len() == program.source.components.len() && ids.len() == 1,
            "identity worker missing/ambiguous",
        )?;
        let e = program.run(ids[0] as u32, &args, |_, _, _, _| {
            Err(invalid("unexpected identity advice"))
        })?;
        validate::local_frames(&program.source, &e.frames)?;
        let m = validate::word_messages(&program.source, &e.frames)?;
        Ok((
            e.frames,
            json!({"replacement_key":null,"operation":{"kind":"kernel","component":name,"inputs":args}}),
            m,
        ))
    };
    let funded = r[7] >= price(&d);
    let copying = funded && d[7] != 0;
    let name = if !funded {
        "native_identity_out_of_gas"
    } else if copying {
        "native_identity_copy"
    } else {
        "native_identity_empty"
    };
    let (mut frames, step, m) = invoke(name, vec![r[1], r[2], r[3], r[7], d[5], d[6], d[7], d[4]])?;
    let mut steps = vec![step];
    if copying {
        let request = resources::unique(&m.sends, 17)?;
        let pending = resources::unique(&m.sends, 48)?;
        require(
            request
                == [
                    17,
                    r[1],
                    r[3],
                    r[3] + 1,
                    0,
                    d[5],
                    d[6],
                    r[2],
                    0,
                    d[7],
                    d[7],
                    0,
                ]
                && pending.len() == 6,
            "identity emitted another copy/continuation",
        )?;
        let job = copy::CopyJob {
            run: request[1],
            token: request[2],
            clock: request[3],
            source_namespace: request[4],
            source_owner: request[5],
            source_address: request[6],
            target_owner: request[7],
            target_address: request[8],
            byte_count: request[9],
            valid_bytes: request[10],
            memory: before
                .iter()
                .filter(|(k, _)| **k != (4, r[2], 0x100))
                .map(|(&(namespace, owner, index), v)| MemoryWord {
                    namespace,
                    owner,
                    index,
                    timestamp: v[4],
                    value: v[5..9].try_into().unwrap(),
                })
                .collect(),
        };
        let recipe = json!({"run":job.run,"token":job.token,"clock":job.clock,"source_namespace":job.source_namespace,"source_owner":job.source_owner,"source_address":job.source_address,"target_owner":job.target_owner,"target_address":job.target_address,"byte_count":job.byte_count,"valid_bytes":job.valid_bytes,"memory":job.memory});
        let copied = copy::execute(program, names, job)?;
        require(
            copied.report.initial_cursor == request,
            "identity copy consumed another cursor",
        )?;
        for word in &copied.report.initial_memory {
            let k = (word.namespace, word.owner, word.index);
            let row = before
                .get(&k)
                .ok_or_else(|| invalid("identity copy used unprovided RAM"))?;
            require(
                row[4] == word.timestamp && row[5..9] == word.value,
                "identity copy used another initial history",
            )?;
        }
        let mut a = pending[1..].to_vec();
        a.push(copied.report.completion[3]);
        let (joined, join_step, _) = invoke("native_identity_resume", a)?;
        for part in [copied.frames, joined] {
            require(
                part.len() == frames.len(),
                "identity component directory differs",
            )?;
            for (to, from) in frames.iter_mut().zip(part) {
                to.extend(from);
            }
        }
        steps.push(json!({"replacement_key":null,"operation":{"kind":"copy","job":recipe}}));
        steps.push(join_step);
    }
    let m = validate::word_messages(&program.source, &frames)?;
    let incoming = resources::frontier(&m.receives, &m.sends, 30)?;
    let halt = resources::frontier(&m.sends, &m.receives, 16)?;
    require(
        resources::native_control(&incoming)? == r
            && halt.len() == 9
            && halt[1..3] == r[1..3]
            && halt[3] > r[3],
        "identity request/halt identity differs",
    )?;
    require(
        if funded {
            halt[4] == 0
                && halt[5] == r[7] - price(&d)
                && halt[8] == d[7]
                && (if copying {
                    halt[6..8] == [r[2], 0]
                } else {
                    halt[6..8] == [0, 0]
                })
        } else {
            halt[4] == 2 && halt[5..9] == [0; 4]
        },
        "identity actual gas/status/output descriptor differs",
    )?;
    let mut delta = BTreeMap::<Vec<u64>, i64>::new();
    for (rows, sign) in [(&m.receives, 1), (&m.sends, -1)] {
        for row in rows.iter().filter(|r| r.first() == Some(&1)) {
            *delta.entry(row.clone()).or_default() += sign;
        }
    }
    let mut old = BTreeMap::new();
    let mut after = BTreeMap::new();
    for (row, n) in delta {
        if n == 0 {
            continue;
        }
        require(n == 1 || n == -1, "identity repeated active RAM port")?;
        let k = resources::ram_key(&row)?;
        let map = if n == 1 { &mut old } else { &mut after };
        require(
            map.insert(k, row).is_none(),
            "identity multiple active histories for one key",
        )?;
    }
    require(
        old == before && old.keys().eq(after.keys()),
        "identity complete initial/final RAM keys differ",
    )?;
    for (k, new) in &after {
        require(
            new[4] > before[k][4]
                && new[4] >= r[3]
                && new[4] < halt[3]
                && (k.0 == 0 && k.1 == r[2] || new[5..9] == before[k][5..9]),
            "identity changes borrowed input or fails to advance history",
        )?;
    }
    Ok(NativeFragment {
        steps,
        frames,
        report: json!({"phase":name,"native_control":p,"halt":halt,"exact_current_histories":true}),
        receipt: None,
        native_receipt_v2: None,
        halt,
        initial_resources: before.into_values().collect(),
        final_resources: after.into_values().collect(),
    })
}
