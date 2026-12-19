//! Shared owned journal rollback using the existing revert_word/revert_done.
//! Every decoded header/key/value comes from current journal RAM; every undo
//! target comes from a genuine current KV row. Nothing is zero-defaulted.
use super::super::resources::{ResourceKey, resource_clock, resource_key};
use crate::programs::evm::validate;
use crate::{Error, ErrorPath, ErrorType, Result, dsl::Program};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
type Resources = BTreeMap<ResourceKey, Vec<u64>>;
fn require(ok: bool, reason: &'static str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            reason,
        ))
    }
}
fn ram(run: u64, index: u64, namespace: u64) -> ResourceKey {
    ResourceKey::Memory {
        namespace,
        owner: run,
        index,
    }
}
fn cursor(packet: &[u64]) -> Result<()> {
    require(
        packet.len() == 6 && packet[0] == 9 && packet[2] != 0 && packet[3] >= packet[4],
        "rollback cursor schema/clock/mark",
    )
}
fn read(
    key: &ResourceKey,
    clock: u64,
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let row = lookup(key)?.ok_or_else(|| {
        Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "rollback current resource is missing",
        )
    })?;
    require(
        resource_key(&row)? == *key && resource_clock(&row) < clock,
        "rollback lookup returned another/non-prior history",
    )?;
    Ok(row)
}
fn undo(header: &[u64], key: &[u64]) -> Result<ResourceKey> {
    let kind = header[7] >> 32;
    require(
        ((11..=17).contains(&kind) && kind != 15) || kind == 22,
        "rollback header has a nonrevertible namespace",
    )?;
    Ok(ResourceKey::Kv {
        kind,
        owner: [header[5], header[6], header[7] & u64::from(u32::MAX)],
        scope: header[8],
        key: key[5..9].try_into().unwrap(),
    })
}
/// Preflight reads actual headers/key cells only to enumerate undo target keys.
/// Current values are still checked afresh while each actual pop executes.
pub fn required_resources(
    packet: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<ResourceKey>> {
    cursor(packet)?;
    let mut keys = BTreeSet::new();
    for index in packet[4]..packet[3] {
        for namespace in 8..=10 {
            keys.insert(ram(packet[1], index, namespace));
        }
        // Missing triples are requested first, never interpreted as zeros.
        // Retry after real declarations to expose their actual undo targets.
        let header_key = ram(packet[1], index, 8);
        let key_key = ram(packet[1], index, 9);
        let header = lookup(&header_key)?;
        let key = lookup(&key_key)?;
        for (expected, row) in [(&header_key, &header), (&key_key, &key)] {
            if let Some(row) = row {
                require(
                    resource_key(row)? == *expected && resource_clock(row) < packet[2],
                    "rollback preflight found another/non-prior journal history",
                )?;
            }
        }
        if let (Some(header), Some(key)) = (header, key) {
            keys.insert(undo(&header, &key)?);
        }
    }
    Ok(keys.into_iter().collect())
}
pub struct Rollback {
    pub steps: Vec<Value>,
    pub frames: Vec<Vec<Vec<u64>>>,
    pub completion: Vec<u64>,
    pub initial_resources: Vec<Vec<u64>>,
    pub final_resources: Vec<Vec<u64>>,
}
fn invoke(
    program: &Program,
    names: &[String],
    name: &str,
    inputs: &[u64],
) -> Result<(Vec<Vec<Vec<u64>>>, validate::WordMessages)> {
    let ids: Vec<_> = names
        .iter()
        .enumerate()
        .filter(|(_, n)| n.as_str() == name)
        .map(|(id, _)| id)
        .collect();
    require(
        names.len() == program.source.components.len() && ids.len() == 1,
        "rollback kernel directory is missing/ambiguous",
    )?;
    let e = program.run(ids[0] as u32, inputs, |_, _, _, _| {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "unexpected rollback advice",
        ))
    })?;
    validate::local_frames(&program.source, &e.frames)?;
    let messages = validate::word_messages(&program.source, &e.frames)?;
    Ok((e.frames, messages))
}
pub fn execute(
    program: &Program,
    names: &[String],
    packet: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Rollback> {
    cursor(packet)?;
    let mut current = packet.to_vec();
    let mut initial = Resources::new();
    let mut after = Resources::new();
    let mut frames = vec![vec![]; program.source.components.len()];
    let mut steps = vec![];
    while current[3] > current[4] {
        let index = current[3] - 1;
        let clock = current[2];
        let mut rows = vec![];
        for namespace in 8..=10 {
            let key = ram(current[1], index, namespace);
            let row = if let Some(row) = after.get(&key) {
                row.clone()
            } else {
                read(&key, clock, &mut lookup)?
            };
            require(
                resource_clock(&row) < clock,
                "rollback journal history did not advance monotonically",
            )?;
            initial.entry(key).or_insert_with(|| row.clone());
            rows.push(row);
        }
        require(
            rows.iter().all(|row| row[4] == rows[0][4]),
            "rollback journal triple clocks disagree",
        )?;
        let target = undo(&rows[0], &rows[1])?;
        let value = if let Some(row) = after.get(&target) {
            row.clone()
        } else {
            read(&target, clock, &mut lookup)?
        };
        require(
            resource_clock(&value) < clock,
            "rollback KV history did not advance monotonically",
        )?;
        initial
            .entry(target.clone())
            .or_insert_with(|| value.clone());
        let mut inputs = current[1..].to_vec();
        for row in &rows {
            inputs.extend_from_slice(&row[5..9]);
        }
        inputs.extend_from_slice(&value[11..15]);
        inputs.extend([rows[0][4], rows[1][4], rows[2][4], value[10]]);
        require(inputs.len() == 25, "rollback pop raw ABI differs")?;
        let (produced, messages) = invoke(program, names, "revert_word", &inputs)?;
        require(
            messages.receives.len() == 5
                && messages.sends.len() == 5
                && messages
                    .receives
                    .iter()
                    .filter(|row| **row == current)
                    .count()
                    == 1,
            "rollback pop owned cut differs",
        )?;
        let mut expected = rows.clone();
        expected.push(value);
        for old in &expected {
            require(
                messages.receives.iter().filter(|row| *row == old).count() == 1,
                "rollback pop consumed a different current resource",
            )?;
        }
        let next = vec![
            9,
            current[1],
            clock.checked_add(1).ok_or_else(|| {
                Error::new(
                    ErrorPath::Witness,
                    ErrorType::ProofRejected,
                    "rollback clock overflow",
                )
            })?,
            index,
            current[4],
            current[5],
        ];
        require(
            messages.sends.iter().filter(|row| **row == next).count() == 1,
            "rollback pop emitted a different cursor",
        )?;
        for old in &expected {
            let key = resource_key(old)?;
            let found: Vec<_> = messages
                .sends
                .iter()
                .filter(|row| {
                    row.first() == Some(&1) && resource_key(row).ok().as_ref() == Some(&key)
                })
                .collect();
            require(
                found.len() == 1 && resource_clock(found[0]) == clock,
                "rollback pop resource key/clock differs",
            )?;
            let wanted = if key == target {
                rows[2][5..9].to_vec()
            } else {
                vec![0; 4]
            };
            let first = if found[0].len() == 9 { 5 } else { 11 };
            require(
                found[0][first..] == wanted,
                "rollback pop did not restore/clear exact values",
            )?;
            after.insert(key, found[0].clone());
        }
        for (saved, visits) in frames.iter_mut().zip(produced) {
            saved.extend(visits);
        }
        steps.push(json!({"replacement_key":null,"operation":{"kind":"kernel","component":"revert_word","inputs":inputs}}));
        current = next;
    }
    let inputs = current[1..].to_vec();
    let (produced, messages) = invoke(program, names, "revert_done", &inputs)?;
    let completion = vec![8, current[1], current[5], current[2], current[4]];
    require(
        messages.receives == vec![current] && messages.sends == vec![completion.clone()],
        "rollback terminal does not bind exact mark/identity",
    )?;
    for (saved, visits) in frames.iter_mut().zip(produced) {
        saved.extend(visits);
    }
    steps.push(json!({"replacement_key":null,"operation":{"kind":"kernel","component":"revert_done","inputs":inputs}}));
    Ok(Rollback {
        steps,
        frames,
        completion,
        initial_resources: initial.into_values().collect(),
        final_resources: after.into_values().collect(),
    })
}
