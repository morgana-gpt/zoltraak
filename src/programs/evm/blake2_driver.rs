//! Execute the EIP-152 workers against an explicit native input boundary.
//! The coordinator selects loop phases; the matrices constrain every round,
//! loaded byte, gas result, memory transition and final output.
use super::copy::MemoryWord;
use crate::dsl::Program;
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type MemoryKey = (u64, u64, u64);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blake2Job {
    pub run: u64,
    pub frame: u64,
    pub clock: u64,
    pub gas: u64,
    pub source_namespace: u64,
    pub source_owner: u64,
    pub source_address: u64,
    pub byte_count: u64,
    pub descriptor_timestamp: u64,
    pub memory: Vec<MemoryWord>,
}

#[derive(Serialize)]
pub struct Blake2Report {
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub output: Vec<u8>,
    pub component_visits: BTreeMap<String, usize>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
}

pub struct Blake2Execution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: Blake2Report,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

fn key(word: &MemoryWord) -> MemoryKey {
    (word.namespace, word.owner, word.index)
}

fn record(word: &MemoryWord) -> Vec<u64> {
    let mut tuple = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    tuple.extend(word.value);
    tuple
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

struct Coordinator<'a> {
    program: &'a Program,
    ids: BTreeMap<&'a str, u32>,
    memory: BTreeMap<MemoryKey, MemoryWord>,
    before: BTreeMap<MemoryKey, MemoryWord>,
    frames: Vec<Vec<Vec<u64>>>,
    frame: u64,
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
        Err(invalid("BLAKE2 source has no immutable word declaration"))
    }

    fn byte(&self, namespace: u64, owner: u64, address: u64) -> Result<u8> {
        let word = self.word(namespace, owner, address / 32)?;
        let position = address % 32;
        Ok((word.value[(3 - position / 8) as usize] >> (8 * (7 - position % 8))) as u8)
    }

    fn invoke(&mut self, name: &str, inputs: &[u64]) -> Result<Vec<u64>> {
        let &id = self
            .ids
            .get(name)
            .ok_or_else(|| invalid("missing BLAKE2 worker"))?;
        let execution = self.program.run(id, inputs, |_, _, _, _| {
            Err(invalid("unexpected BLAKE2 witness advice"))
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
                return Err(invalid("BLAKE2 memory history mismatch"));
            }
            let index = outgoing
                .iter()
                .position(|sent| sent[1..4] == tuple[1..4])
                .ok_or_else(|| invalid("unpaired BLAKE2 memory visit"))?;
            let next = from_record(&outgoing.remove(index));
            let output_write = next.namespace == 0 && next.owner == self.frame && next.index < 2;
            if (!output_write && next.value != current.value)
                || next.timestamp <= current.timestamp
                || updates.insert(key(&next), next).is_some()
            {
                return Err(invalid(
                    "BLAKE2 changes a source or repeats a timestamp/key",
                ));
            }
            self.before.entry(key(&previous)).or_insert(previous);
        }
        if !outgoing.is_empty() {
            return Err(invalid("unpaired BLAKE2 memory update"));
        }
        self.memory.extend(updates);
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        let mut continuations: Vec<_> = messages
            .sends
            .into_iter()
            .filter(|tuple| matches!(tuple.first(), Some(16 | 70)))
            .collect();
        if continuations.len() != 1 {
            return Err(invalid("BLAKE2 worker must emit one continuation"));
        }
        Ok(continuations.remove(0))
    }
}

