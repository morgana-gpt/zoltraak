//! Witness coordination for big-endian byte slices and distinguished Keccak-f.
//! The worker matrices authenticate the loaded words and every native receipt.
use super::copy::MemoryWord;
use crate::dsl::Program;
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type MemoryKey = (u64, u64, u64);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HashJob {
    pub run: u64,
    pub ticket: u64,
    pub clock: u64,
    pub source_namespace: u64,
    pub source_owner: u64,
    pub source_address: u64,
    pub byte_count: u64,
    pub memory: Vec<MemoryWord>,
}

#[derive(Serialize)]
/// Completion34 appends source namespace/owner after its four EVM digest limbs.
/// Composition requires unique(run,ticket,source_namespace,source_owner).
/// The source identity does not make repeated jobs for the same owner unique.
pub struct HashReport {
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub component_visits: BTreeMap<String, usize>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
}

pub struct HashExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: HashReport,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

fn key(word: &MemoryWord) -> MemoryKey {
    (word.namespace, word.owner, word.index)
}

fn record(word: &MemoryWord) -> Vec<u64> {
    let mut result = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    result.extend(word.value);
    result
}

fn from_record(tuple: &[u64]) -> MemoryWord {
    MemoryWord {
        namespace: tuple[1],
        owner: tuple[2],
        index: tuple[3],
        timestamp: tuple[4],
        value: tuple[5..9].try_into().unwrap(),
    }
}

fn single_hash_continuation(mut messages: Vec<Vec<u64>>) -> Result<Vec<u64>> {
    if messages.len() != 1 {
        return Err(invalid("hash worker must emit one continuation"));
    }
    Ok(messages.remove(0))
}

struct Coordinator<'a> {
    program: &'a Program,
    ids: BTreeMap<&'a str, u32>,
    memory: BTreeMap<MemoryKey, MemoryWord>,
    before: BTreeMap<MemoryKey, MemoryWord>,
    frames: Vec<Vec<Vec<u64>>>,
}

impl Coordinator<'_> {
    fn word(&self, namespace: u64, owner: u64, index: u64) -> Result<MemoryWord> {
        if let Some(word) = self.memory.get(&(namespace, owner, index)) {
            return Ok(word.clone());
        }
        if namespace == 0 {
            return Ok(MemoryWord {
                namespace,
                owner,
                index,
                timestamp: 0,
                value: [0; 4],
            });
        }
        Err(invalid("hash source has no immutable word declaration"))
    }

    fn invoke(&mut self, name: &str, inputs: &[u64]) -> Result<Vec<u64>> {
        let &id = self
            .ids
            .get(name)
            .ok_or_else(|| invalid("missing hash worker"))?;
        let execution = self.program.run(id, inputs, |_, _, _, _| {
            Err(invalid("unexpected hash witness advice"))
        })?;
        super::validate::local_frames(&self.program.source, &execution.frames)?;
        let messages = super::validate::word_messages(&self.program.source, &execution.frames)?;
        let mut incoming: Vec<_> = messages
            .receives
            .iter()
            .filter(|tuple| tuple.len() == 9 && tuple[0] == 1)
            .cloned()
            .collect();
        let mut outgoing: Vec<_> = messages
            .sends
            .iter()
            .filter(|tuple| tuple.len() == 9 && tuple[0] == 1)
            .cloned()
            .collect();
        incoming.retain(|tuple| {
            if let Some(index) = outgoing.iter().position(|sent| sent == tuple) {
                outgoing.remove(index);
                false
            } else {
                true
            }
        });
        let mut updates = BTreeMap::new();
        for tuple in incoming {
            let previous = from_record(&tuple);
            let current = self.word(previous.namespace, previous.owner, previous.index)?;
            if record(&current) != tuple {
                return Err(invalid("hash read does not match current memory history"));
            }
            let index = outgoing
                .iter()
                .position(|sent| sent[1..4] == tuple[1..4])
                .ok_or_else(|| invalid("hash read has no matching timestamp update"))?;
            let next = from_record(&outgoing.remove(index));
            if next.value != current.value
                || next.timestamp <= current.timestamp
                || updates.insert(key(&next), next).is_some()
            {
                return Err(invalid(
                    "hash changes its source or repeats a timestamp/key",
                ));
            }
            self.before.entry(key(&previous)).or_insert(previous);
        }
        if !outgoing.is_empty() {
            return Err(invalid("hash emits an unpaired memory update"));
        }
        self.memory.extend(updates);
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        single_hash_continuation(
            messages
                .sends
                .into_iter()
                .filter(|tuple| {
                    (tuple.len() == 33 && tuple[0] == 33) || (tuple.len() == 10 && tuple[0] == 34)
                })
                .collect(),
        )
    }

    fn block(&mut self, cursor: &[u64]) -> Result<Vec<u64>> {
        let remaining = cursor[7];
        let full = remaining >= 136;
        let block_bytes = remaining.min(136);
        let offset = cursor[6] % 32;
        let source_word_count = if block_bytes == 0 {
            0
        } else {
            (offset + block_bytes).div_ceil(32)
        };
        let source_base_index = cursor[6] / 32;
        let mut source_words = Vec::new();
        for index in 0..source_word_count {
            source_words.push(self.word(cursor[4], cursor[5], source_base_index + index)?);
        }
        // Advice computes the actual native permutation on the selected bytes.
        // The worker's independent receipt fixes those bytes from memory ports.
        let mut sponge_lanes: [u64; 25] = cursor[8..33].try_into().unwrap();
        for byte in 0..block_bytes {
            let source_byte_position = offset + byte;
            let source_limbs = source_words[(source_byte_position / 32) as usize].value;
            let word_byte_offset = source_byte_position % 32;
            let source_byte = (source_limbs[(3 - word_byte_offset / 8) as usize]
                >> (8 * (7 - word_byte_offset % 8)))
                & 255;
            sponge_lanes[(byte / 8) as usize] ^= source_byte << (8 * (byte % 8));
        }
        if !full {
            sponge_lanes[(block_bytes / 8) as usize] ^= 1 << (8 * (block_bytes % 8));
            sponge_lanes[16] ^= 1 << 63;
        }
        let permutation_frame = zoltraak_witness_runtime::keccak_f_frame(sponge_lanes);
        let mut inputs = cursor[1..].to_vec();
        for index in 0..6 {
            inputs.extend(source_words.get(index).map_or([0; 4], |word| word.value));
        }
        for index in 0..6 {
            inputs.push(source_words.get(index).map_or(0, |word| word.timestamp));
        }
        inputs.extend_from_slice(&permutation_frame[..if full { 25 } else { 4 }]);
        let name = if full {
            format!("keccak_slice_full_{offset}")
        } else if remaining == 0 {
            "keccak_slice_final_empty".to_owned()
        } else if offset == 0 {
            "keccak_slice_final_aligned".to_owned()
        } else if offset % 8 == 0 {
            format!("keccak_slice_final_aligned_{offset}")
        } else {
            "keccak_slice_final_unaligned".to_owned()
        };
        self.invoke(&name, &inputs)
    }
}

