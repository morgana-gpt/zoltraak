//! Ordinary child halt -> genuine saved-parent join -> optional rollback -> copy.
//! The driver owns the actual halt16/child25 emissions and frame map. It must
//! include the real halt body and apply all returned histories as one phase.
//! Missing resources and failed/native outcomes are never invented.
use super::super::resources::ResourceKey;
use super::{phase_copy, rollback};
use crate::dsl::Program;
use crate::programs::evm::validate;
use crate::{Error, ErrorPath, ErrorType, Result};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Frames = Vec<Vec<Vec<u64>>>;
type MemoryKey = (u64, u64, u64);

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

fn check_halt(halt: &[u64]) -> Result<()> {
    require(
        halt.len() == 9 && halt[0] == 16 && halt[4] <= 2,
        "ordinary child halt schema/status",
    )?;
    require(
        halt[4] != 2 || halt[5..9] == [0; 4],
        "exceptional halt must burn gas and have empty output",
    )?;
    require(
        halt[5] <= u64::from(u32::MAX) && halt[7] < 1 << 26 && halt[8] < 1 << 26,
        "child halt gas or returned view width",
    )?;
    require(
        if halt[8] == 0 {
            halt[6] == 0 && halt[7] == 0
        } else {
            halt[6] == halt[2]
        },
        "child return is not its canonical RAM0 view",
    )
}