pub fn execute(program: &Program, names: &[String], job: Blake2Job) -> Result<Blake2Execution> {
    if job.clock == 0
        || job.gas >= (1u64 << 32)
        || !matches!(job.source_namespace, 0 | 2)
        || (job.source_namespace == 0 && job.source_owner == job.frame)
        || job.source_address.checked_add(job.byte_count).is_none()
    {
        return Err(invalid("invalid BLAKE2 input boundary"));
    }
    let request = vec![30, job.run, job.frame, job.clock, 9, 0, 0, job.gas, 0, 0, 0];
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
        frame: job.frame,
    };
    for word in job.memory {
        if driver.memory.insert(key(&word), word).is_some() {
            return Err(invalid("duplicate BLAKE2 initial memory key"));
        }
    }
    let descriptor = MemoryWord {
        namespace: 4,
        owner: job.frame,
        index: 0x100,
        timestamp: job.descriptor_timestamp,
        value: [
            job.source_owner,
            job.source_address,
            job.byte_count,
            job.source_namespace,
        ],
    };
    if driver.memory.insert(key(&descriptor), descriptor).is_some() {
        return Err(invalid("BLAKE2 descriptor supplied twice"));
    }
    let mut inputs = vec![
        job.run,
        job.frame,
        job.clock,
        job.gas,
        job.source_owner,
        job.source_address,
        job.byte_count,
        job.descriptor_timestamp,
    ];
    let mut cursor;
    if job.byte_count != 213 {
        inputs.push(job.source_namespace);
        cursor = driver.invoke("native_blake2f_bad_length", &inputs)?;
    } else {
        let mut rounds = 0u32;
        for index in 0..4 {
            rounds = (rounds << 8)
                | u32::from(driver.byte(
                    job.source_namespace,
                    job.source_owner,
                    job.source_address + index,
                )?);
        }
        let final_flag = driver.byte(
            job.source_namespace,
            job.source_owner,
            job.source_address + 212,
        )?;
        let base = job.source_address / 32;
        let alignment = job.source_address % 32;
        if final_flag > 1 || u64::from(rounds) > job.gas {
            let first = driver.word(job.source_namespace, job.source_owner, base)?;
            let second = if alignment > 28 {
                driver.word(job.source_namespace, job.source_owner, base + 1)?
            } else {
                MemoryWord {
                    namespace: job.source_namespace,
                    owner: job.source_owner,
                    index: base + 1,
                    timestamp: 0,
                    value: [0; 4],
                }
            };
            let last = driver.word(
                job.source_namespace,
                job.source_owner,
                (job.source_address + 212) / 32,
            )?;
            for word in [&first, &second, &last] {
                inputs.extend(word.value);
            }
            for word in [&first, &second, &last] {
                inputs.push(word.timestamp);
            }
            inputs.push(job.source_namespace);
            cursor = driver.invoke("native_blake2f_pessimistic", &inputs)?;
        } else {
            let count = (alignment + 213).div_ceil(32);
            let mut source = Vec::new();
            for index in 0..count {
                source.push(driver.word(job.source_namespace, job.source_owner, base + index)?);
            }
            for index in 0..8 {
                inputs.extend(source.get(index).map_or([0; 4], |word| word.value));
            }
            for index in 0..8 {
                inputs.push(source.get(index).map_or(0, |word| word.timestamp));
            }
            inputs.push(job.source_namespace);
            cursor = driver.invoke(&format!("native_blake2f_enter_{alignment}"), &inputs)?;
        }
    }
    while cursor.first() == Some(&70) {
        if cursor.len() != 47 {
            return Err(invalid("BLAKE2 cursor width"));
        }
        let mut inputs = cursor[1..].to_vec();
        if cursor[5] == 0 {
            inputs.push(driver.word(0, job.frame, 0)?.timestamp);
            inputs.push(driver.word(0, job.frame, 1)?.timestamp);
            cursor = driver.invoke("native_blake2f_finish", &inputs)?;
        } else {
            let phase = cursor[6];
            if phase >= 10 {
                return Err(invalid("BLAKE2 round phase"));
            }
            inputs.push(cursor[5] - 1);
            cursor = driver.invoke(&format!("native_blake2f_round_{phase}"), &inputs)?;
        }
    }
    if cursor.len() != 9 || cursor[0] != 16 || cursor[1..3] != request[1..3] {
        return Err(invalid("BLAKE2 completion identity or width"));
    }
    let mut output = Vec::new();
    if cursor[4] == 0 {
        for index in 0..2 {
            let word = driver.word(0, job.frame, index)?;
            for limb in word.value.iter().rev() {
                output.extend(limb.to_be_bytes());
            }
        }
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
        return Err(invalid("BLAKE2 permutation boundary does not close"));
    }
    let component_visits = names
        .iter()
        .zip(&driver.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    Ok(Blake2Execution {
        frames: driver.frames,
        report: Blake2Report {
            request,
            completion: cursor,
            output,
            component_visits,
            initial_memory,
            final_memory,
        },
    })
}

pub fn execute_json(program: &Program, names: &[String], json: &str) -> Result<Blake2Execution> {
    execute(program, names, serde_json::from_str(json)?)
}

impl Blake2Execution {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}
