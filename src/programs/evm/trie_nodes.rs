//! Execute bounded node parsing with actual hash, byte-codec and cache ports.
//! Host RLP inspection chooses a witness route; the component matrices and
//! complete permutation boundary independently check that route.
use super::{copy::MemoryWord, node_hash, validate};
use crate::dsl::{Execution, Program, Request};
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NodeParseSource {
    Hash {
        bytes: Vec<u8>,
        expected_digest: [u64; 4],
    },
    Inline {
        bytes: Vec<u8>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeParseJob {
    pub run: u64,
    pub ticket: u64,
    pub next_owner: u64,
    pub source: NodeParseSource,
    /// Promised final timestamp of each readonly reference record.
    /// Zero closes a cache with no readers. Open composition can promise a
    /// later timestamp, which actual traversal clients must then supply.
    #[serde(default)]
    pub cache_final_timestamp: u64,
    /// Per-field overrides; unlisted indices use cache_final_timestamp.
    #[serde(default)]
    pub cache_final_timestamps: Vec<u64>,
    /// Closing timestamp of the immutable metadata used for lazy leaf decoding.
    #[serde(default)]
    pub leaf_view_final_timestamp: u64,
}

/// Original parser metadata. Only the parser declares this record; lazy
/// materialization returns a distinct replay tag rather than another76.
#[derive(Clone, Serialize)]
pub struct LeafViewRecord {
    pub view_id: u64,
    pub timestamp: u64,
    pub run: u64,
    pub ticket: u64,
    pub encoded_size: u64,
    pub source_clock: u64,
    pub source_kind: u64,
    pub path_length: u64,
    pub path: [u64; 4],
    pub value_offset: u64,
    pub value_length: u64,
    pub claim: [u64; 4],
}

impl LeafViewRecord {
    pub fn to_tuple(&self) -> Vec<u64> {
        let mut tuple = vec![
            85,
            self.view_id,
            self.timestamp,
            self.run,
            self.ticket,
            self.encoded_size,
            self.source_clock,
            self.source_kind,
            self.path_length,
        ];
        tuple.extend(self.path);
        tuple.extend([self.value_offset, self.value_length]);
        tuple.extend(self.claim);
        tuple
    }
}

/// A whole decoded child reference, kept in one readonly history on flag78.
#[derive(Clone, Serialize)]
pub struct ReferenceHistoryRecord {
    pub view_id: u64,
    pub field_index: u64,
    pub timestamp: u64,
    pub reference_kind: u64,
    pub inline_size: u64,
    /// Numeric EVM Word256, least-significant limb first.
    pub payload: [u64; 4],
}

impl ReferenceHistoryRecord {
    pub fn to_tuple(&self) -> Vec<u64> {
        let mut tuple = vec![
            78,
            self.view_id,
            self.field_index,
            self.timestamp,
            self.reference_kind,
            self.inline_size,
        ];
        tuple.extend(self.payload);
        tuple
    }
}

#[derive(Serialize)]
pub struct NodeParseReport {
    pub request: Vec<u64>,
    pub summary: Vec<u64>,
    pub allocator_before: Vec<u64>,
    pub allocator_after: Vec<u64>,
    pub declaration_demand: Option<Vec<u64>>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
    pub cache_initial: Vec<ReferenceHistoryRecord>,
    pub cache_final: Vec<ReferenceHistoryRecord>,
    pub leaf_view_initial: Option<LeafViewRecord>,
    pub leaf_view_final: Option<LeafViewRecord>,
    pub declarations_closed: bool,
    pub component_visits: BTreeMap<String, usize>,
}

pub struct NodeParseExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: NodeParseReport,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

fn record(word: &MemoryWord) -> Vec<u64> {
    let mut tuple = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    tuple.extend(word.value);
    tuple
}

fn memory_word(tuple: &[u64]) -> Result<MemoryWord> {
    if tuple.len() != 9 || tuple[0] != 1 {
        return Err(invalid("node memory tuple width"));
    }
    Ok(MemoryWord {
        namespace: tuple[1],
        owner: tuple[2],
        index: tuple[3],
        timestamp: tuple[4],
        value: tuple[5..9].try_into().unwrap(),
    })
}

fn reference_history(tuple: &[u64]) -> Result<ReferenceHistoryRecord> {
    if tuple.len() != 10 || tuple[0] != 78 {
        return Err(invalid("parsed reference history tuple width"));
    }
    Ok(ReferenceHistoryRecord {
        view_id: tuple[1],
        field_index: tuple[2],
        timestamp: tuple[3],
        reference_kind: tuple[4],
        inline_size: tuple[5],
        payload: tuple[6..10].try_into().unwrap(),
    })
}

fn leaf_view(tuple: &[u64]) -> Result<LeafViewRecord> {
    if tuple.len() != 19 || tuple[0] != 85 {
        return Err(invalid("leaf-view history tuple width"));
    }
    Ok(LeafViewRecord {
        view_id: tuple[1],
        timestamp: tuple[2],
        run: tuple[3],
        ticket: tuple[4],
        encoded_size: tuple[5],
        source_clock: tuple[6],
        source_kind: tuple[7],
        path_length: tuple[8],
        path: tuple[9..13].try_into().unwrap(),
        value_offset: tuple[13],
        value_length: tuple[14],
        claim: tuple[15..19].try_into().unwrap(),
    })
}

impl NodeParseReport {
    pub fn initial_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = vec![self.request.clone(), self.allocator_before.clone()];
        if !self.declarations_closed {
            boundary.extend(self.initial_memory.iter().map(record));
        }
        // The parser declares the cache, so clients owe its closing records.
        boundary.extend(
            self.cache_final
                .iter()
                .map(ReferenceHistoryRecord::to_tuple),
        );
        boundary.extend(self.leaf_view_final.iter().map(LeafViewRecord::to_tuple));
        boundary
    }

    pub fn final_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = vec![self.summary.clone(), self.allocator_after.clone()];
        if !self.declarations_closed {
            if let Some(demand) = &self.declaration_demand {
                boundary.push(demand.clone());
            }
            boundary.extend(self.final_memory.iter().map(record));
        }
        boundary.extend(
            self.cache_initial
                .iter()
                .map(ReferenceHistoryRecord::to_tuple),
        );
        boundary.extend(self.leaf_view_initial.iter().map(LeafViewRecord::to_tuple));
        boundary
    }
}