fn read_row(
    key: MemoryKey,
    lookup: &mut impl FnMut(MemoryKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let row = lookup(key)?;
    require(
        row.is_some(),
        "return needs a genuine generated resource row",
    )?;
    let row = row.unwrap();
    require(
        row.len() == 9 && row[..4] == [1, key.0, key.1, key.2],
        "return lookup supplied a different resource key",
    )?;
    Ok(row)
}

/// Saved 110..112 must already be genuine entry outputs; their absence fails.
/// The returned keys expose every other needed row so the driver can declare
/// missing fresh cold fields under actual demands before calling execute.
pub fn required_return_words(
    halt: &[u64],
    mut lookup: impl FnMut(MemoryKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<MemoryKey>> {
    check_halt(halt)?;
    let child = halt[2];
    let saved0 = read_row((4, child, 0x110), &mut lookup)?;
    let saved1 = read_row((4, child, 0x111), &mut lookup)?;
    let saved2 = read_row((4, child, 0x112), &mut lookup)?;
    require(
        saved0[4] == saved1[4] && saved1[4] == saved2[4] && saved0[4] < halt[3],
        "saved child context has no common strict prior stamp",
    )?;
    let parent = saved0[5];
    let height = saved1[6];
    require(
        parent != child && (1..=1024).contains(&height),
        "saved parent identity or result height",
    )?;
    require(saved2[8] == 0, "saved return context reserved limb")?;
    let mut keys = BTreeSet::from([
        (4, child, 0x110),
        (4, child, 0x111),
        (4, child, 0x112),
        (3, parent, height - 1),
        (4, parent, 0x101),
        (4, parent, 0x3d),
    ]);
    if halt[4] == 0 {
        keys.extend([(4, child, 0x103), (4, parent, 0x103)]);
    }
    let next_clock = halt[3].checked_add(1);
    require(next_clock.is_some(), "return join clock overflow")?;
    let count = halt[8].min(saved2[6]);
    let request = [
        17,
        halt[1],
        halt[3],
        next_clock.unwrap(),
        0,
        halt[6],
        halt[7],
        parent,
        saved2[5],
        count,
        count,
        0,
    ];
    keys.extend(phase_copy::required_copy_words(&request)?);
    Ok(keys.into_iter().collect())
}

fn packet(rows: &[Vec<u64>], tag: u64, width: usize) -> Result<Vec<u64>> {
    let found: Vec<_> = rows
        .iter()
        .filter(|row| row.first() == Some(&tag))
        .collect();
    require(
        found.len() == 1 && found[0].len() == width,
        "return join missing or ambiguous owned phase packet",
    )?;
    Ok(found[0].clone())
}

pub struct ReturnFragment {
    pub steps: Vec<Value>,
    pub frames: Frames,
    pub report: Value,
}

pub fn execute(
    program: &Program,
    names: &[String],
    halt: &[u64],
    lease: &[u64],
    mut lookup: impl FnMut(MemoryKey) -> Result<Option<Vec<u64>>>,
) -> Result<ReturnFragment> {
    check_halt(halt)?;
    require(
        halt[4] == 0,
        "failed child uses the rollback completion path",
    )?;
    require(
        lease == [25, halt[1], halt[2]],
        "return consumes a different child lease",
    )?;
    let keys = required_return_words(halt, |key| lookup(key))?;
    let mut rows = BTreeMap::new();
    // RAM0 belongs to the later copy, not the stack/cold success join.
    for key in keys.into_iter().filter(|key| key.0 != 0) {
        rows.insert(key, read_row(key, &mut lookup)?);
    }
    let child = halt[2];
    let saved0 = &rows[&(4, child, 0x110)];
    let saved1 = &rows[&(4, child, 0x111)];
    let saved2 = &rows[&(4, child, 0x112)];
    let parent = saved0[5];
    let height = saved1[6];
    let result = &rows[&(3, parent, height - 1)];
    let descriptor = &rows[&(4, parent, 0x101)];
    let size = &rows[&(4, parent, 0x3d)];
    let child_refund = &rows[&(4, child, 0x103)];
    let parent_refund = &rows[&(4, parent, 0x103)];
    require(
        child_refund[6..9] == [0; 3] && parent_refund[6..9] == [0; 3],
        "refund record has nonzero reserved limbs",
    )?;
    let mut inputs = halt[1..].to_vec();
    inputs.extend(&saved0[5..9]);
    inputs.extend(&saved1[5..9]);
    inputs.extend(&saved2[5..8]);
    inputs.extend([result[4], descriptor[4], size[4], saved0[4]]);
    inputs.extend([
        child_refund[5],
        parent_refund[5],
        child_refund[4],
        parent_refund[4],
    ]);
    inputs.push(0); // Journal top is unused by the successful join.
    inputs.extend(&result[5..9]);
    inputs.extend(&descriptor[5..9]);
    inputs.extend(&size[5..9]);
    require(inputs.len() == 40, "successful return raw ABI")?;
    let component = "frame_call_return_success";
    let id = names.iter().position(|name| name == component);
    require(id.is_some(), "missing original successful return join")?;
    let joined = program.run(id.unwrap() as u32, &inputs, |_, _, _, _| {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "unexpected successful return advice",
        ))
    })?;
    validate::local_frames(&program.source, &joined.frames)?;
    let messages = validate::word_messages(&program.source, &joined.frames)?;
    require(
        messages.receives.len() == rows.len() + 2 && messages.sends.len() == rows.len() + 2,
        "successful return join has an unexpected endpoint",
    )?;
    for owned in [halt, lease] {
        require(
            messages
                .receives
                .iter()
                .filter(|row| row.as_slice() == owned)
                .count()
                == 1,
            "return join did not consume the actual halt and lease",
        )?;
    }
    for (key, before) in &rows {
        require(
            messages
                .receives
                .iter()
                .filter(|row| *row == before)
                .count()
                == 1,
            "return join received a fabricated or stale resource history",
        )?;
        let after: Vec<_> = messages
            .sends
            .iter()
            .filter(|row| row.len() == 9 && row[..4] == [1, key.0, key.1, key.2])
            .collect();
        require(
            after.len() == 1 && after[0][4] == halt[3] && before[4] < halt[3],
            "return join did not advance the exact resource history",
        )?;
    }
    let request = packet(&messages.sends, 17, 12)?;
    let pending = packet(&messages.sends, 7, 11)?;
    require(
        request[1] == halt[1]
            && request[2] == halt[3]
            && halt[3].checked_add(1) == Some(request[3])
            && request[4..9] == [0, halt[6], halt[7], parent, saved2[5]]
            && request[9] == halt[8].min(saved2[6])
            && request[10] == request[9]
            && request[11] == 0,
        "return join produced a different borrowed-output copy",
    )?;
    // The join writes only stack/cold records, so these RAM0 source/target
    // histories are still current. The copy adapter refuses missing providers.
    let copied = phase_copy::execute(program, names, &request, &pending, |key| lookup(key))?;
    let report = json!({"halt":halt,"lease":lease,"parent":parent,
        "join_component":component,"join_inputs":inputs,
        "join_current_histories":rows.values().collect::<Vec<_>>(),"copy":copied.report,
        "scope":"actual success-join/copy/resume frames; caller owns ordinary RETURN producer/frame map and applies complete phase"});
    let mut frames = joined.frames;
    require(
        frames.len() == copied.frames.len(),
        "return fragment component directory",
    )?;
    for (saved, produced) in frames.iter_mut().zip(copied.frames) {
        saved.extend(produced);
    }
    let mut steps = vec![json!({"replacement_key":null,
        "operation":{"kind":"kernel","component":component,"inputs":inputs}})];
    steps.extend(copied.steps);
    Ok(ReturnFragment {
        steps,
        frames,
        report,
    })
}

pub fn required_failure_resources(
    halt: &[u64],
    head: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<ResourceKey>> {
    check_halt(halt)?;
    require(
        halt[4] != 0 && head.len() == 4 && head[..2] == [21, halt[1]] && head[2] <= halt[3],
        "failed return lacks actual journal head",
    )?;
    let mut keys: BTreeSet<_> = required_return_words(halt, |k| {
        lookup(&ResourceKey::Memory {
            namespace: k.0,
            owner: k.1,
            index: k.2,
        })
    })?
    .into_iter()
    .map(|k| ResourceKey::Memory {
        namespace: k.0,
        owner: k.1,
        index: k.2,
    })
    .collect();
    let saved = read_row((4, halt[2], 0x112), &mut |k| {
        lookup(&ResourceKey::Memory {
            namespace: k.0,
            owner: k.1,
            index: k.2,
        })
    })?;
    let clock = halt[3].checked_add(1).ok_or_else(|| {
        Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "return rollback clock overflow",
        )
    })?;
    keys.extend(rollback::required_resources(
        &[9, halt[1], clock, head[3], saved[7], halt[2]],
        |key| lookup(key),
    )?);
    Ok(keys.into_iter().collect())
}

/// Actual failed/reverted child -> actual undo loop -> existing copy/resume.
/// Refund fields are deliberately absent: a failed child's refund is not merged.
pub fn execute_failure(
    program: &Program,
    names: &[String],
    halt: &[u64],
    lease: &[u64],
    head: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<ReturnFragment> {
    check_halt(halt)?;
    require(
        halt[4] != 0
            && lease == [25, halt[1], halt[2]]
            && head.len() == 4
            && head[..2] == [21, halt[1]]
            && head[2] <= halt[3],
        "failure return requires actual halt/child lease/current head",
    )?;
    let mut rows = BTreeMap::new();
    let keys = required_return_words(halt, |k| {
        lookup(&ResourceKey::Memory {
            namespace: k.0,
            owner: k.1,
            index: k.2,
        })
    })?;
    for key in keys.into_iter().filter(|key| key.0 != 0) {
        rows.insert(
            key,
            read_row(key, &mut |k| {
                lookup(&ResourceKey::Memory {
                    namespace: k.0,
                    owner: k.1,
                    index: k.2,
                })
            })?,
        );
    }
    let saved0 = &rows[&(4, halt[2], 0x110)];
    let saved1 = &rows[&(4, halt[2], 0x111)];
    let saved2 = &rows[&(4, halt[2], 0x112)];
    let parent = saved0[5];
    let result = &rows[&(3, parent, saved1[6] - 1)];
    let descriptor = &rows[&(4, parent, 0x101)];
    let size = &rows[&(4, parent, 0x3d)];
    let mut inputs = halt[1..].to_vec();
    inputs.extend_from_slice(&saved0[5..9]);
    inputs.extend_from_slice(&saved1[5..9]);
    inputs.extend_from_slice(&saved2[5..8]);
    inputs.extend([result[4], descriptor[4], size[4], saved0[4]]);
    inputs.extend([0; 4]);
    inputs.push(head[3]);
    inputs.extend_from_slice(&result[5..9]);
    inputs.extend_from_slice(&descriptor[5..9]);
    inputs.extend_from_slice(&size[5..9]);
    inputs.push(head[2]);
    require(inputs.len() == 41, "failure return raw ABI differs")?;
    let invoke = |name: &str,
                  inputs: &[u64]|
     -> Result<(Frames, crate::programs::evm::validate::WordMessages)> {
        let ids: Vec<_> = names
            .iter()
            .enumerate()
            .filter(|(_, n)| n.as_str() == name)
            .map(|(id, _)| id)
            .collect();
        require(
            names.len() == program.source.components.len() && ids.len() == 1,
            "failure return kernel missing/ambiguous",
        )?;
        let e = program.run(ids[0] as u32, inputs, |_, _, _, _| {
            Err(Error::new(
                ErrorPath::Witness,
                ErrorType::ProofRejected,
                "unexpected failure-return advice",
            ))
        })?;
        validate::local_frames(&program.source, &e.frames)?;
        let messages = validate::word_messages(&program.source, &e.frames)?;
        Ok((e.frames, messages))
    };
    let (mut frames, messages) = invoke("frame_call_return_failure", &inputs)?;
    require(
        messages.receives.len() == 9
            && messages.sends.len() == 8
            && messages.receives.contains(&halt.to_vec())
            && messages.receives.contains(&lease.to_vec())
            && messages.receives.contains(&head.to_vec()),
        "failure join owned cut differs",
    )?;
    for (key, before) in &rows {
        require(
            messages.receives.iter().filter(|r| *r == before).count() == 1 && before[4] < halt[3],
            "failure join did not consume actual current RAM",
        )?;
        let after: Vec<_> = messages
            .sends
            .iter()
            .filter(|r| r.len() == 9 && r[..4] == [1, key.0, key.1, key.2])
            .collect();
        require(
            after.len() == 1 && after[0][4] == halt[3],
            "failure join output RAM key/clock differs",
        )?;
        let wanted = if key == &(3, parent, saved1[6] - 1) {
            vec![0; 4]
        } else if key == &(4, parent, 0x101) {
            vec![halt[6], halt[7], halt[8], 0]
        } else if key == &(4, parent, 0x3d) {
            vec![halt[8], 0, 0, 0]
        } else {
            before[5..9].to_vec()
        };
        require(
            after[0][5..9] == wanted,
            "failure join changed an unexpected RAM payload",
        )?;
    }
    let cursor = packet(&messages.sends, 9, 6)?;
    let pending = packet(&messages.sends, 26, 17)?;
    require(
        cursor == [9, halt[1], halt[3] + 1, head[3], saved2[7], halt[2]],
        "failure join emitted another rollback scope",
    )?;
    let reverted = rollback::execute(program, names, &cursor, |key| lookup(key))?;
    let mut joined_inputs = pending[1..].to_vec();
    joined_inputs.push(reverted.completion[3]);
    let (joined_frames, joined) = invoke("frame_call_return_after_rollback", &joined_inputs)?;
    require(
        joined.receives == vec![pending.clone(), reverted.completion.clone()]
            && packet(&joined.sends, 21, 4)? == [21, halt[1], reverted.completion[3], saved2[7]],
        "rollback join did not restore exact head/continuation",
    )?;
    let request = packet(&joined.sends, 17, 12)?;
    let saved = packet(&joined.sends, 7, 11)?;
    require(
        request[1] == halt[1]
            && request[2] == halt[3]
            && request[3] == reverted.completion[3]
            && request[4..9] == [0, halt[6], halt[7], parent, saved2[5]]
            && request[9] == halt[8].min(saved2[6])
            && request[10] == request[9]
            && request[11] == 0,
        "postrollback return copy fields differ",
    )?;
    let copied = phase_copy::execute(program, names, &request, &saved, |k| {
        lookup(&ResourceKey::Memory {
            namespace: k.0,
            owner: k.1,
            index: k.2,
        })
    })?;
    for part in [reverted.frames, joined_frames, copied.frames] {
        require(
            part.len() == frames.len(),
            "failed return frame directory differs",
        )?;
        for (to, visits) in frames.iter_mut().zip(part) {
            to.extend(visits);
        }
    }
    let mut steps = vec![
        json!({"replacement_key":null,"operation":{"kind":"kernel","component":"frame_call_return_failure","inputs":inputs}}),
    ];
    steps.extend(reverted.steps);
    steps.push(json!({"replacement_key":null,"operation":{"kind":"kernel","component":"frame_call_return_after_rollback","inputs":joined_inputs}}));
    steps.extend(copied.steps);
    Ok(ReturnFragment {
        steps,
        frames,
        report: json!({"halt":halt,"lease":lease,"head_before":head,"completion":reverted.completion,
        "copy":copied.report,"scope":"actual failed child rollback/copy/resume; complete message closure required","refund_merged":false}),
    })
}
