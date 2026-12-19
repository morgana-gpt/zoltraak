//! Reuse the existing copy protocol and its actual saved opcode continuation.
//! The caller owns both emitted packets and must declare every missing fresh
//! RAM word, then apply this fragment against its current resource ledger.
use crate::dsl::Program;
use crate::programs::evm::{
    control::{ExecutionControl, HEIGHT_BITS, MEMORY_BITS},
    copy::{self, MemoryWord},
    validate,
};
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

/// The exact union of source-valid and target-full word ranges. Sources past
/// valid_bytes are not read; padding is performed by the existing copy worker.
/// A missing RAM0 key remains a declaration request, never free zero advice.
pub fn required_copy_words(request: &[u64]) -> Result<Vec<MemoryKey>> {
    require(
        request.len() == 12 && request[0] == 17,
        "copy request schema",
    )?;
    require(
        request[2] < request[3]
            && matches!(request[4], 0 | 2 | 5)
            && request[10] <= request[9]
            && request[9] < 1 << 26
            && request[8] < 1 << 26
            && request[11] <= 1,
        "copy request clock, namespace, length or direction bounds",
    )?;
    let target_end = request[8].checked_add(request[9]);
    require(
        target_end.is_some_and(|end| end < 1 << 26),
        "copy target range exceeds bounded worker domain",
    )?;
    let source_end = request[6].checked_add(request[10]);
    require(source_end.is_some(), "copy source valid range overflow")?;
    let mut keys = BTreeSet::new();
    if request[10] != 0 {
        for index in request[6] / 32..source_end.unwrap().div_ceil(32) {
            keys.insert((request[4], request[5], index));
        }
    }
    if request[9] != 0 {
        for index in request[8] / 32..target_end.unwrap().div_ceil(32) {
            keys.insert((0, request[7], index));
        }
    }
    Ok(keys.into_iter().collect())
}

pub struct CopyFragment {
    pub steps: Vec<Value>,
    pub frames: Frames,
    pub report: Value,
}

/// Accept only an actual initial request17 and saved continuation7 emitted by
/// the opcode/LOG/return phase. Source and target owners need not equal the
/// resumed frame: LOG snapshots and child-return views deliberately differ.
pub fn execute(
    program: &Program,
    names: &[String],
    request: &[u64],
    pending: &[u64],
    mut lookup: impl FnMut(MemoryKey) -> Result<Option<Vec<u64>>>,
) -> Result<CopyFragment> {
    let keys = required_copy_words(request)?;
    require(
        pending.len() == 11 && pending[0] == 7 && pending[1..3] == request[1..3],
        "copy request and saved continuation disagree",
    )?;
    let mut memory = vec![];
    let mut initial = BTreeMap::new();
    for (namespace, owner, index) in keys {
        let row = lookup((namespace, owner, index))?;
        require(
            row.is_some(),
            "copy lacks an actual generated source/target provider",
        )?;
        let row = row.unwrap();
        require(
            row.len() == 9 && row[..4] == [1, namespace, owner, index],
            "copy provider row has a different RAM key",
        )?;
        memory.push(MemoryWord {
            namespace,
            owner,
            index,
            timestamp: row[4],
            value: row[5..9].try_into().unwrap(),
        });
        initial.insert((namespace, owner, index), row);
    }
    let job = json!({"run":request[1],"token":request[2],"clock":request[3],
        "source_namespace":request[4],"source_owner":request[5],
        "source_address":request[6],"target_owner":request[7],
        "target_address":request[8],"byte_count":request[9],
        "valid_bytes":request[10],"memory":memory});
    let copied = copy::execute(program, names, serde_json::from_value(job.clone())?)?;
    require(
        copied.report.initial_cursor == request,
        "copy service consumed a different request or direction",
    )?;
    // Independently reject any hidden missing-RAM fallback, even if a future
    // coordinator case starts loading a word beyond the preflighted union.
    for word in &copied.report.initial_memory {
        let mut row = vec![1, word.namespace, word.owner, word.index, word.timestamp];
        row.extend(word.value);
        require(
            initial.get(&(word.namespace, word.owner, word.index)) == Some(&row),
            "copy service initial history was not preflighted from the ledger",
        )?;
    }
    let completion = &copied.report.completion;
    require(
        completion.len() == 4 && completion[0] == 6 && completion[1..3] == request[1..3],
        "copy service returned a different completion ticket",
    )?;
    let component = "copy_resume";
    let id = names.iter().position(|name| name == component);
    require(id.is_some(), "missing original copy resume component")?;
    let mut inputs = pending[1..].to_vec();
    inputs.push(completion[3]);
    require(inputs.len() == 11, "copy resume raw ABI")?;
    let resume = program.run(id.unwrap() as u32, &inputs, |_, _, _, _| {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "unexpected copy resume advice",
        ))
    })?;
    validate::local_frames(&program.source, &resume.frames)?;
    let messages = validate::word_messages(&program.source, &resume.frames)?;
    require(
        messages.receives.len() == 2 && messages.sends.len() == 1,
        "copy resume has an unexpected private/resource endpoint",
    )?;
    for packet in [pending, completion.as_slice()] {
        require(
            messages
                .receives
                .iter()
                .filter(|row| row.as_slice() == packet)
                .count()
                == 1,
            "copy resume did not consume its exact owned packets",
        )?;
    }
    require(
        pending[7] <= u64::from(u32::MAX)
            && pending[8] < 1 << HEIGHT_BITS
            && pending[10] < 1 << MEMORY_BITS,
        "saved copy continuation gas, height or paid-memory width",
    )?;
    // The raw continuation has separate gas/height/paid words; compiled tag2
    // transports their checked 32/11/21-bit packing as one word (9 total).
    let expected_hot = ExecutionControl {
        dispatch: pending[3],
        run: pending[1],
        clock: completion[3],
        frame: pending[4],
        code: pending[5],
        pc: pending[6],
        gas: pending[7] as u32,
        height: pending[8] as u16,
        code_size: pending[9],
        memory_words: pending[10] as u32,
    }
    .to_tuple()?;
    let hot: Vec<_> = messages
        .sends
        .iter()
        .filter(|row| row.first() == Some(&2))
        .collect();
    require(
        hot.len() == 1 && hot[0] == &expected_hot,
        "copy resume changed the saved hot continuation",
    )?;
    let report = json!({"request":request,"pending":pending,"copy":copied.report,
        "resume_component":component,"resume_inputs":inputs,"hot":expected_hot,
        "scope":"actual copy and resume frames; caller must authenticate open packets and current-to-final resource histories"});
    let mut frames = copied.frames;
    require(
        frames.len() == resume.frames.len(),
        "copy fragment component directory",
    )?;
    for (saved, produced) in frames.iter_mut().zip(resume.frames) {
        saved.extend(produced);
    }
    Ok(CopyFragment {
        steps: vec![
            json!({"replacement_key":null,"operation":{"kind":"copy","job":job}}),
            json!({"replacement_key":null,"operation":{"kind":"kernel","component":component,"inputs":inputs}}),
        ],
        frames,
        report,
    })
}
