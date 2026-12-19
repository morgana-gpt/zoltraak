//! Execute the SHA-256/RIPEMD-160 streaming workers against their native
//! input boundary. Actual loader ports bind bytes and padding; actual pure
//! compression receipts bind state updates. No digest oracle is trusted.
use super::copy::MemoryWord;
use crate::dsl::{Execution, Program, Request};
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type MemoryKey = (u64, u64, u64);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HashPrecompileJob {
    pub run: u64,
    pub frame: u64,
    pub clock: u64,
    pub gas: u64,
    pub address: u64,
    pub source_namespace: u64,
    pub source_owner: u64,
    pub source_address: u64,
    pub byte_count: u64,
    pub descriptor_timestamp: u64,
    pub memory: Vec<MemoryWord>,
}

#[derive(Serialize)]
pub struct HashPrecompileReport {
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub output: Vec<u8>,
    pub component_visits: BTreeMap<String, usize>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
}

pub struct HashPrecompileExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: HashPrecompileReport,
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
    cached_compression: Option<CachedCompression>,
}

struct CachedCompression {
    target: u32,
    arguments: Vec<u64>,
    execution: Execution,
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
        Err(invalid(
            "native hash source has no immutable word declaration",
        ))
    }

    fn invoke(&mut self, name: &str, inputs: &[u64]) -> Result<Vec<Vec<u64>>> {
        let &id = self
            .ids
            .get(name)
            .ok_or_else(|| invalid("missing native hash worker"))?;
        let mut cached = self.cached_compression.take();
        let execution = self
            .program
            .run_with(id, inputs, |_, request, needed, frames| {
                let Request::Call { target, arguments } = request else {
                    return Err(invalid("unexpected native hash witness advice"));
                };
                let Some(compression) = cached.take() else {
                    return Ok(None);
                };
                if *target != compression.target
                    || *arguments != compression.arguments
                    || needed != compression.execution.outputs.len()
                {
                    return Err(invalid("native hash cached compression call mismatch"));
                }
                for (saved, produced) in frames.iter_mut().zip(compression.execution.frames) {
                    saved.extend(produced);
                }
                Ok(Some(compression.execution.outputs))
            })?;
        if cached.is_some() {
            return Err(invalid("unused native hash compression witness"));
        }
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
                return Err(invalid("native hash memory history mismatch"));
            }
            let index = outgoing
                .iter()
                .position(|sent| sent[1..4] == tuple[1..4])
                .ok_or_else(|| invalid("unpaired native hash memory visit"))?;
            let next = from_record(&outgoing.remove(index));
            let output_write = next.namespace == 0 && next.owner == self.frame && next.index == 0;
            if (!output_write && next.value != current.value)
                || next.timestamp <= current.timestamp
                || updates.insert(key(&next), next).is_some()
            {
                return Err(invalid(
                    "native hash changes a source or repeats a timestamp/key",
                ));
            }
            self.before.entry(key(&previous)).or_insert(previous);
        }
        if !outgoing.is_empty() {
            return Err(invalid("unpaired native hash memory update"));
        }
        self.memory.extend(updates);
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        let continuations: Vec<_> = messages
            .sends
            .into_iter()
            .filter(|tuple| matches!(tuple.first(), Some(16 | 66 | 67 | 68 | 69)))
            .collect();
        if continuations.is_empty() || continuations.len() > 2 {
            return Err(invalid("native hash worker has invalid continuation count"));
        }
        Ok(continuations)
    }
}

fn exactly_one(mut continuations: Vec<Vec<u64>>) -> Result<Vec<u64>> {
    if continuations.len() != 1 {
        return Err(invalid("native hash expected one continuation"));
    }
    Ok(continuations.remove(0))
}

