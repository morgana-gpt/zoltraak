//! Execute the bounded node-preimage protocol with actual Keccak receipts.
//! The expected EVM digest is an input claim, never a trusted hash oracle.
use super::copy::MemoryWord;
use crate::dsl::{Execution, Program, Request};
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeHashJob {
    pub run: u64,
    pub ticket: u64,
    pub next_owner: u64,
    pub bytes: Vec<u8>,
    /// Numeric EVM Word256, least-significant 64-bit limb first.
    pub expected_digest: [u64; 4],
}

#[derive(Serialize)]
pub struct NodeHashReport {
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub allocator_before: Vec<u64>,
    pub allocator_after: Vec<u64>,
    pub component_visits: BTreeMap<String, usize>,
    pub declared_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
}

/// Hash-only boundary; declarations are intentionally left to the owner
/// after all readonly consumers have extended the immutable histories.
#[derive(Serialize)]
pub struct NodeHashOpenReport {
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub allocator_before: Vec<u64>,
    pub allocator_after: Vec<u64>,
    pub declaration_demand: Vec<u64>,
    pub component_visits: BTreeMap<String, usize>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
}

pub struct NodeHashOpenExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: NodeHashOpenReport,
}

impl NodeHashOpenReport {
    pub fn initial_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = vec![self.request.clone(), self.allocator_before.clone()];
        boundary.extend(self.initial_memory.iter().map(record));
        boundary
    }

    pub fn final_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = vec![
            self.completion.clone(),
            self.allocator_after.clone(),
            self.declaration_demand.clone(),
        ];
        boundary.extend(self.final_memory.iter().map(record));
        boundary
    }
}

impl NodeHashOpenExecution {
    /// Check the explicit endpoints against the actual frames. Mutated or
    /// stale memory/demand/control endpoints cannot silently pass composition.
    pub fn validate(&self, program: &Program) -> Result<()> {
        check_boundary(
            program,
            &self.frames,
            self.report.initial_boundary(),
            self.report.final_boundary(),
        )
    }

    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}

pub struct NodeHashExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: NodeHashReport,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

fn record(word: &MemoryWord) -> Vec<u64> {
    let mut tuple = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    tuple.extend(word.value);
    tuple
}

struct CachedCall {
    target: u32,
    arguments: Vec<u64>,
    execution: Execution,
}

struct Coordinator<'a> {
    program: &'a Program,
    ids: BTreeMap<&'a str, u32>,
    owner: u64,
    memory: BTreeMap<u64, MemoryWord>,
    frames: Vec<Vec<Vec<u64>>>,
    cached: Option<CachedCall>,
}