impl NodeParseExecution {
    pub fn validate(&self, program: &Program) -> Result<()> {
        validate::local_frames(&program.source, &self.frames)?;
        let messages = validate::word_messages(&program.source, &self.frames)?;
        let width = program
            .source
            .components
            .iter()
            .flat_map(|component| component.left.iter().chain(&component.right))
            .map(Vec::len)
            .max()
            .unwrap_or(0);
        let mut counts = BTreeMap::<Vec<u64>, i64>::new();
        for (tuples, sign) in [
            (messages.sends, 1),
            (messages.receives, -1),
            (self.report.initial_boundary(), 1),
            (self.report.final_boundary(), -1),
        ] {
            for mut tuple in tuples {
                if tuple.len() > width {
                    return Err(invalid("node parser boundary width"));
                }
                tuple.resize(width, 0);
                *counts.entry(tuple).or_default() += sign;
            }
        }
        if counts.values().any(|&count| count != 0) {
            return Err(invalid(
                "node parser hash/codec/memory/cache boundary does not close",
            ));
        }
        Ok(())
    }

    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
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
    cache_initial: BTreeMap<u64, ReferenceHistoryRecord>,
    cache_final: BTreeMap<u64, ReferenceHistoryRecord>,
    cache_stamp: u64,
    cache_stamps: Vec<u64>,
    leaf_view_stamp: u64,
    leaf_view_initial: Option<LeafViewRecord>,
    leaf_view_final: Option<LeafViewRecord>,
    frames: Vec<Vec<Vec<u64>>>,
}

