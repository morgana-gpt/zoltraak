//! Actual Osaka MODEXP admission. The funded cursor is an open boundary:
//! the separate bounded modular engine must consume it before success is claimed.
use super::{copy::MemoryWord, integers, validate};
use crate::{Error, ErrorPath, Result, dsl::Program};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Key = (u64, u64, u64);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AdmissionJob {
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
pub struct AdmissionReport {
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub operand_lengths: Option<[u64; 3]>,
    pub quoted_gas: Option<u64>,
    pub component_visits: BTreeMap<String, usize>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
}

pub struct AdmissionExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: AdmissionReport,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}
fn key(word: &MemoryWord) -> Key {
    (word.namespace, word.owner, word.index)
}
fn tuple(word: &MemoryWord) -> Vec<u64> {
    let mut result = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    result.extend(word.value);
    result
}
fn from_tuple(record: &[u64]) -> MemoryWord {
    MemoryWord {
        namespace: record[1],
        owner: record[2],
        index: record[3],
        timestamp: record[4],
        value: record[5..9].try_into().unwrap(),
    }
}

struct Coordinator<'a> {
    program: &'a Program,
    names: &'a [String],
    memory: BTreeMap<Key, MemoryWord>,
    before: BTreeMap<Key, MemoryWord>,
    frames: Vec<Vec<Vec<u64>>>,
}
impl Coordinator<'_> {
    fn word(&self, namespace: u64, owner: u64, index: u64, active: bool) -> Result<MemoryWord> {
        if active {
            if let Some(word) = self.memory.get(&(namespace, owner, index)) {
                return Ok(word.clone());
            }
            if namespace != 0 {
                return Err(invalid("MODEXP immutable source word has no declaration"));
            }
        }
        Ok(MemoryWord {
            namespace,
            owner,
            index,
            timestamp: 0,
            value: [0; 4],
        })
    }
    fn byte(&self, namespace: u64, owner: u64, address: u64) -> Result<u8> {
        let word = self.word(namespace, owner, address / 32, true)?;
        let position = (address % 32) as usize;
        Ok((word.value[3 - position / 8] >> (8 * (7 - position % 8))) as u8)
    }
    fn invoke(&mut self, name: &str, arguments: &[u64]) -> Result<Vec<u64>> {
        let id = self
            .names
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| invalid("missing MODEXP admission component"))?;
        let execution = self
            .program
            .run(id as u32, arguments, |_, site, context, count| {
                integers::witness_advice(site, context, count)
            })?;
        validate::local_frames(&self.program.source, &execution.frames)?;
        let messages = validate::word_messages(&self.program.source, &execution.frames)?;
        let mut outgoing: Vec<_> = messages
            .sends
            .iter()
            .filter(|r| r.len() == 9 && r[0] == 1)
            .cloned()
            .collect();
        let mut incoming: Vec<_> = messages
            .receives
            .iter()
            .filter(|r| r.len() == 9 && r[0] == 1)
            .cloned()
            .collect();
        incoming.retain(|record| {
            if let Some(index) = outgoing.iter().position(|sent| sent == record) {
                outgoing.remove(index);
                false
            } else {
                true
            }
        });
        let mut updates = BTreeMap::new();
        for record in incoming {
            let previous = from_tuple(&record);
            let current = self.word(previous.namespace, previous.owner, previous.index, true)?;
            if tuple(&current) != record {
                return Err(invalid(
                    "MODEXP source history does not match its actual endpoint",
                ));
            }
            let index = outgoing
                .iter()
                .position(|next| next[1..4] == record[1..4])
                .ok_or_else(|| invalid("unpaired MODEXP source update"))?;
            let next = from_tuple(&outgoing.remove(index));
            if next.value != previous.value
                || next.timestamp <= previous.timestamp
                || updates.insert(key(&next), next).is_some()
            {
                return Err(invalid(
                    "MODEXP admission changes bytes or repeats a memory key/timestamp",
                ));
            }
            self.before.entry(key(&previous)).or_insert(previous);
        }
        if !outgoing.is_empty() {
            return Err(invalid("unpaired MODEXP source output"));
        }
        self.memory.extend(updates);
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        let mut controls: Vec<_> = messages
            .sends
            .into_iter()
            .filter(|r| matches!(r.first(), Some(16 | 120 | 121 | 122)))
            .collect();
        if controls.len() != 1 {
            return Err(invalid(
                "MODEXP admission has an invalid continuation count",
            ));
        }
        Ok(controls.remove(0))
    }
}