impl Coordinator<'_> {
    fn invoke(&mut self, name: &str, inputs: &[u64], visit_memory: bool) -> Result<Vec<Vec<u64>>> {
        let &id = self
            .ids
            .get(name)
            .ok_or_else(|| invalid("missing node hash worker"))?;
        let mut cached = self.cached.take();
        let execution = self
            .program
            .run_with(id, inputs, |_, request, needed, frames| {
                let Request::Call { target, arguments } = request else {
                    return Err(invalid("unexpected node hash advice"));
                };
                let Some(call) = cached.take() else {
                    return Ok(None);
                };
                if *target != call.target
                    || *arguments != call.arguments
                    || needed != call.execution.outputs.len()
                {
                    return Err(invalid("node hash cached call mismatch"));
                }
                for (saved, produced) in frames.iter_mut().zip(call.execution.frames) {
                    saved.extend(produced);
                }
                Ok(Some(call.execution.outputs))
            })?;
        if cached.is_some() {
            return Err(invalid("unused node hash cached call"));
        }
        super::validate::local_frames(&self.program.source, &execution.frames)?;
        let messages = super::validate::word_messages(&self.program.source, &execution.frames)?;
        if visit_memory {
            let is_memory = |tuple: &&Vec<u64>| tuple.len() == 9 && tuple[0] == 1 && tuple[1] == 20;
            let mut incoming: Vec<_> = messages
                .receives
                .iter()
                .filter(is_memory)
                .cloned()
                .collect();
            let mut outgoing: Vec<_> = messages.sends.iter().filter(is_memory).cloned().collect();
            // Inactive final slots are exact cancelling pairs, not declarations.
            incoming.retain(|tuple| {
                if let Some(index) = outgoing.iter().position(|sent| sent == tuple) {
                    outgoing.remove(index);
                    false
                } else {
                    true
                }
            });
            let mut updates = BTreeMap::new();
            for previous in incoming {
                let current = self
                    .memory
                    .get(&previous[3])
                    .ok_or_else(|| invalid("undeclared active node word"))?;
                if previous[2] != self.owner || record(current) != previous {
                    return Err(invalid("node word history mismatch"));
                }
                let index = outgoing
                    .iter()
                    .position(|sent| sent[1..4] == previous[1..4])
                    .ok_or_else(|| invalid("unpaired node word visit"))?;
                let next = outgoing.remove(index);
                if next[5..9] != previous[5..9]
                    || next[4] <= previous[4]
                    || updates
                        .insert(
                            previous[3],
                            MemoryWord {
                                timestamp: next[4],
                                ..current.clone()
                            },
                        )
                        .is_some()
                {
                    return Err(invalid("node word changes value or repeats history"));
                }
            }
            if !outgoing.is_empty() {
                return Err(invalid("unpaired node word update"));
            }
            self.memory.extend(updates);
        }
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        Ok(messages.sends)
    }

    fn block(&mut self, cursor: &[u64]) -> Result<Vec<u64>> {
        if cursor.len() != 36 || cursor[0] != 10 {
            return Err(invalid("node cursor width"));
        }
        let size = cursor[3];
        let offset = cursor[4];
        let full = size - offset >= 136;
        let alignment = offset % 32;
        let count = if full {
            5
        } else if size == offset {
            0
        } else {
            (alignment + size - offset).div_ceil(32)
        };
        if alignment % 8 != 0 || count > 5 {
            return Err(invalid("node block geometry"));
        }
        let mut words = Vec::new();
        for index in 0..count {
            words.push(
                self.memory
                    .get(&(offset / 32 + index))
                    .ok_or_else(|| invalid("missing node preimage word"))?
                    .clone(),
            );
        }
        let mut inputs = cursor[1..].to_vec();
        for index in 0..5 {
            inputs.extend(words.get(index).map_or([0; 4], |word| word.value));
        }
        for index in 0..5 {
            inputs.push(words.get(index).map_or(0, |word| word.timestamp));
        }
        let mut arguments = cursor[11..36].to_vec();
        let mut message = Vec::new();
        for index in 0..5 {
            message.extend(words.get(index).map_or([0; 4], |word| word.value));
        }
        let lane = (alignment / 8) as usize;
        let callee = if full {
            for (state, data) in arguments.iter_mut().zip(&message[lane..lane + 17]) {
                *state ^= data;
            }
            "keccak_f"
        } else {
            arguments.extend_from_slice(&message[lane..lane + 17]);
            arguments.push(size - offset);
            "keccak_final"
        };
        let &target = self
            .ids
            .get(callee)
            .ok_or_else(|| invalid("missing node Keccak callee"))?;
        // Generate exactly the actual called kernel once, then reuse all of its
        // frames and its result advice when the node wrapper binds the receipt.
        let execution = self.program.run(target, &arguments, |_, _, _, _| {
            Err(invalid("unexpected node Keccak advice"))
        })?;
        inputs.extend_from_slice(&execution.outputs);
        self.cached = Some(CachedCall {
            target,
            arguments,
            execution,
        });
        let name = format!(
            "node_hash_{}_{alignment}",
            if full { "full" } else { "final" }
        );
        one_control(self.invoke(&name, &inputs, true)?)
    }
}

fn one_control(messages: Vec<Vec<u64>>) -> Result<Vec<u64>> {
    let mut controls = messages
        .into_iter()
        .filter(|tuple| matches!(tuple.first(), Some(10 | 11)));
    let control = controls
        .next()
        .ok_or_else(|| invalid("missing node hash continuation"))?;
    if controls.next().is_some() {
        return Err(invalid("repeated node hash continuation"));
    }
    Ok(control)
}

