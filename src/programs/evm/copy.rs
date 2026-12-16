//! Witness coordination for the shared byte-range copy protocol.
//! Kernels compute copied values. This host code supplies current memory
//! records, selects the bounded worker cases, and follows their emitted ports.
use crate::dsl::Program;
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type MemoryKey = (u64, u64, u64);

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryWord {
    pub namespace: u64,
    pub owner: u64,
    pub index: u64,
    pub timestamp: u64,
    pub value: [u64; 4],
}

impl MemoryWord {
    fn key(&self) -> MemoryKey {
        (self.namespace, self.owner, self.index)
    }
    fn record(&self) -> Vec<u64> {
        let mut record = vec![1, self.namespace, self.owner, self.index, self.timestamp];
        record.extend(self.value);
        record
    }
    fn from_record(record: &[u64]) -> Self {
        Self {
            namespace: record[1],
            owner: record[2],
            index: record[3],
            timestamp: record[4],
            value: record[5..9].try_into().unwrap(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopyJob {
    pub run: u64,
    pub token: u64,
    pub clock: u64,
    pub source_namespace: u64,
    pub source_owner: u64,
    pub source_address: u64,
    pub target_owner: u64,
    pub target_address: u64,
    pub byte_count: u64,
    pub valid_bytes: u64,
    pub memory: Vec<MemoryWord>,
}

#[derive(Serialize)]
pub struct CopyReport {
    pub initial_cursor: Vec<u64>,
    pub completion: Vec<u64>,
    pub backward: bool,
    pub visits: BTreeMap<String, usize>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
}

pub struct CopyExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: CopyReport,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

/// Physical flag-3 cursor. The packed word has only 51 value bits;
/// its high thirteen bits are excluded by the emitting/receiving circuits.
struct FullWordCursor {
    run: u64,
    clock: u64,
    source_namespace: u64,
    source_owner: u64,
    source_index: u64,
    source_offset: u64,
    target_owner: u64,
    target_index: u64,
    remaining: u64,
    backward: u64,
    subjob_ticket: u64,
}

impl FullWordCursor {
    fn decode(record: &[u64]) -> Result<Self> {
        if record.len() != 8 || record[0] != 3 {
            return Err(invalid("full-word copy cursor width or tag"));
        }
        let packed = record[6];
        if packed >> 51 != 0 {
            return Err(invalid("full-word copy cursor has nonzero reserved bits"));
        }
        Ok(Self {
            run: record[1],
            clock: record[2],
            source_namespace: packed & 7,
            source_owner: record[3],
            source_index: record[4],
            source_offset: (packed >> 3) & 31,
            target_owner: record[5],
            target_index: (packed >> 8) & ((1 << 21) - 1),
            remaining: (packed >> 29) & ((1 << 21) - 1),
            backward: (packed >> 50) & 1,
            subjob_ticket: record[7],
        })
    }
}

struct Coordinator<'a> {
    program: &'a Program,
    names: BTreeMap<&'a str, u32>,
    memory: BTreeMap<MemoryKey, MemoryWord>,
    before: BTreeMap<MemoryKey, MemoryWord>,
    frames: Vec<Vec<Vec<u64>>>,
    visits: BTreeMap<String, usize>,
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
        Err(invalid("copy source has no immutable word declaration"))
    }

    fn invoke(&mut self, name: &str, inputs: &[u64]) -> Result<Vec<Vec<u64>>> {
        let &id = self
            .names
            .get(name)
            .ok_or_else(|| invalid("missing copy worker"))?;
        let execution = self.program.run(id, inputs, |_, _, _, _| {
            Err(invalid("unexpected copy witness advice"))
        })?;
        super::validate::local_frames(&self.program.source, &execution.frames)?;
        let messages = super::validate::word_messages(&self.program.source, &execution.frames)?;
        let mut incoming: Vec<_> = messages
            .receives
            .iter()
            .filter(|r| r.len() == 9 && r[0] == 1)
            .cloned()
            .collect();
        let mut outgoing: Vec<_> = messages
            .sends
            .iter()
            .filter(|r| r.len() == 9 && r[0] == 1)
            .cloned()
            .collect();
        // Cancel inactive record pairs before applying any active update.
        incoming.retain(|record| {
            if let Some(position) = outgoing.iter().position(|sent| sent == record) {
                outgoing.remove(position);
                false
            } else {
                true
            }
        });
        let mut updates = BTreeMap::new();
        for record in incoming {
            let previous = MemoryWord::from_record(&record);
            let current = self.word(previous.namespace, previous.owner, previous.index)?;
            if current.record() != record {
                return Err(invalid("copy read does not match current memory history"));
            }
            let position = outgoing
                .iter()
                .position(|sent| sent[1..4] == record[1..4])
                .ok_or_else(|| invalid("copy memory read has no matching update"))?;
            let next = MemoryWord::from_record(&outgoing.remove(position));
            if next.timestamp <= current.timestamp || updates.insert(next.key(), next).is_some() {
                return Err(invalid(
                    "copy repeats a memory key or does not advance its timestamp",
                ));
            }
            self.before.entry(previous.key()).or_insert(previous);
        }
        if !outgoing.is_empty() {
            return Err(invalid("copy emits an unpaired memory update"));
        }
        self.memory.extend(updates);
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        *self.visits.entry(name.to_owned()).or_default() += 1;
        Ok(messages
            .sends
            .into_iter()
            .filter(|r| r.first() != Some(&1))
            .collect())
    }

    fn full_words(&mut self, mut encoded_cursor: Vec<u64>) -> Result<Vec<u64>> {
        loop {
            let cursor = FullWordCursor::decode(&encoded_cursor)?;
            if cursor.remaining == 0 {
                let inputs = [
                    cursor.run,
                    cursor.clock,
                    cursor.source_namespace,
                    cursor.source_owner,
                    cursor.source_index,
                    cursor.target_owner,
                    cursor.target_index,
                    cursor.remaining,
                    cursor.backward,
                    cursor.subjob_ticket,
                    cursor.source_offset,
                ];
                return one(self.invoke("copy_done", &inputs)?, 6);
            }
            let first = self.word(
                cursor.source_namespace,
                cursor.source_owner,
                cursor.source_index,
            )?;
            let second = if cursor.source_offset == 0 {
                None
            } else {
                Some(
                    self.word(
                        cursor.source_namespace,
                        cursor.source_owner,
                        cursor
                            .source_index
                            .checked_add(1)
                            .ok_or_else(|| invalid("copy source index overflow"))?,
                    )?,
                )
            };
            let target = self.word(0, cursor.target_owner, cursor.target_index)?;
            let mut inputs = vec![
                cursor.run,
                cursor.clock,
                cursor.source_namespace,
                cursor.source_owner,
                cursor.source_index,
                cursor.target_owner,
                cursor.target_index,
                cursor.remaining,
                cursor.backward,
            ];
            inputs.extend(first.value);
            inputs.extend(second.as_ref().map_or([0; 4], |word| word.value));
            inputs.extend(target.value);
            inputs.extend([
                first.timestamp,
                second.as_ref().map_or(0, |word| word.timestamp),
                target.timestamp,
                cursor.subjob_ticket,
            ]);
            encoded_cursor = one(
                self.invoke(&format!("copy_full_{}", cursor.source_offset), &inputs)?,
                3,
            )?;
        }
    }

    fn fragment(&mut self, request: &[u64]) -> Result<Vec<u64>> {
        if request.len() != 13 {
            return Err(invalid("copy fragment request width"));
        }
        let valid = request[12];
        let crosses = request[7] + valid > 32;
        let first = if valid == 0 {
            None
        } else {
            Some(self.word(request[4], request[5], request[6])?)
        };
        let second = if !crosses {
            None
        } else {
            Some(
                self.word(
                    request[4],
                    request[5],
                    request[6]
                        .checked_add(1)
                        .ok_or_else(|| invalid("copy source index overflow"))?,
                )?,
            )
        };
        let target = self.word(0, request[8], request[9])?;
        let same_owner = request[4] == 0 && request[5] == request[8];
        let kind = if valid == 0 {
            "zero"
        } else if same_owner && request[6] == request[9] {
            "first"
        } else if same_owner && crosses && request[6] + 1 == request[9] {
            "second"
        } else {
            "separate"
        };
        let mut inputs = request[1..].to_vec();
        inputs.extend(first.as_ref().map_or([0; 4], |word| word.value));
        inputs.extend(second.as_ref().map_or([0; 4], |word| word.value));
        inputs.extend(target.value);
        inputs.extend([
            first.as_ref().map_or(0, |word| word.timestamp),
            second.as_ref().map_or(0, |word| word.timestamp),
            target.timestamp,
        ]);
        one(self.invoke(&format!("copy_fragment_{kind}"), &inputs)?, 6)
    }

    fn zero_words(&mut self, mut cursor: Vec<u64>) -> Result<Vec<u64>> {
        loop {
            if cursor.len() != 7 {
                return Err(invalid("zero-fill cursor width"));
            }
            if cursor[6] == 0 {
                return one(self.invoke("copy_zero_done", &cursor[1..])?, 6);
            }
            let target = self.word(0, cursor[4], cursor[5])?;
            let mut inputs = cursor[1..].to_vec();
            inputs.extend(target.value);
            inputs.push(target.timestamp);
            cursor = one(self.invoke("copy_zero_full", &inputs)?, 20)?;
        }
    }
}

fn one(mut messages: Vec<Vec<u64>>, flag: u64) -> Result<Vec<u64>> {
    let position = messages
        .iter()
        .position(|message| message.first() == Some(&flag))
        .ok_or_else(|| invalid("copy worker did not emit its required control message"))?;
    Ok(messages.swap_remove(position))
}

/// Generate actual worker frames for one copy. The returned memory records
/// are its boundary assumptions/claims, which the EVM caller must bind.
/// A sparse absent RAM word starts at zero; immutable words must be supplied.
pub fn execute(program: &Program, names: &[String], job: CopyJob) -> Result<CopyExecution> {
    if names.len() != program.source.components.len()
        || job.token >= job.clock
        || ![0, 2, 5].contains(&job.source_namespace)
        || job.valid_bytes > job.byte_count
        || job.byte_count >= 1 << 26
        || job.target_address >= 1 << 26
        || job
            .target_address
            .checked_add(job.byte_count)
            .is_none_or(|end| end >= 1 << 26)
    {
        return Err(invalid("invalid bounded copy request"));
    }
    let source_end = job
        .source_address
        .checked_add(job.valid_bytes)
        .ok_or_else(|| invalid("copy source byte range overflow"))?;
    let backward = job.source_namespace == 0
        && job.source_owner == job.target_owner
        && job.source_address < job.target_address
        && job.target_address < source_end;
    if backward && job.valid_bytes != job.byte_count {
        return Err(invalid(
            "an overlapping padded slice requires a separate immutable source",
        ));
    }
    let initial = vec![
        17,
        job.run,
        job.token,
        job.clock,
        job.source_namespace,
        job.source_owner,
        job.source_address,
        job.target_owner,
        job.target_address,
        job.byte_count,
        job.valid_bytes,
        u64::from(backward),
    ];
    let mut driver = Coordinator {
        program,
        names: names
            .iter()
            .enumerate()
            .map(|(i, name)| (name.as_str(), i as u32))
            .collect(),
        memory: BTreeMap::new(),
        before: BTreeMap::new(),
        frames: vec![vec![]; names.len()],
        visits: BTreeMap::new(),
    };
    for word in job.memory {
        if driver.memory.insert(word.key(), word).is_some() {
            return Err(invalid("duplicate initial copy memory key"));
        }
    }
    let mut cursor = initial.clone();
    let completion = loop {
        if cursor.len() != 12 {
            return Err(invalid("byte-range copy cursor width"));
        }
        if cursor[9] == 0 {
            break one(driver.invoke("copy_slice_done", &cursor[1..])?, 6)?;
        }
        let name = if backward {
            if (cursor[8] + cursor[9]) % 32 == 0 && cursor[9] >= 32 {
                "copy_slice_bulk_backward"
            } else {
                "copy_slice_fragment_backward"
            }
        } else if cursor[8] % 32 == 0 && cursor[9].min(cursor[10]) >= 32 {
            "copy_slice_bulk_forward"
        } else if cursor[8] % 32 == 0 && cursor[10] == 0 && cursor[9] >= 32 {
            "copy_slice_zero_bulk_forward"
        } else {
            "copy_slice_fragment_forward"
        };
        let messages = driver.invoke(name, &cursor[1..])?;
        let pending = one(messages.clone(), 18)?;
        if pending.len() != 12 {
            return Err(invalid("copy continuation width"));
        }
        let request = messages
            .into_iter()
            .find(|message| message[0] != 18)
            .ok_or_else(|| invalid("copy dispatcher has no subjob"))?;
        let done = match request[0] {
            3 => driver.full_words(request)?,
            19 => driver.fragment(&request)?,
            20 => driver.zero_words(request)?,
            _ => return Err(invalid("unknown copy subjob flag")),
        };
        if done.len() != 4 || done[1..3] != pending[1..3] {
            return Err(invalid("copy subjob ticket mismatch"));
        }
        let mut inputs = pending[1..].to_vec();
        inputs.push(done[3]);
        cursor = one(driver.invoke("copy_slice_next", &inputs)?, 17)?;
    };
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
        .flat_map(|c| c.left.iter().chain(&c.right))
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    for (tuples, sign) in [(messages.sends, 1), (messages.receives, -1)] {
        for mut tuple in tuples {
            tuple.resize(width, 0);
            *balance.entry(tuple).or_default() += sign;
        }
    }
    for (tuples, sign) in [
        (
            std::iter::once(initial.clone())
                .chain(initial_memory.iter().map(MemoryWord::record))
                .collect::<Vec<_>>(),
            1,
        ),
        (
            std::iter::once(completion.clone())
                .chain(final_memory.iter().map(MemoryWord::record))
                .collect::<Vec<_>>(),
            -1,
        ),
    ] {
        for mut tuple in tuples {
            tuple.resize(width, 0);
            *balance.entry(tuple).or_default() += sign;
        }
    }
    if balance.values().any(|&count| count != 0) {
        return Err(invalid("copy permutation boundary does not close"));
    }
    Ok(CopyExecution {
        frames: driver.frames,
        report: CopyReport {
            initial_cursor: initial,
            completion,
            backward,
            visits: driver.visits,
            initial_memory,
            final_memory,
        },
    })
}

pub fn execute_json(program: &Program, names: &[String], json: &str) -> Result<CopyExecution> {
    execute(program, names, serde_json::from_str(json)?)
}

impl CopyExecution {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}
