//! Actual resolved ordinary CALL -> existing empty-code value transfer.
//! No child, halt, lease, allocator or copy phase is invented. The caller owns
//! the actual prepare/resolver emissions and applies this complete 29->2 phase.
//! Every active history must already have a genuine provider; preflight merely
//! lists keys and never declares resources. This is not a complete message.
use super::super::resources::ResourceKey;
use crate::{Error, ErrorPath, ErrorType, Result};
use crate::{
    dsl::Program,
    programs::evm::{control::ExecutionControl, validate},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const COMPONENT: &str = "helper_CALL_0xF1_entry_empty_transfer";
type Frames = Vec<Vec<Vec<u64>>>;

fn require(condition: bool, reason: &'static str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            reason,
        ))
    }
}
fn ram(namespace: u64, owner: u64, index: u64) -> ResourceKey {
    ResourceKey::Memory {
        namespace,
        owner,
        index,
    }
}
fn kv(owner: [u64; 3], scope: u64, key: u64) -> ResourceKey {
    ResourceKey::Kv {
        kind: 16,
        owner,
        scope,
        key: [key, 0, 0, 0],
    }
}
fn row_key(row: &[u64]) -> Result<ResourceKey> {
    require(
        row.first() == Some(&1),
        "empty transfer received a non-resource row",
    )?;
    match row.len() {
        9 => Ok(ram(row[1], row[2], row[3])),
        15 => Ok(ResourceKey::Kv {
            kind: row[1],
            owner: row[2..5].try_into().unwrap(),
            scope: row[5],
            key: row[6..10].try_into().unwrap(),
        }),
        _ => Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "empty transfer resource has a different schema",
        )),
    }
}
fn stamp(row: &[u64]) -> u64 {
    row[if row.len() == 9 { 4 } else { 10 }]
}
fn value(row: &[u64]) -> &[u64] {
    let first = if row.len() == 9 { 5 } else { 11 };
    &row[first..]
}

fn domain(resolved: &[u64], head: &[u64]) -> Result<([u64; 3], [u64; 3], u64)> {
    require(
        resolved.len() == 43 && resolved[0] == 29 && resolved[4] == 0xf1,
        "empty transfer requires the actual complete resolved CALL packet",
    )?;
    require(
        resolved[32..39] == [0; 7]
            && resolved[40..43] == [0, 0, 1]
            && resolved[24..28].iter().any(|&limb| limb != 0),
        "empty transfer supports existing ordinary empty-code nonzero-value recipients only",
    )?;
    let sender = [
        resolved[13],
        resolved[14],
        resolved[15] & u64::from(u32::MAX),
    ];
    let target: [u64; 3] = resolved[17..20].try_into().unwrap();
    let scope = (resolved[15] >> 32) | (resolved[16] << 32);
    require(
        target[2] <= u64::from(u32::MAX)
            && sender != target
            && resolved[16] >> 32 == 0
            && (1..=1024).contains(&resolved[9])
            && resolved[11] < 1 << 21
            && resolved[8] <= u64::from(u32::MAX) - 2300
            && (resolved[12] <= 255 || resolved[12] == 65536),
        "empty transfer context, widths or continuation domain",
    )?;
    require(
        head.len() == 4
            && head[0] == 21
            && head[1] == resolved[1]
            && head[2] <= resolved[3]
            && resolved[3].checked_add(1).is_some()
            && head[3].checked_add(2).is_some(),
        "empty transfer actual journal head/clock domain",
    )?;
    Ok((sender, target, scope))
}

/// Driver declares missing journal words only under its actual demand24/cursor23.
/// Six active cells are needed; the metadata-exists1 third append is inactive.
pub fn required_resources(resolved: &[u64], head: &[u64]) -> Result<Vec<ResourceKey>> {
    let (sender, target, scope) = domain(resolved, head)?;
    let mut keys = BTreeSet::from([
        ram(4, resolved[5], 0x104),
        ram(3, resolved[5], resolved[9] - 1),
        kv(sender, scope, 0),
        kv(target, scope, 0),
        kv(target, scope, 2),
    ]);
    for index in [head[3], head[3] + 1] {
        for namespace in 8..=10 {
            keys.insert(ram(namespace, resolved[1], index));
        }
    }
    Ok(keys.into_iter().collect())
}

pub struct EmptyTransferFragment {
    pub steps: Vec<Value>,
    pub frames: Frames,
    pub report: Value,
    pub control: Vec<u64>,
    pub final_head: Vec<u64>,
    pub initial_resources: Vec<Vec<u64>>,
    pub final_resources: Vec<Vec<u64>>,
}