pub fn execute_open(
    program: &Program,
    names: &[String],
    job: NodeHashJob,
) -> Result<NodeHashOpenExecution> {
    if job.next_owner == 0 || job.next_owner == u64::MAX || !(1..=532).contains(&job.bytes.len()) {
        return Err(invalid("invalid node owner or byte size"));
    }
    let size = job.bytes.len() as u64;
    let mut driver = Coordinator {
        program,
        ids: names
            .iter()
            .enumerate()
            .map(|(id, name)| (name.as_str(), id as u32))
            .collect(),
        owner: job.next_owner,
        memory: BTreeMap::new(),
        frames: vec![vec![]; names.len()],
        cached: None,
    };
    for (index, bytes) in job.bytes.chunks(32).enumerate() {
        let mut padded = [0u8; 32];
        padded[..bytes.len()].copy_from_slice(bytes);
        driver.memory.insert(
            index as u64,
            MemoryWord {
                namespace: 20,
                owner: job.next_owner,
                index: index as u64,
                timestamp: 0,
                value: std::array::from_fn(|limb| {
                    u64::from_le_bytes(padded[8 * limb..8 * limb + 8].try_into().unwrap())
                }),
            },
        );
    }
    let initial_memory: Vec<_> = driver.memory.values().cloned().collect();
    let mut request = vec![12, job.run, job.ticket];
    request.extend(job.expected_digest);
    let allocator_before = vec![27, job.next_owner];
    let allocator_after = vec![27, job.next_owner + 1];
    let mut start = vec![job.run, job.next_owner, job.ticket, size];
    start.extend(job.expected_digest);
    let start_messages = driver.invoke("node_hash_start", &start, true)?;
    let declaration_demand = start_messages
        .iter()
        .find(|tuple| tuple.len() == 6 && tuple[0..2] == [5, 20])
        .ok_or_else(|| invalid("missing node declaration demand"))?
        .clone();
    let mut cursor = one_control(start_messages)?;
    while cursor[0] == 10 {
        cursor = driver.block(&cursor)?;
    }
    if cursor.len() != 10
        || cursor[0..5] != [11, job.run, job.ticket, job.next_owner, size]
        || cursor[6..10] != job.expected_digest
    {
        return Err(invalid("node completion identity or width"));
    }
    let final_memory: Vec<_> = driver.memory.values().cloned().collect();
    let component_visits = visits(names, &driver.frames);
    let execution = NodeHashOpenExecution {
        frames: driver.frames,
        report: NodeHashOpenReport {
            request,
            completion: cursor,
            allocator_before,
            allocator_after,
            declaration_demand,
            component_visits,
            initial_memory,
            final_memory,
        },
    };
    execution.validate(program)?;
    Ok(execution)
}

fn visits(names: &[String], frames: &[Vec<Vec<u64>>]) -> BTreeMap<String, usize> {
    names
        .iter()
        .zip(frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect()
}

fn check_boundary(
    program: &Program,
    frames: &[Vec<Vec<u64>>],
    initial: Vec<Vec<u64>>,
    final_boundary: Vec<Vec<u64>>,
) -> Result<()> {
    super::validate::local_frames(&program.source, frames)?;
    let messages = super::validate::word_messages(&program.source, frames)?;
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
        (initial, 1),
        (final_boundary, -1),
    ] {
        for mut tuple in tuples {
            if tuple.len() > width {
                return Err(invalid("node boundary tuple exceeds program message width"));
            }
            tuple.resize(width, 0);
            *balance.entry(tuple).or_default() += sign;
        }
    }
    if balance.values().any(|&count| count != 0) {
        return Err(invalid(
            "node request/native/memory/allocator boundary does not close",
        ));
    }
    Ok(())
}

/// Self-contained compatibility wrapper. Only this path closes declarations
/// immediately at hash completion; composable users retain execute_open.
pub fn execute(program: &Program, names: &[String], job: NodeHashJob) -> Result<NodeHashExecution> {
    let open = execute_open(program, names, job)?;
    let report = open.report;
    let run = report.completion[1];
    let owner = report.completion[3];
    let limit = report.completion[4].div_ceil(32);
    let final_memory = report.final_memory;
    let mut driver = Coordinator {
        program,
        ids: names
            .iter()
            .enumerate()
            .map(|(id, name)| (name.as_str(), id as u32))
            .collect(),
        owner,
        memory: BTreeMap::new(),
        frames: open.frames,
        cached: None,
    };
    // Real declaration matrices create exactly the source words read by the
    // hash. They close their final immutable histories and the start's demand.
    let mut declared_cursor = 0;
    for chunk in final_memory.chunks(8) {
        let mut inputs = vec![run, owner, declared_cursor, limit, u64::MAX];
        for word in chunk {
            inputs.extend([word.index, word.timestamp]);
            inputs.extend(word.value);
        }
        driver.invoke(&format!("declare_node_{}", chunk.len()), &inputs, false)?;
        declared_cursor = chunk.last().unwrap().index + 1;
    }
    driver.invoke(
        "declare_anchor_20",
        &[run, owner, declared_cursor, limit, u64::MAX],
        false,
    )?;
    check_boundary(
        program,
        &driver.frames,
        vec![report.request.clone(), report.allocator_before.clone()],
        vec![report.completion.clone(), report.allocator_after.clone()],
    )?;
    let component_visits = visits(names, &driver.frames);
    Ok(NodeHashExecution {
        frames: driver.frames,
        report: NodeHashReport {
            request: report.request,
            completion: report.completion,
            allocator_before: report.allocator_before,
            allocator_after: report.allocator_after,
            component_visits,
            declared_memory: report.initial_memory,
            final_memory,
        },
    })
}

pub fn execute_open_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<NodeHashOpenExecution> {
    execute_open(program, names, serde_json::from_str(json)?)
}

pub fn execute_json(program: &Program, names: &[String], json: &str) -> Result<NodeHashExecution> {
    execute(program, names, serde_json::from_str(json)?)
}

impl NodeHashExecution {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}