pub fn execute(
    program: &Program,
    names: &[String],
    job: HashPrecompileJob,
) -> Result<HashPrecompileExecution> {
    if job.clock == 0
        || job.gas >= (1u64 << 32)
        || !matches!(job.address, 2 | 3)
        || !matches!(job.source_namespace, 0 | 2)
        || (job.source_namespace == 0 && job.source_owner == job.frame)
        || (job.byte_count != 0 && job.source_address.checked_add(job.byte_count).is_none())
    {
        return Err(invalid("invalid native hash input boundary"));
    }
    let request = vec![
        30,
        job.run,
        job.frame,
        job.clock,
        job.address,
        0,
        0,
        job.gas,
        0,
        0,
        0,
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
        frame: job.frame,
        cached_compression: None,
    };
    for word in job.memory {
        if driver.memory.insert(key(&word), word).is_some() {
            return Err(invalid("duplicate native hash initial memory key"));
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
        return Err(invalid("native hash descriptor supplied twice"));
    }
    let algorithm = if job.address == 2 {
        "sha256"
    } else {
        "ripemd160"
    };
    let price = if job.address == 2 { 60 } else { 600 }
        + ((u128::from(job.byte_count) + 31) / 32) * if job.address == 2 { 12 } else { 120 };
    let entry = format!(
        "native_{}{algorithm}_{}",
        if job.source_namespace == 2 {
            "root_"
        } else {
            ""
        },
        if price > u128::from(job.gas) {
            "out_of_gas"
        } else {
            "begin"
        }
    );
    let inputs = [
        job.run,
        job.frame,
        job.clock,
        job.gas,
        job.source_owner,
        job.source_address,
        job.byte_count,
        job.descriptor_timestamp,
    ];
    let mut cursor = exactly_one(driver.invoke(&entry, &inputs)?)?;
    while cursor.first() == Some(&66) {
        if cursor.len() != 16 {
            return Err(invalid("native hash cursor width"));
        }
        if cursor[11] == 2 {
            cursor =
                exactly_one(driver.invoke(&format!("native_{algorithm}_finish"), &cursor[1..])?)?;
            continue;
        }
        let stage = match cursor[11] {
            0 if cursor[9] >= 64 => "full",
            0 => "tail",
            1 => "second_padding",
            _ => return Err(invalid("native hash padding phase")),
        };
        let messages = driver.invoke(&format!("native_hash_request_{stage}"), &cursor[1..])?;
        let pending = messages
            .iter()
            .find(|tuple| tuple.first() == Some(&69))
            .ok_or_else(|| invalid("missing native hash compression continuation"))?;
        let load = messages
            .iter()
            .find(|tuple| tuple.first() == Some(&67))
            .ok_or_else(|| invalid("missing native hash load request"))?;
        if pending.len() != 16 || load.len() != 13 {
            return Err(invalid("native hash loader request width"));
        }
        let count = load[8];
        let alignment = load[7] % 32;
        let source_word_count = if count == 0 {
            0
        } else {
            (alignment + count).div_ceil(32)
        };
        if count > 64 || source_word_count > 3 {
            return Err(invalid("native hash loader block bound"));
        }
        let mut source = Vec::new();
        for index in 0..source_word_count {
            source.push(driver.word(load[5], load[6], load[7] / 32 + index)?);
        }
        let mut load_inputs = load[1..].to_vec();
        for index in 0..3 {
            load_inputs.extend(source.get(index).map_or([0; 4], |word| word.value));
        }
        for index in 0..3 {
            load_inputs.push(source.get(index).map_or(0, |word| word.timestamp));
        }
        let loader = if count == 64 {
            format!("native_hash_load_full_{alignment}")
        } else if count != 0 {
            "native_hash_load_tail".to_owned()
        } else if load[9] == 1 {
            "native_hash_load_empty_padding".to_owned()
        } else {
            "native_hash_load_second_padding".to_owned()
        };
        let block = exactly_one(driver.invoke(&loader, &load_inputs)?)?;
        if block.len() != 13 || block[0] != 68 {
            return Err(invalid("native hash loader reply width"));
        }
        let mut compression_inputs = pending[12..if job.address == 2 { 16 } else { 15 }].to_vec();
        for lane in &block[5..13] {
            compression_inputs.push(if job.address == 2 {
                lane.swap_bytes().rotate_left(32)
            } else {
                *lane
            });
        }
        let &compression_id = driver
            .ids
            .get(format!("{algorithm}_compress").as_str())
            .ok_or_else(|| invalid("missing native hash pure compression"))?;
        // Run the actual compression kernel once. Reuse its frames when the
        // wrapper invokes exactly that call, including the binding receipt.
        let compression = program.run(compression_id, &compression_inputs, |_, _, _, _| {
            Err(invalid("unexpected native hash compression advice"))
        })?;
        let advice = compression.outputs.clone();
        driver.cached_compression = Some(CachedCompression {
            target: compression_id,
            arguments: compression_inputs,
            execution: compression,
        });
        let mut inputs = pending[1..].to_vec();
        inputs.push(block[4]);
        inputs.extend_from_slice(&block[5..13]);
        inputs.extend(advice);
        if job.address == 3 {
            inputs.push(0);
        }
        cursor =
            exactly_one(driver.invoke(&format!("native_hash_{algorithm}_compress"), &inputs)?)?;
    }
    if cursor.len() != 9 || cursor[0] != 16 || cursor[1..3] != request[1..3] {
        return Err(invalid("native hash completion identity or width"));
    }
    let mut output = Vec::new();
    if cursor[4] == 0 {
        let word = driver.word(0, job.frame, 0)?;
        for limb in word.value.iter().rev() {
            output.extend(limb.to_be_bytes());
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
        return Err(invalid("native hash permutation boundary does not close"));
    }
    let component_visits = names
        .iter()
        .zip(&driver.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    Ok(HashPrecompileExecution {
        frames: driver.frames,
        report: HashPrecompileReport {
            request,
            completion: cursor,
            output,
            component_visits,
            initial_memory,
            final_memory,
        },
    })
}

pub fn execute_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<HashPrecompileExecution> {
    execute(program, names, serde_json::from_str(json)?)
}

impl HashPrecompileExecution {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}