impl Coordinator<'_> {
    fn cache_closing_stamp(&self, field_index: u64) -> u64 {
        self.cache_stamps
            .get(field_index as usize)
            .copied()
            .unwrap_or(self.cache_stamp)
    }
    fn id(&self, name: &str) -> Result<u32> {
        self.ids
            .get(name)
            .copied()
            .ok_or_else(|| invalid("missing node parser component"))
    }

    fn call(&self, name: &str, arguments: Vec<u64>) -> Result<CachedCall> {
        let target = self.id(name)?;
        let execution = self.program.run(target, &arguments, |_, _, _, _| {
            Err(invalid("unexpected node codec advice"))
        })?;
        Ok(CachedCall {
            target,
            arguments,
            execution,
        })
    }

    fn invoke(
        &mut self,
        name: &str,
        inputs: &[u64],
        mut cached: Option<CachedCall>,
        visit_memory: bool,
    ) -> Result<Vec<Vec<u64>>> {
        let execution =
            self.program
                .run_with(self.id(name)?, inputs, |_, request, needed, frames| {
                    let Request::Call { target, arguments } = request else {
                        return Err(invalid("unexpected node parser advice"));
                    };
                    let Some(call) = cached.take() else {
                        return Ok(None);
                    };
                    if *target != call.target
                        || *arguments != call.arguments
                        || needed != call.execution.outputs.len()
                    {
                        return Err(invalid("cached node codec call mismatch"));
                    }
                    for (saved, produced) in frames.iter_mut().zip(call.execution.frames) {
                        saved.extend(produced);
                    }
                    Ok(Some(call.execution.outputs))
                })?;
        if cached.is_some() {
            return Err(invalid("unused node codec execution"));
        }
        validate::local_frames(&self.program.source, &execution.frames)?;
        let messages = validate::word_messages(&self.program.source, &execution.frames)?;
        if visit_memory {
            self.update_memory(&messages)?;
        }
        for sent in messages
            .sends
            .iter()
            .filter(|tuple| tuple.len() == 10 && tuple[0] == 78)
        {
            let initial = reference_history(sent)?;
            let final_tuple = messages
                .receives
                .iter()
                .find(|tuple| tuple.len() == 10 && tuple[0..3] == sent[0..3])
                .ok_or_else(|| invalid("unpaired parsed reference cache declaration"))?;
            let final_word = reference_history(final_tuple)?;
            let key = initial.field_index;
            if initial.view_id != self.owner
                || initial.timestamp != 0
                || final_tuple[4..10] != sent[4..10]
                || final_word.timestamp != self.cache_closing_stamp(key)
                || self.cache_initial.insert(key, initial).is_some()
                || self.cache_final.insert(key, final_word).is_some()
            {
                return Err(invalid("repeated or changed parsed reference cache"));
            }
        }
        for sent in messages
            .sends
            .iter()
            .filter(|tuple| tuple.len() == 19 && tuple[0] == 85)
        {
            let initial = leaf_view(sent)?;
            let closing = messages
                .receives
                .iter()
                .find(|tuple| tuple.len() == 19 && tuple[0..2] == sent[0..2])
                .ok_or_else(|| invalid("unpaired leaf-view declaration"))?;
            let final_view = leaf_view(closing)?;
            if initial.view_id != self.owner
                || initial.timestamp != 0
                || final_view.timestamp != self.leaf_view_stamp
                || sent[3..19] != closing[3..19]
                || self.leaf_view_initial.replace(initial).is_some()
                || self.leaf_view_final.replace(final_view).is_some()
            {
                return Err(invalid("repeated or changed leaf-view declaration"));
            }
        }
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        Ok(messages.sends)
    }

    fn update_memory(&mut self, messages: &validate::WordMessages) -> Result<()> {
        let raw = |tuple: &&Vec<u64>| tuple.len() == 9 && tuple[0..2] == [1, 20];
        let mut incoming: Vec<_> = messages.receives.iter().filter(raw).cloned().collect();
        let mut outgoing: Vec<_> = messages.sends.iter().filter(raw).cloned().collect();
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
                .ok_or_else(|| invalid("undeclared node parser source"))?;
            if record(current) != previous {
                return Err(invalid("node parser source history mismatch"));
            }
            let index = outgoing
                .iter()
                .position(|sent| sent[1..4] == previous[1..4])
                .ok_or_else(|| invalid("unpaired node parser source update"))?;
            let next = memory_word(&outgoing.remove(index))?;
            if next.owner != self.owner
                || next.value != current.value
                || next.timestamp <= current.timestamp
                || updates.insert(next.index, next).is_some()
            {
                return Err(invalid(
                    "node parser changed bytes or repeated source visit",
                ));
            }
        }
        if !outgoing.is_empty() {
            return Err(invalid("unpaired node parser source record"));
        }
        self.memory.extend(updates);
        Ok(())
    }

    fn word(&self, index: u64) -> MemoryWord {
        self.memory.get(&index).cloned().unwrap_or(MemoryWord {
            namespace: 20,
            owner: self.owner,
            index,
            timestamp: 0,
            value: [0; 4],
        })
    }

    fn source_pair(&self, literal: bool, claim: &[u64], index: u64) -> ([u8; 64], [MemoryWord; 2]) {
        let words = [self.word(index), self.word(index + 1)];
        let mut bytes = [0; 64];
        if literal {
            for (i, &word) in claim.iter().enumerate() {
                bytes[8 * i..8 * i + 8].copy_from_slice(&word.to_le_bytes());
            }
        } else {
            for (i, word) in words.iter().enumerate() {
                for (j, limb) in word.value.iter().enumerate() {
                    bytes[32 * i + 8 * j..32 * i + 8 * j + 8].copy_from_slice(&limb.to_le_bytes());
                }
            }
        }
        (bytes, words)
    }

    fn fields(&mut self, ready: &[u64], field_count: usize) -> Result<Vec<u64>> {
        let literal = ready[10] == 1;
        if field_count == 17 {
            let mut inputs = vec![
                ready[1], ready[2], ready[3], ready[5], ready[6], ready[7], ready[8], ready[10],
            ];
            inputs.extend_from_slice(&ready[11..15]);
            let mut cursor = control(self.invoke("trie_branch_begin", &inputs, None, true)?, 74)?;
            for _ in 0..16 {
                let position = cursor[6];
                let (bytes, words) = self.source_pair(literal, &cursor[10..14], position / 32);
                let offset = if literal {
                    position as usize
                } else {
                    (position % 32) as usize
                };
                let mut arguments = vec![cursor[4] - position];
                arguments.extend(carriers(&bytes[offset..offset + 33], 5));
                let call = self.call("trie_child_reference_decode", arguments)?;
                let mut inputs = cursor[1..].to_vec();
                if !literal {
                    append_words(&mut inputs, &words);
                }
                inputs.extend_from_slice(&call.execution.outputs);
                inputs.push(self.cache_closing_stamp(cursor[7]));
                let name = if literal {
                    "trie_branch_field_literal".to_owned()
                } else {
                    format!("trie_branch_field_buffer_{}", position % 32)
                };
                cursor = control(self.invoke(&name, &inputs, Some(call), true)?, 74)?;
            }
            let mut inputs = cursor[1..].to_vec();
            if !literal {
                let word = self.word(cursor[6] / 32);
                inputs.extend(word.value);
                inputs.push(word.timestamp);
            }
            return control(
                self.invoke(
                    if literal {
                        "trie_branch_finish_literal"
                    } else {
                        "trie_branch_finish_buffer"
                    },
                    &inputs,
                    None,
                    true,
                )?,
                76,
            );
        }
        if field_count != 2 {
            return Err(invalid("trie node has neither two nor seventeen fields"));
        }
        let header = ready[7] as usize;
        if ![1, 2].contains(&header) || (literal && header != 1) {
            return Err(invalid("oversized path-node list header"));
        }
        let (bytes, words) = self.source_pair(literal, &ready[11..15], 0);
        let short = bytes[header] >= 128;
        let payload_start = header + usize::from(short);
        let hp_size = if short {
            u64::from(bytes[header] & 63)
        } else {
            1
        };
        let mut arguments = vec![hp_size];
        arguments.extend(carriers(&bytes[payload_start..payload_start + 33], 5));
        let call = self.call("trie_compact_path_decode", arguments)?;
        let mut inputs = vec![ready[1], ready[2], ready[3], ready[5], ready[6]];
        inputs.extend_from_slice(&ready[11..15]);
        if !literal {
            append_words(&mut inputs, &words);
        }
        inputs.extend_from_slice(&call.execution.outputs);
        let name = format!(
            "trie_path_compact_{}_{}",
            if literal {
                "inline".to_owned()
            } else {
                format!("buffer_{header}")
            },
            if short { "short" } else { "single" }
        );
        let cursor = control(self.invoke(&name, &inputs, Some(call), true)?, 77)?;
        let mut inputs = vec![
            cursor[1], cursor[2], cursor[3], cursor[4], cursor[5], cursor[6],
        ];
        inputs.extend_from_slice(&cursor[8..13]);
        inputs.extend_from_slice(&cursor[14..18]);
        let position = cursor[6];
        let (bytes, words) = self.source_pair(literal, &cursor[14..18], position / 32);
        if !literal {
            append_words(&mut inputs, &words);
        }
        if cursor[13] == 0 {
            let offset = if literal {
                position as usize
            } else {
                (position % 32) as usize
            };
            let mut arguments = vec![cursor[4] - position];
            arguments.extend(carriers(&bytes[offset..offset + 33], 5));
            let call = self.call("trie_child_reference_decode", arguments)?;
            inputs.extend_from_slice(&call.execution.outputs);
            inputs.push(self.cache_closing_stamp(0));
            let name = if literal {
                "trie_extension_inline".to_owned()
            } else {
                format!("trie_extension_buffer_{}", position % 32)
            };
            control(self.invoke(&name, &inputs, Some(call), true)?, 76)
        } else {
            let first = bytes[if literal {
                position as usize
            } else {
                (position % 32) as usize
            }];
            let kind = if first < 128 {
                "single"
            } else if first <= 183 {
                "short"
            } else {
                "long"
            };
            inputs.push(self.leaf_view_stamp);
            control(
                self.invoke(
                    &format!(
                        "trie_leaf_value_{}_{}",
                        if literal { "inline" } else { "buffer" },
                        kind
                    ),
                    &inputs,
                    None,
                    true,
                )?,
                76,
            )
        }
    }
}