pub fn execute(program: &Program, names: &[String], job: HashJob) -> Result<HashExecution> {
    if job.byte_count != 0
        && (job.clock == 0
            || !matches!(job.source_namespace, 0 | 2 | 5)
            || job.source_address.checked_add(job.byte_count).is_none())
    {
        return Err(invalid("invalid hash source range or namespace"));
    }
    let request = vec![
        32,
        job.run,
        job.ticket,
        job.clock,
        job.source_namespace,
        job.source_owner,
        job.source_address,
        job.byte_count,
    ];
    let mut driver = Coordinator {
        program,
        ids: names
            .iter()
            .enumerate()
            .map(|(id, name)| (name.as_str(), id as u32))
            .collect(),
        memory: BTreeMap::new(),
        before: BTreeMap::new(),
        frames: vec![vec![]; names.len()],
    };
    for word in job.memory {
        if driver.memory.insert(key(&word), word).is_some() {
            return Err(invalid("duplicate initial hash memory key"));
        }
    }
    let mut cursor = driver.invoke(
        if job.byte_count == 0 {
            "keccak_slice_begin_empty"
        } else {
            "keccak_slice_begin"
        },
        &request[1..],
    )?;
    while cursor.first() == Some(&33) {
        if cursor.len() != 33 {
            return Err(invalid("hash cursor width"));
        }
        cursor = driver.block(&cursor)?;
    }
    if cursor.len() != 10
        || cursor[0] != 34
        || cursor[1..3] != request[1..3]
        || cursor[8..10] != request[4..6]
    {
        return Err(invalid("hash completion width, ticket or source mismatch"));
    }
    let initial_memory: Vec<_> = driver.before.values().cloned().collect();
    let final_memory: Vec<_> = driver
        .before
        .keys()
        .map(|key| driver.memory[key].clone())
        .collect();
    let messages = super::validate::word_messages(&program.source, &driver.frames)?;
    let width = program
        .source
        .components
        .iter()
        .flat_map(|component| component.left.iter().chain(&component.right))
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    for (tuples, sign) in [
        (messages.sends, 1),
        (messages.receives, -1),
        (
            std::iter::once(request.clone())
                .chain(initial_memory.iter().map(record))
                .collect(),
            1,
        ),
        (
            std::iter::once(cursor.clone())
                .chain(final_memory.iter().map(record))
                .collect(),
            -1,
        ),
    ] {
        for mut tuple in tuples {
            tuple.resize(width, 0);
            *balance.entry(tuple).or_default() += sign;
        }
    }
    if balance.values().any(|&count| count != 0) {
        return Err(invalid("hash permutation boundary does not close"));
    }
    let component_visits = names
        .iter()
        .zip(&driver.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    Ok(HashExecution {
        frames: driver.frames,
        report: HashReport {
            request,
            completion: cursor,
            component_visits,
            initial_memory,
            final_memory,
        },
    })
}

pub fn execute_json(program: &Program, names: &[String], json: &str) -> Result<HashExecution> {
    execute(program, names, serde_json::from_str(json)?)
}

impl HashExecution {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}
