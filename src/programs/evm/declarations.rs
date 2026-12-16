//! Witness production for the shared scratch declaration protocol.
//! Final histories are caller-supplied endpoints. The returned frames must be
//! composed with their actual memory accesses and the allocation-demand owner.
use crate::dsl::Program;
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Owned by zero-initialized scratch declarations, distinct from immutable
/// node cursors on channel 4. Namespace checks belong to the scratch anchor.
pub const SCRATCH_CURSOR_FLAG: u64 = 107;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchWord {
    pub index: u64,
    pub timestamp: u64,
    pub value: [u64; 4],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchDeclarationJob {
    pub run: u64,
    pub namespace: u64,
    pub owner: u64,
    pub limit: u64,
    pub final_clock: u64,
    pub words: Vec<ScratchWord>,
}

#[derive(Serialize)]
pub struct ScratchDeclarationReport {
    pub demand: Vec<u64>,
    pub initial_memory: Vec<Vec<u64>>,
    pub final_memory: Vec<Vec<u64>>,
    pub visits: BTreeMap<String, usize>,
}

pub struct ScratchDeclarationExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: ScratchDeclarationReport,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

fn memory_record(job: &ScratchDeclarationJob, word: &ScratchWord, initial: bool) -> Vec<u64> {
    let mut record = vec![
        1,
        job.namespace,
        job.owner,
        word.index,
        if initial { 0 } else { word.timestamp },
    ];
    record.extend(if initial { [0; 4] } else { word.value });
    record
}

struct Coordinator<'a> {
    program: &'a Program,
    names: BTreeMap<&'a str, u32>,
    frames: Vec<Vec<Vec<u64>>>,
    visits: BTreeMap<String, usize>,
}

impl Coordinator<'_> {
    fn invoke(&mut self, name: &str, inputs: &[u64]) -> Result<Vec<Vec<u64>>> {
        let id = *self
            .names
            .get(name)
            .ok_or_else(|| invalid("missing scratch declaration component"))?;
        let execution = self.program.run(id, inputs, |_, _, _, _| {
            Err(invalid("unexpected scratch declaration advice"))
        })?;
        super::validate::local_frames(&self.program.source, &execution.frames)?;
        let messages = super::validate::word_messages(&self.program.source, &execution.frames)?;
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        *self.visits.entry(name.to_owned()).or_default() += 1;
        Ok(messages.sends)
    }
}

pub fn execute(
    program: &Program,
    names: &[String],
    job: &ScratchDeclarationJob,
) -> Result<ScratchDeclarationExecution> {
    let mut words = job.words.clone();
    words.sort_by_key(|word| word.index);
    let mut coordinator = Coordinator {
        program,
        names: names
            .iter()
            .enumerate()
            .map(|(id, name)| (name.as_str(), id as u32))
            .collect(),
        frames: (0..program.source.components.len())
            .map(|_| vec![])
            .collect(),
        visits: BTreeMap::new(),
    };
    let mut cursor = 0;
    let mut first = 0;
    while first < words.len() {
        let remaining = words.len() - first;
        let count = if remaining >= 16 {
            16
        } else if remaining >= 8 {
            8
        } else {
            1
        };
        let mut inputs = vec![
            job.run,
            job.owner,
            cursor,
            job.limit,
            job.final_clock,
            job.namespace,
        ];
        for word in &words[first..first + count] {
            inputs.extend([word.index, word.timestamp]);
            inputs.extend(word.value);
        }
        let sends = coordinator.invoke(&format!("declare_scratch_{count}"), &inputs)?;
        let cursors: Vec<_> = sends
            .iter()
            .filter(|message| message.len() == 7 && message[0] == SCRATCH_CURSOR_FLAG)
            .collect();
        let [next] = cursors.as_slice() else {
            return Err(invalid("scratch declaration cursor shape"));
        };
        cursor = next[4];
        first += count;
    }
    coordinator.invoke(
        "declare_scratch_anchor",
        &[
            job.run,
            job.owner,
            cursor,
            job.limit,
            job.final_clock,
            job.namespace,
        ],
    )?;

    let demand = vec![
        5,
        job.namespace,
        job.run,
        job.owner,
        job.limit,
        job.final_clock,
    ];
    let initial_memory: Vec<_> = words
        .iter()
        .map(|word| memory_record(job, word, true))
        .collect();
    let final_memory: Vec<_> = words
        .iter()
        .map(|word| memory_record(job, word, false))
        .collect();
    let messages = super::validate::word_messages(&program.source, &coordinator.frames)?;
    let mut balance: BTreeMap<Vec<u64>, i64> = BTreeMap::new();
    for record in messages
        .sends
        .into_iter()
        .chain(std::iter::once(demand.clone()))
        .chain(final_memory.iter().cloned())
    {
        *balance.entry(record).or_default() += 1;
    }
    for record in messages
        .receives
        .into_iter()
        .chain(initial_memory.iter().cloned())
    {
        *balance.entry(record).or_default() -= 1;
    }
    if balance.values().any(|&count| count != 0) {
        return Err(invalid(
            "scratch declarations do not close their resource boundary",
        ));
    }
    Ok(ScratchDeclarationExecution {
        frames: coordinator.frames,
        report: ScratchDeclarationReport {
            demand,
            initial_memory,
            final_memory,
            visits: coordinator.visits,
        },
    })
}

pub fn execute_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<ScratchDeclarationExecution> {
    execute(program, names, &serde_json::from_str(json)?)
}

impl ScratchDeclarationExecution {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}