fn append_words(inputs: &mut Vec<u64>, words: &[MemoryWord; 2]) {
    inputs.extend(words[0].value);
    inputs.extend(words[1].value);
    inputs.extend([words[0].timestamp, words[1].timestamp]);
}

fn carriers(bytes: &[u8], count: usize) -> Vec<u64> {
    let mut padded = vec![0; 8 * count];
    padded[..bytes.len()].copy_from_slice(bytes);
    padded
        .chunks_exact(8)
        .map(|word| u64::from_le_bytes(word.try_into().unwrap()))
        .collect()
}

fn control(messages: Vec<Vec<u64>>, flag: u64) -> Result<Vec<u64>> {
    let mut controls = messages
        .into_iter()
        .filter(|tuple| tuple.first() == Some(&flag));
    let result = controls
        .next()
        .ok_or_else(|| invalid("missing node parser continuation"))?;
    if controls.next().is_some() {
        return Err(invalid("repeated node parser continuation"));
    }
    Ok(result)
}

fn field_count(bytes: &[u8], header: usize) -> Result<usize> {
    let mut position = header;
    let mut count = 0;
    while position < bytes.len() {
        let prefix = bytes[position];
        let (head, payload) = match prefix {
            0..=127 => (0, 1),
            128..=183 => (1, (prefix - 128) as usize),
            192..=247 => (1, (prefix - 192) as usize),
            184 | 248 => (
                2,
                *bytes
                    .get(position + 1)
                    .ok_or_else(|| invalid("truncated node field"))? as usize,
            ),
            185 | 249 => (
                3,
                256 * usize::from(
                    *bytes
                        .get(position + 1)
                        .ok_or_else(|| invalid("truncated node field"))?,
                ) + usize::from(
                    *bytes
                        .get(position + 2)
                        .ok_or_else(|| invalid("truncated node field"))?,
                ),
            ),
            _ => return Err(invalid("oversized node field prefix")),
        };
        position = position
            .checked_add(head + payload)
            .ok_or_else(|| invalid("node field extent overflow"))?;
        count += 1;
        if position > bytes.len() || count > 17 {
            return Err(invalid("node field exceeds encoded extent"));
        }
    }
    Ok(count)
}

