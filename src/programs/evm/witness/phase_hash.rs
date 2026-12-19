//! Reuse the slice-hash protocol for an actual owned KECCAK256 request.
//! The caller must declare every missing source word under its frame demand,
//! then apply the returned fragment against its current resource ledger.
use crate::dsl::Program;
use crate::programs::evm::{
    control::{ExecutionControl, HEIGHT_BITS, MEMORY_BITS},
    copy::MemoryWord,
    hash_slices, validate,
};
use crate::{Error, ErrorPath, ErrorType, Result};
use serde_json::{Value, json};
use std::collections::BTreeMap;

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

/// All and only source words touched by the selected byte range. A missing
/// RAM word is a declaration request for the caller, never free zero advice.
pub fn required_hash_words(request: &[u64]) -> Result<Vec<MemoryKey>> {
    require(
        request.len() == 8 && request[0] == 32,
        "hash request schema",
    )?;
    require(request[4] == 0, "opcode hash source must be frame RAM")?;
    if request[7] == 0 {
        return Ok(vec![]);
    }
    let end = request[6].checked_add(request[7]);
    require(end.is_some(), "hash source range overflow")?;
    let first = request[6] / 32;
    let last = end.unwrap().div_ceil(32);
    Ok((first..last).map(|index| (0, request[5], index)).collect())
}

pub struct HashFragment {
    pub steps: Vec<Value>,
    pub frames: Frames,
    pub report: Value,
}

pub fn execute(
    program: &Program,
    names: &[String],
    request: &[u64],
    pending: &[u64],
    mut lookup: impl FnMut(MemoryKey) -> Result<Option<Vec<u64>>>,
) -> Result<HashFragment> {
    require(
        request.len() == 8
            && request[0] == 32
            && request[4] == 0
            && pending.len() == 12
            && pending[0] == 35
            && pending[1..3] == request[1..3]
            && pending[3] == request[5]
            && pending[11] <= 1
            && pending[6] <= u64::from(u32::MAX)
            && pending[7] < 1 << HEIGHT_BITS
            && pending[9] < 1 << MEMORY_BITS
            && pending[2].checked_add(1) == Some(request[3]),
        "hash request and saved control disagree",
    )?;
    let performed = pending[11] == 1;
    require(
        if performed {
            (1..1024).contains(&pending[7])
        } else {
            // A failed source entry launches the canonical empty service and
            // resumes shared fault. Its stack pair cancels inside resume, even
            // at height zero; it must not request a fabricated RAM provider.
            request[6..8] == [0, 0] && pending[6] == 0 && pending[10] == 65536
        },
        "hash performed flag disagrees with its successful/fault continuation",
    )?;
    let keys = required_hash_words(request)?;
    let mut memory = vec![];
    let mut initial = BTreeMap::new();
    for (namespace, owner, index) in keys {
        let row = lookup((namespace, owner, index))?;
        require(
            row.is_some(),
            "hash source lacks an actual generated RAM provider",
        )?;
        let row = row.unwrap();
        require(
            row.len() == 9 && row[..4] == [1, namespace, owner, index],
            "hash provider row has a different RAM key",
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
    let job = json!({"run":request[1],"ticket":request[2],"clock":request[3],
        "source_namespace":request[4],"source_owner":request[5],
        "source_address":request[6],"byte_count":request[7],"memory":memory});
    let hash = hash_slices::execute(program, names, serde_json::from_value(job.clone())?)?;
    require(
        hash.report.request == request,
        "hash service consumed a different request",
    )?;
    for word in &hash.report.initial_memory {
        let mut row = vec![1, word.namespace, word.owner, word.index, word.timestamp];
        row.extend(word.value);
        require(
            initial.get(&(word.namespace, word.owner, word.index)) == Some(&row),
            "hash service initial history was not preflighted from the ledger",
        )?;
    }
    let completion = &hash.report.completion;
    require(
        completion.len() == 10
            && completion[0] == 34
            && completion[1..3] == request[1..3]
            && completion[8..10] == request[4..6],
        "hash service returned a different ticket or source",
    )?;
    let component = "helper_KECCAK256_0x20_resume";
    let id = names.iter().position(|name| name == component);
    require(id.is_some(), "missing original hash resume component")?;
    let mut inputs = pending[1..].to_vec();
    inputs.extend(&completion[3..8]);
    require(inputs.len() == 16, "hash resume raw ABI")?;
    let resume = program.run(id.unwrap() as u32, &inputs, |_, _, _, _| {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "unexpected hash resume advice",
        ))
    })?;
    validate::local_frames(&program.source, &resume.frames)?;
    let messages = validate::word_messages(&program.source, &resume.frames)?;
    for packet in [pending, completion.as_slice()] {
        require(
            messages
                .receives
                .iter()
                .filter(|row| row.as_slice() == packet)
                .count()
                == 1,
            "hash resume did not consume its exact owned packets",
        )?;
    }
    let clock = completion[3].checked_add(1).ok_or_else(|| {
        Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "hash resume clock overflow",
        )
    })?;
    let hot = ExecutionControl {
        dispatch: pending[10],
        run: pending[1],
        clock,
        frame: pending[3],
        code: pending[4],
        pc: pending[5],
        gas: pending[6] as u32,
        height: pending[7] as u16,
        code_size: pending[8],
        memory_words: pending[9] as u32,
    }
    .to_tuple()?;
    // The source uses scalar64 subtraction here. At failed height zero this
    // wraps to u64::MAX, but the identical receive/send cancel without a read.
    let mut before = vec![1, 3, pending[3], pending[7].wrapping_sub(1), pending[2]];
    before.extend([0; 4]);
    let mut after = before.clone();
    if performed {
        after[4] = completion[3];
        after[5..9].copy_from_slice(&completion[4..8]);
    }
    require(
        messages.receives.len() == 3
            && messages
                .receives
                .iter()
                .filter(|row| **row == before)
                .count()
                == 1
            && messages.sends.len() == 2
            && messages.sends.contains(&hot)
            && messages.sends.contains(&after),
        "hash resume changed its exact hot/reserved-stack or cancelling fault cut",
    )?;
    let report = json!({"request":request,"pending":pending,"hash":hash.report,
        "resume_component":component,"resume_inputs":inputs,"performed":performed,
        "resume_control":hot,
        "scope":"actual hash and resume frames; caller must verify current resource histories and hot successor"});
    let mut frames = hash.frames;
    require(
        frames.len() == resume.frames.len(),
        "hash fragment component directory",
    )?;
    for (saved, produced) in frames.iter_mut().zip(resume.frames) {
        saved.extend(produced);
    }
    Ok(HashFragment {
        steps: vec![
            json!({"replacement_key":null,"operation":{"kind":"hash","job":job}}),
            json!({"replacement_key":null,"operation":{"kind":"kernel","component":component,"inputs":inputs}}),
        ],
        frames,
        report,
    })
}