pub fn execute(
    program: &Program,
    names: &[String],
    resolved: &[u64],
    head: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<EmptyTransferFragment> {
    let (sender, target, scope) = domain(resolved, head)?;
    let mut before = BTreeMap::new();
    for key in required_resources(resolved, head)? {
        let row = lookup(&key)?;
        require(
            row.is_some(),
            "empty transfer needs a genuine current resource provider",
        )?;
        let row = row.unwrap();
        require(
            row_key(&row)? == key && stamp(&row) < resolved[3],
            "empty transfer callback supplied a wrong/stale resource",
        )?;
        before.insert(key, row);
    }
    let depth = &before[&ram(4, resolved[5], 0x104)];
    let result = &before[&ram(3, resolved[5], resolved[9] - 1)];
    let sender_balance = &before[&kv(sender, scope, 0)];
    let target_balance = &before[&kv(target, scope, 0)];
    let metadata = &before[&kv(target, scope, 2)];
    require(
        value(depth)[1..] == [0; 3]
            && value(depth)[0] < 1024
            && stamp(result) == resolved[2]
            && value(result) == [0; 4]
            && value(metadata) == &resolved[39..43],
        "empty transfer depth/result/metadata differs",
    )?;
    let mut journal_stamps = [0; 2];
    for (offset, common) in journal_stamps.iter_mut().enumerate() {
        let rows: Vec<_> = (8..=10)
            .map(|ns| &before[&ram(ns, resolved[1], head[3] + offset as u64)])
            .collect();
        *common = stamp(rows[0]);
        require(
            rows.iter()
                .all(|row| stamp(row) == *common && value(row) == [0; 4]),
            "empty transfer journal append needs coupled genuine cleared triples",
        )?;
    }
    // All unused raw words are inactive ABI advice, not missing resource rows.
    // The actual messages below must cancel every dormant triple pair exactly.
    let mut inputs = vec![0; 120];
    inputs[..42].copy_from_slice(&resolved[1..]);
    inputs[42..44].copy_from_slice(&[value(depth)[0], stamp(depth)]);
    inputs[44..48].copy_from_slice(value(sender_balance));
    inputs[48] = stamp(sender_balance);
    inputs[69] = head[3];
    inputs[70..74].copy_from_slice(value(target_balance));
    inputs[74] = stamp(target_balance);
    inputs[75] = stamp(metadata);
    inputs[112..114].copy_from_slice(&journal_stamps);
    inputs[119] = head[2];
    require(
        names.len() == program.source.components.len(),
        "empty transfer component directory differs",
    )?;
    let ids: Vec<_> = names
        .iter()
        .enumerate()
        .filter(|(_, name)| name.as_str() == COMPONENT)
        .map(|(id, _)| id)
        .collect();
    require(
        ids.len() == 1,
        "missing/ambiguous original empty-transfer kernel",
    )?;
    let execution = program.run(ids[0] as u32, &inputs, |_, _, _, _| {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "unexpected empty-transfer advice",
        ))
    })?;
    validate::local_frames(&program.source, &execution.frames)?;
    let messages = validate::word_messages(&program.source, &execution.frames)?;
    require(
        messages.receives.len() == 16
            && messages.sends.len() == 16
            && messages
                .receives
                .iter()
                .filter(|row| row.as_slice() == resolved)
                .count()
                == 1
            && messages
                .receives
                .iter()
                .filter(|row| row.as_slice() == head)
                .count()
                == 1
            && messages
                .receives
                .iter()
                .all(|row| matches!(row.first(), Some(1 | 21 | 29)))
            && messages
                .sends
                .iter()
                .all(|row| matches!(row.first(), Some(1 | 2 | 21))),
        "empty transfer emitted a different owned phase or extra endpoint",
    )?;
    let control = ExecutionControl {
        dispatch: resolved[12],
        run: resolved[1],
        clock: resolved[3] + 1,
        frame: resolved[5],
        code: resolved[6],
        pc: resolved[7],
        gas: if resolved[12] == 65536 {
            0
        } else {
            (resolved[8] + 2300) as u32
        },
        height: resolved[9] as u16,
        code_size: resolved[10],
        memory_words: resolved[11] as u32,
    }
    .to_tuple()?;
    let final_head = vec![21, resolved[1], resolved[3] + 1, head[3] + 2];
    require(
        messages.sends.iter().filter(|row| **row == control).count() == 1
            && messages
                .sends
                .iter()
                .filter(|row| **row == final_head)
                .count()
                == 1,
        "empty transfer did not restore the exact parent control/head",
    )?;
    let mut delta = BTreeMap::<Vec<u64>, i64>::new();
    for (rows, sign) in [(&messages.receives, 1), (&messages.sends, -1)] {
        for row in rows.iter().filter(|row| row.first() == Some(&1)) {
            *delta.entry(row.clone()).or_default() += sign;
        }
    }
    let mut final_resources = before.clone();
    let mut inputs_seen = BTreeSet::new();
    let mut outputs_seen = BTreeSet::new();
    for (row, count) in delta {
        if count == 0 {
            continue;
        }
        require(
            count.abs() == 1,
            "empty transfer repeated an active resource",
        )?;
        let key = row_key(&row)?;
        let old = before.get(&key);
        require(
            old.is_some(),
            "empty transfer has an unprovided noncanceled history",
        )?;
        if count > 0 {
            require(
                old.unwrap() == &row && inputs_seen.insert(key),
                "empty transfer active input differs",
            )?;
        } else {
            require(
                stamp(&row) == resolved[3] && outputs_seen.insert(key.clone()),
                "empty transfer active output has a wrong/repeated timestamp",
            )?;
            final_resources.insert(key, row);
        }
    }
    require(
        inputs_seen == outputs_seen
            && inputs_seen.len() == 10
            && messages.receives.iter().any(|row| row == metadata),
        "empty transfer active resources or genuine metadata pair differ",
    )?;
    let report = json!({"component":COMPONENT,"resolved_packet":resolved,"head_before":head,
        "head_after":final_head,"control_after":control,"inputs":inputs,
        "scope":"conditional existing-empty recipient transfer; actual prepare/resolver/current providers/full message closure remain caller obligations",
        "no_child_lease_allocator_halt_or_copy":true,"active_journal_entries":2});
    let steps = vec![
        json!({"replacement_key":null,"operation":{"kind":"kernel","component":COMPONENT,"inputs":inputs}}),
    ];
    Ok(EmptyTransferFragment {
        steps,
        frames: execution.frames,
        report,
        control,
        final_head,
        initial_resources: before.into_values().collect(),
        final_resources: final_resources.into_values().collect(),
    })
}