pub fn execute_open(
    program: &Program,
    names: &[String],
    job: NodeParseJob,
) -> Result<NodeParseExecution> {
    if job.cache_final_timestamps.len() > 16 {
        return Err(invalid("too many reference-cache closing stamps"));
    }
    if job.next_owner == 0 || job.next_owner == u64::MAX {
        return Err(invalid("invalid parsed node ID"));
    }
    let bytes = match &job.source {
        NodeParseSource::Hash { bytes, .. } | NodeParseSource::Inline { bytes } => bytes,
    };
    let mut driver = Coordinator {
        program,
        ids: names
            .iter()
            .enumerate()
            .map(|(id, name)| (name.as_str(), id as u32))
            .collect(),
        owner: job.next_owner,
        memory: BTreeMap::new(),
        cache_initial: BTreeMap::new(),
        cache_final: BTreeMap::new(),
        cache_stamp: job.cache_final_timestamp,
        cache_stamps: job.cache_final_timestamps.clone(),
        leaf_view_stamp: job.leaf_view_final_timestamp,
        leaf_view_initial: None,
        leaf_view_final: None,
        frames: vec![vec![]; names.len()],
    };
    let allocator_before = vec![27, job.next_owner];
    let allocator_after = vec![27, job.next_owner + 1];
    let (request, initial_memory, declaration_demand, ready) = match &job.source {
        NodeParseSource::Hash {
            expected_digest, ..
        } => {
            let hash = node_hash::execute_open(
                program,
                names,
                node_hash::NodeHashJob {
                    run: job.run,
                    ticket: job.ticket,
                    next_owner: job.next_owner,
                    bytes: bytes.clone(),
                    expected_digest: *expected_digest,
                },
            )?;
            let h = hash.report;
            driver.frames = hash.frames;
            driver.memory = h
                .final_memory
                .into_iter()
                .map(|word| (word.index, word))
                .collect();
            let first = driver.word(0);
            let mut inputs = vec![
                job.run,
                job.ticket,
                job.next_owner,
                u64::MAX,
                h.completion[5],
            ];
            inputs.extend(first.value);
            inputs.push(first.timestamp);
            inputs.extend(expected_digest);
            let kind = match bytes[0] {
                128 => "empty",
                192..=247 => "short_list",
                248 => "long_list_1",
                249 => "long_list_2",
                _ => {
                    return Err(invalid(
                        "node outer item is not an admitted list or empty trie",
                    ))
                }
            };
            let ready = control(
                driver.invoke(&format!("trie_node_header_{kind}"), &inputs, None, true)?,
                73,
            )?;
            (
                h.request,
                h.initial_memory,
                Some(h.declaration_demand),
                ready,
            )
        }
        NodeParseSource::Inline { .. } => {
            if !(1..=31).contains(&bytes.len()) {
                return Err(invalid("inline node size outside one word"));
            }
            let mut padded = [0; 32];
            padded[..bytes.len()].copy_from_slice(bytes);
            let payload: Vec<_> = (0..4)
                .map(|limb| {
                    u64::from_be_bytes(padded[24 - 8 * limb..32 - 8 * limb].try_into().unwrap())
                })
                .collect();
            let mut request = vec![75, job.run, job.ticket, bytes.len() as u64];
            request.extend_from_slice(&payload);
            let mut inputs = vec![job.run, job.ticket, job.next_owner, bytes.len() as u64];
            inputs.extend(payload);
            let ready = control(
                driver.invoke("trie_inline_header", &inputs, None, true)?,
                73,
            )?;
            (request, vec![], None, ready)
        }
    };
    if ready.len() != 15 || ready[3] != job.next_owner || ready[5] != bytes.len() as u64 {
        return Err(invalid("node ready identity or width"));
    }
    let summary = if ready[9] == 0 {
        let mut inputs = vec![job.run, job.ticket, job.next_owner, ready[6]];
        inputs.extend_from_slice(&ready[11..15]);
        control(driver.invoke("trie_node_empty", &inputs, None, true)?, 76)?
    } else {
        driver.fields(&ready, field_count(bytes, ready[7] as usize)?)?
    };
    if summary.len() != 19 {
        return Err(invalid("parsed node summary width"));
    }
    let component_visits = names
        .iter()
        .zip(&driver.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    let execution = NodeParseExecution {
        frames: driver.frames,
        report: NodeParseReport {
            request,
            summary,
            allocator_before,
            allocator_after,
            declaration_demand,
            initial_memory,
            final_memory: driver.memory.into_values().collect(),
            cache_initial: driver.cache_initial.into_values().collect(),
            cache_final: driver.cache_final.into_values().collect(),
            leaf_view_initial: driver.leaf_view_initial,
            leaf_view_final: driver.leaf_view_final,
            declarations_closed: false,
            component_visits,
        },
    };
    execution.validate(program)?;
    Ok(execution)
}

pub fn execute(
    program: &Program,
    names: &[String],
    job: NodeParseJob,
) -> Result<NodeParseExecution> {
    if job.cache_final_timestamp != 0
        || job.leaf_view_final_timestamp != 0
        || job.cache_final_timestamps.iter().any(|&stamp| stamp != 0)
    {
        return Err(invalid(
            "standalone node parser cannot supply future cache readers",
        ));
    }
    let mut open = execute_open(program, names, job)?;
    if let Some(demand) = &open.report.declaration_demand {
        let ids: BTreeMap<_, _> = names
            .iter()
            .enumerate()
            .map(|(id, name)| (name.as_str(), id as u32))
            .collect();
        let run = demand[2];
        let owner = demand[3];
        let limit = demand[4];
        let mut cursor = 0;
        for chunk in open.report.final_memory.chunks(8) {
            let mut inputs = vec![run, owner, cursor, limit, u64::MAX];
            for word in chunk {
                inputs.extend([word.index, word.timestamp]);
                inputs.extend(word.value);
            }
            let name = format!("declare_node_{}", chunk.len());
            let part = program.run(
                *ids.get(name.as_str())
                    .ok_or_else(|| invalid("missing node declaration"))?,
                &inputs,
                |_, _, _, _| Err(invalid("unexpected node declaration advice")),
            )?;
            for (saved, produced) in open.frames.iter_mut().zip(part.frames) {
                saved.extend(produced);
            }
            cursor = chunk.last().unwrap().index + 1;
        }
        let part = program.run(
            *ids.get("declare_anchor_20")
                .ok_or_else(|| invalid("missing node declaration anchor"))?,
            &[run, owner, cursor, limit, u64::MAX],
            |_, _, _, _| Err(invalid("unexpected node anchor advice")),
        )?;
        for (saved, produced) in open.frames.iter_mut().zip(part.frames) {
            saved.extend(produced);
        }
    }
    open.report.declarations_closed = true;
    open.report.component_visits = names
        .iter()
        .zip(&open.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    open.validate(program)?;
    Ok(open)
}

pub fn execute_open_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<NodeParseExecution> {
    execute_open(program, names, serde_json::from_str(json)?)
}

pub fn execute_json(program: &Program, names: &[String], json: &str) -> Result<NodeParseExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