pub fn admit(program: &Program, names: &[String], job: AdmissionJob) -> Result<AdmissionExecution> {
    if job.clock == 0
        || job.gas >= 1u64 << 32
        || !matches!(job.source_namespace, 0 | 2)
        || (job.byte_count != 0 && job.source_address.checked_add(job.byte_count).is_none())
        || (job.source_namespace == 0 && job.byte_count != 0 && job.source_owner == job.frame)
    {
        return Err(invalid("invalid MODEXP native input boundary"));
    }
    let request = vec![30, job.run, job.frame, job.clock, 5, 0, 0, job.gas, 0, 0, 0];
    let mut coordinator = Coordinator {
        program,
        names,
        memory: BTreeMap::new(),
        before: BTreeMap::new(),
        frames: vec![vec![]; names.len()],
    };
    for word in job.memory {
        if coordinator.memory.insert(key(&word), word).is_some() {
            return Err(invalid("duplicate MODEXP input memory key"));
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
    if coordinator
        .memory
        .insert(key(&descriptor), descriptor)
        .is_some()
    {
        return Err(invalid("MODEXP descriptor supplied twice"));
    }
    let mut lengths = None;
    let mut quoted_gas = None;
    let completion = if job.gas < 500 {
        coordinator.invoke(
            "native_modexp_min_gas_failure",
            &[job.run, job.frame, job.clock, job.gas],
        )?
    } else {
        let available = job.byte_count.min(96);
        let offset = job.source_address % 32;
        let base = job.source_address / 32;
        let mut input = vec![
            job.run,
            job.frame,
            job.clock,
            job.gas,
            job.source_owner,
            job.source_address,
            job.byte_count,
            job.descriptor_timestamp,
        ];
        let words: Vec<_> = (0..4)
            .map(|index| {
                coordinator.word(
                    job.source_namespace,
                    job.source_owner,
                    base + index,
                    available > 0 && index * 32 < offset + available,
                )
            })
            .collect::<Result<_>>()?;
        for word in &words {
            input.extend(word.value);
        }
        input.extend(words.iter().map(|word| word.timestamp));
        input.push(job.source_namespace / 2);
        let header = coordinator.invoke(
            &if job.byte_count >= 96 {
                format!("native_modexp_header_full_{offset}")
            } else {
                "native_modexp_header_short".into()
            },
            &input,
        )?;
        if header.len() != 21 || header[0] != 120 {
            return Err(invalid("MODEXP header result shape"));
        }
        let mut bounded = [0; 3];
        let valid = (0..3).all(|i| {
            let value = &header[9 + 4 * i..13 + 4 * i];
            bounded[i] = value[0];
            value[0] <= 1024 && value[1..].iter().all(|&w| w == 0)
        });
        let cap = coordinator.invoke(
            if valid {
                "native_modexp_check_cap"
            } else {
                "native_modexp_cap_failure"
            },
            &header[1..],
        )?;
        if !valid {
            cap
        } else {
            lengths = Some(bounded);
            if cap.len() != 12 || cap[0] != 121 {
                return Err(invalid("MODEXP cap result shape"));
            }
            let relative = 96 + bounded[0];
            let head_length = bounded[1].min(32);
            let count = head_length.min(job.byte_count.saturating_sub(relative));
            let address = if count == 0 {
                0
            } else {
                job.source_address
                    .checked_add(relative)
                    .ok_or_else(|| invalid("MODEXP exponent source overflow"))?
            };
            let mut bit_length = 0;
            for position in 0..head_length {
                let byte = if position < count {
                    coordinator.byte(job.source_namespace, job.source_owner, address + position)?
                } else {
                    0
                };
                if byte != 0 && bit_length == 0 {
                    bit_length =
                        8 * (head_length - position - 1) + u64::from(8 - byte.leading_zeros());
                }
            }
            let iterations =
                (16 * bounded[1].saturating_sub(32) + bit_length.saturating_sub(1)).max(1);
            let maximum = bounded[0].max(bounded[2]);
            let word_count = (maximum + 7) / 8;
            let square = word_count * word_count;
            let complexity = if maximum <= 32 { 16 } else { 2 * square };
            let raw_price = complexity * iterations;
            let price = raw_price.max(500);
            quoted_gas = Some(price);
            let mut input = cap[1..].to_vec();
            let words: Vec<_> = (0..2)
                .map(|index| {
                    coordinator.word(
                        job.source_namespace,
                        job.source_owner,
                        address / 32 + index,
                        count > 0 && index * 32 < address % 32 + count,
                    )
                })
                .collect::<Result<_>>()?;
            for word in &words {
                input.extend(word.value);
            }
            input.extend(words.iter().map(|word| word.timestamp));
            input.extend([square, word_count * (complexity + iterations), raw_price]);
            coordinator.invoke(
                if price > job.gas {
                    "native_modexp_quote_out_of_gas"
                } else {
                    "native_modexp_quote"
                },
                &input,
            )?
        }
    };
    validate::local_frames(&program.source, &coordinator.frames)?;
    let component_visits = names
        .iter()
        .zip(&coordinator.frames)
        .filter(|(_, v)| !v.is_empty())
        .map(|(n, v)| (n.clone(), v.len()))
        .collect();
    let initial_memory: Vec<_> = coordinator.before.values().cloned().collect();
    let final_memory = coordinator
        .before
        .keys()
        .map(|key| coordinator.memory[key].clone())
        .collect();
    Ok(AdmissionExecution {
        frames: coordinator.frames,
        report: AdmissionReport {
            request,
            completion,
            operand_lengths: lengths,
            quoted_gas,
            component_visits,
            initial_memory,
            final_memory,
        },
    })
}

pub fn admit_json(program: &Program, names: &[String], json: &str) -> Result<AdmissionExecution> {
    admit(program, names, serde_json::from_str(json)?)
}
