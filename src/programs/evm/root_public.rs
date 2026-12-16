//! Witnesses for semantic public output/log claims. Expected public values
//! are supplied independently; readonly histories stay open to real producers.
use super::{copy::MemoryWord, hash_slices, trie_shared::message, validate};
use crate::dsl::Program;
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type MemoryKey = (u64, u64, u64);
fn invalid(text: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, text)
}
fn key(word: &MemoryWord) -> MemoryKey {
    (word.namespace, word.owner, word.index)
}
fn record(word: &MemoryWord) -> Vec<u64> {
    let mut tuple = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    tuple.extend(word.value);
    tuple
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SettledResult {
    pub run: u64,
    pub frame: u64,
    pub clock: u64,
    pub status: u64,
    pub unused_gas: u64,
    pub output_namespace: u64,
    pub output_owner: u64,
    pub output_offset: u64,
    pub output_size: u64,
    pub refund_bits: u64,
}
impl SettledResult {
    pub fn to_tuple(&self) -> Vec<u64> {
        vec![
            88,
            self.run,
            self.frame,
            self.clock,
            self.status,
            self.unused_gas,
            self.output_namespace,
            self.output_owner,
            self.output_offset,
            self.output_size,
            self.refund_bits,
        ]
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LogCountEndpoint {
    pub timestamp: u64,
    pub count: u32,
}
impl LogCountEndpoint {
    pub fn to_tuple(&self, run: u64) -> Vec<u64> {
        vec![
            1,
            17,
            run,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            self.timestamp,
            u64::from(self.count),
            0,
            0,
            0,
        ]
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LogMetadataEndpoint {
    pub index: u32,
    pub timestamp: u64,
    pub address: [u64; 3],
    pub snapshot_owner: u64,
    pub data_length: u64,
    pub topic_count: u64,
    pub topics: [[u64; 4]; 4],
}
impl LogMetadataEndpoint {
    fn words(&self, run: u64, timestamp: u64) -> Vec<MemoryWord> {
        let values = std::iter::once([self.address[0], self.address[1], self.address[2], 0])
            .chain(std::iter::once([
                self.snapshot_owner,
                self.data_length,
                self.topic_count,
                0,
            ]))
            .chain(self.topics);
        values
            .enumerate()
            .map(|(cell, value)| MemoryWord {
                namespace: 21,
                owner: run,
                index: 6 * u64::from(self.index) + cell as u64,
                timestamp,
                value,
            })
            .collect()
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PublicSummary {
    pub status: u64,
    pub unused_gas: u64,
    pub refund_bits: u64,
    pub output_size: u64,
    pub output_hash: [u64; 4],
    pub log_count: u32,
}
impl PublicSummary {
    pub fn to_tuple(&self, run: u64) -> Vec<u64> {
        let mut tuple = vec![
            95,
            run,
            self.status,
            self.unused_gas,
            self.refund_bits,
            self.output_size,
        ];
        tuple.extend(self.output_hash);
        tuple.push(u64::from(self.log_count));
        tuple
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PublicEvent {
    pub index: u32,
    pub address: [u64; 3],
    pub topic_count: u64,
    pub topics: [[u64; 4]; 4],
    pub data_length: u64,
    pub data_hash: [u64; 4],
}
impl PublicEvent {
    pub fn to_tuple(&self, run: u64) -> Vec<u64> {
        let mut tuple = vec![96, run, u64::from(self.index)];
        tuple.extend(self.address);
        tuple.push(self.topic_count);
        tuple.extend(self.topics.into_iter().flatten());
        tuple.push(self.data_length);
        tuple.extend(self.data_hash);
        tuple
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PublicClaims {
    pub summary: PublicSummary,
    pub events: Vec<PublicEvent>,
}
impl PublicClaims {
    pub(crate) fn check(&self) -> Result<()> {
        if self.summary.status > 2
            || self.summary.unused_gas > u64::from(u32::MAX)
            || self.events.len() != self.summary.log_count as usize
        {
            return Err(invalid("public summary status/gas/event count"));
        }
        for (index, event) in self.events.iter().enumerate() {
            if event.index as usize != index
                || event.address[2] > u64::from(u32::MAX)
                || event.topic_count > 4
                || event.topics[event.topic_count.min(4) as usize..]
                    .iter()
                    .any(|topic| *topic != [0; 4])
            {
                return Err(invalid("public event index/address/padded topics"));
            }
        }
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RootPublicJob {
    pub settled: SettledResult,
    pub log_count: LogCountEndpoint,
    pub metadata: Vec<LogMetadataEndpoint>,
    pub memory: Vec<MemoryWord>,
    /// Caller/verifier values, not reconstructed from the witness report.
    pub expected: PublicClaims,
}
#[derive(Serialize)]
pub struct RootPublicReport {
    pub settled: SettledResult,
    pub log_count: LogCountEndpoint,
    pub expected: PublicClaims,
    pub initial_metadata: Vec<MemoryWord>,
    pub final_metadata: Vec<MemoryWord>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
    pub component_visits: BTreeMap<String, usize>,
}
impl RootPublicReport {
    pub fn initial_boundary(&self) -> Vec<Vec<u64>> {
        let mut tuples = vec![
            self.settled.to_tuple(),
            self.log_count.to_tuple(self.settled.run),
        ];
        tuples.extend(self.initial_metadata.iter().map(record));
        tuples.extend(self.initial_memory.iter().map(record));
        tuples
    }
    pub fn final_boundary(&self) -> Vec<Vec<u64>> {
        let mut tuples = vec![self.expected.summary.to_tuple(self.settled.run)];
        tuples.extend(
            self.expected
                .events
                .iter()
                .map(|event| event.to_tuple(self.settled.run)),
        );
        tuples.extend(self.final_metadata.iter().map(record));
        tuples.extend(self.final_memory.iter().map(record));
        tuples
    }
}
pub struct RootPublicExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: RootPublicReport,
}

impl RootPublicExecution {
    pub fn validate(&self, program: &Program) -> Result<()> {
        let report = &self.report;
        report.expected.check()?;
        if report.settled.status > 2
            || report.settled.unused_gas > u64::from(u32::MAX)
            || report.expected.summary.log_count != report.log_count.count
        {
            return Err(invalid("settled result/public log count"));
        }
        let count = report.log_count.count as usize;
        if report.initial_metadata.len() != 6 * count || report.final_metadata.len() != 6 * count {
            return Err(invalid("public log metadata prefix extent"));
        }
        for index in 0..count {
            let old = &report.initial_metadata[6 * index..6 * index + 6];
            let new = &report.final_metadata[6 * index..6 * index + 6];
            for cell in 0..6 {
                if old[cell].namespace != 21
                    || old[cell].owner != report.settled.run
                    || old[cell].index != (6 * index + cell) as u64
                    || key(&old[cell]) != key(&new[cell])
                    || old[cell].value != new[cell].value
                    || new[cell].timestamp <= old[cell].timestamp
                    || old[cell].timestamp != old[0].timestamp
                    || new[cell].timestamp != new[0].timestamp
                {
                    return Err(invalid("coupled readonly log metadata history"));
                }
            }
        }
        let mut before = BTreeMap::new();
        for word in &report.initial_memory {
            if !matches!(word.namespace, 0 | 2) || before.insert(key(word), word).is_some() {
                return Err(invalid("public source initial history identity"));
            }
        }
        if before.len() != report.final_memory.len() {
            return Err(invalid("public source history coverage"));
        }
        let mut seen = BTreeSet::new();
        for word in &report.final_memory {
            let old = before
                .get(&key(word))
                .ok_or_else(|| invalid("public source final history identity"))?;
            if !seen.insert(key(word)) || word.value != old.value || word.timestamp <= old.timestamp
            {
                return Err(invalid("public source readonly history"));
            }
        }
        validate::local_frames(&program.source, &self.frames)?;
        let messages = validate::word_messages(&program.source, &self.frames)?;
        let width = program
            .source
            .components
            .iter()
            .flat_map(|c| c.left.iter().chain(&c.right))
            .map(Vec::len)
            .max()
            .unwrap_or(0);
        let mut balance = BTreeMap::<Vec<u64>, i64>::new();
        for (tuples, sign) in [
            (messages.sends, 1),
            (messages.receives, -1),
            (report.initial_boundary(), 1),
            (report.final_boundary(), -1),
        ] {
            for mut tuple in tuples {
                tuple.resize(width, 0);
                *balance.entry(tuple).or_default() += sign;
            }
        }
        if balance.values().any(|&value| value != 0) {
            return Err(invalid(
                "public claims/resource permutation boundary does not close",
            ));
        }
        Ok(())
    }
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}

struct Coordinator<'a> {
    program: &'a Program,
    names: &'a [String],
    frames: Vec<Vec<Vec<u64>>>,
    memory: BTreeMap<MemoryKey, MemoryWord>,
    before: BTreeMap<MemoryKey, MemoryWord>,
}
impl Coordinator<'_> {
    fn invoke(&mut self, name: &str, args: &[u64]) -> Result<validate::WordMessages> {
        let id = self
            .names
            .iter()
            .position(|entry| entry == name)
            .ok_or_else(|| invalid("missing root-public component"))? as u32;
        let execution = self.program.run(id, args, |_, _, _, _| {
            Err(invalid("unexpected root-public advice"))
        })?;
        validate::local_frames(&self.program.source, &execution.frames)?;
        let messages = validate::word_messages(&self.program.source, &execution.frames)?;
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        Ok(messages)
    }
    fn hash(&mut self, request: &[u64]) -> Result<Vec<u64>> {
        if request.len() != 8
            || request[0] != 32
            || request[2] != request[3]
            || !matches!(request[4], 0 | 2)
            || request[7] == 0
        {
            return Err(invalid("root-public actual hash request profile"));
        }
        let execution = hash_slices::execute(
            self.program,
            self.names,
            hash_slices::HashJob {
                run: request[1],
                ticket: request[2],
                clock: request[3],
                source_namespace: request[4],
                source_owner: request[5],
                source_address: request[6],
                byte_count: request[7],
                memory: self.memory.values().cloned().collect(),
            },
        )?;
        for word in execution.report.initial_memory {
            if self
                .memory
                .get(&key(&word))
                .is_some_and(|current| record(current) != record(&word))
            {
                return Err(invalid(
                    "hash did not continue latest public source history",
                ));
            }
            self.before.entry(key(&word)).or_insert(word);
        }
        for word in execution.report.final_memory {
            self.memory.insert(key(&word), word);
        }
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        Ok(execution.report.completion)
    }
}

/// Expected95/96 are caller inputs. The result keeps only readonly metadata
/// and source endpoints open; final17 and every private continuation close.
pub fn execute(
    program: &Program,
    names: &[String],
    job: RootPublicJob,
) -> Result<RootPublicExecution> {
    job.expected.check()?;
    if job.settled.status > 2
        || job.settled.unused_gas > u64::from(u32::MAX)
        || job.expected.summary.log_count != job.log_count.count
        || job.metadata.len() != job.log_count.count as usize
    {
        return Err(invalid("root-public settled/count/metadata profile"));
    }
    let mut metadata = BTreeMap::new();
    for entry in job.metadata {
        if entry.index >= job.log_count.count
            || entry.address[2] > u64::from(u32::MAX)
            || entry.topic_count > 4
            || entry.data_length >= 1 << 26
            || entry.topics[entry.topic_count.min(4) as usize..]
                .iter()
                .any(|topic| *topic != [0; 4])
            || metadata.insert(entry.index, entry).is_some()
        {
            return Err(invalid("log metadata canonical prefix/fields"));
        }
    }
    let mut driver = Coordinator {
        program,
        names,
        frames: vec![vec![]; names.len()],
        memory: BTreeMap::new(),
        before: BTreeMap::new(),
    };
    for word in job.memory {
        if !matches!(word.namespace, 0 | 2) || driver.memory.insert(key(&word), word).is_some() {
            return Err(invalid("duplicate/unsupported public source word"));
        }
    }
    let mut args = job.settled.to_tuple()[1..].to_vec();
    args.extend([job.log_count.timestamp, u64::from(job.log_count.count)]);
    let empty = job.settled.output_size == 0;
    let sent = driver
        .invoke(
            if empty {
                "root_public_output_empty"
            } else {
                "root_public_output_begin"
            },
            &args,
        )?
        .sends;
    let mut cursor = if empty {
        message(&sent, 98)?
    } else {
        let pending = message(&sent, 97)?;
        let completion = driver.hash(&message(&sent, 32)?)?;
        let mut args = pending[1..].to_vec();
        args.extend(&completion[3..8]);
        message(
            &driver.invoke("root_public_output_complete", &args)?.sends,
            98,
        )?
    };
    let mut initial_metadata = vec![];
    let mut final_metadata = vec![];
    for index in 0..job.log_count.count {
        if cursor.len() != 14 || cursor[13] != u64::from(index) {
            return Err(invalid("root-public log loop index"));
        }
        let entry = metadata
            .get(&index)
            .ok_or_else(|| invalid("missing committed log metadata"))?;
        initial_metadata.extend(entry.words(job.settled.run, entry.timestamp));
        final_metadata.extend(entry.words(job.settled.run, cursor[3]));
        let mut args = cursor[1..].to_vec();
        args.push(entry.timestamp);
        args.extend(entry.address);
        args.extend([entry.snapshot_owner, entry.data_length, entry.topic_count]);
        args.extend(entry.topics.into_iter().flatten());
        let empty = entry.data_length == 0;
        let sent = driver
            .invoke(
                if empty {
                    "root_public_log_empty"
                } else {
                    "root_public_log_begin"
                },
                &args,
            )?
            .sends;
        cursor = if empty {
            message(&sent, 98)?
        } else {
            let pending = message(&sent, 99)?;
            let completion = driver.hash(&message(&sent, 32)?)?;
            let mut args = pending[1..].to_vec();
            args.extend(&completion[3..8]);
            message(&driver.invoke("root_public_log_complete", &args)?.sends, 98)?
        };
    }
    driver.invoke("root_public_finish", &cursor[1..])?;
    let initial_memory: Vec<_> = driver.before.values().cloned().collect();
    let final_memory = driver
        .before
        .keys()
        .map(|key| driver.memory[key].clone())
        .collect();
    let component_visits = names
        .iter()
        .zip(&driver.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    let execution = RootPublicExecution {
        frames: driver.frames,
        report: RootPublicReport {
            settled: job.settled,
            log_count: job.log_count,
            expected: job.expected,
            initial_metadata,
            final_metadata,
            initial_memory,
            final_memory,
            component_visits,
        },
    };
    execution.validate(program)?;
    Ok(execution)
}
pub fn execute_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<RootPublicExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
