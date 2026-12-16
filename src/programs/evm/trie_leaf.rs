//! Byte-backed leaf decoding. Actual parser, scalar/account codec and readonly
//! resource matrices bind the typed cache; host routing supplies no oracle.
use super::{copy::MemoryWord, trie_nodes, validate};
use crate::dsl::{Execution, Program, Request};
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeafRole {
    Storage,
    Account,
}
impl LeafRole {
    fn id(self) -> u64 {
        match self {
            Self::Storage => 0,
            Self::Account => 1,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeafDecodeJob {
    pub node: trie_nodes::NodeParseJob,
    pub role: LeafRole,
    #[serde(default)]
    pub leaf_final_timestamp: u64,
    #[serde(default)]
    pub from_cached_view: bool,
}

#[derive(Clone, Serialize)]
pub struct DecodedLeafRecord {
    pub view_id: u64,
    pub timestamp: u64,
    pub role: LeafRole,
    pub nonce: u64,
    pub balance_or_storage: [u64; 4],
    pub storage_root: [u64; 4],
    pub code_hash: [u64; 4],
}
impl DecodedLeafRecord {
    pub fn to_tuple(&self) -> Vec<u64> {
        let mut tuple = vec![79, self.view_id, self.timestamp, self.role.id(), self.nonce];
        tuple.extend(self.balance_or_storage);
        tuple.extend(self.storage_root);
        tuple.extend(self.code_hash);
        tuple
    }
}

#[derive(Serialize)]
pub struct LeafDecodeReport {
    pub request: Vec<u64>,
    pub parsed_summary: Vec<u64>,
    pub materialization_request: Option<Vec<u64>>,
    pub ready: Vec<u64>,
    pub allocator_before: Vec<u64>,
    pub allocator_after: Vec<u64>,
    pub declaration_demand: Option<Vec<u64>>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
    pub leaf_initial: DecodedLeafRecord,
    pub leaf_final: DecodedLeafRecord,
    pub declarations_closed: bool,
    pub component_visits: BTreeMap<String, usize>,
}

pub struct LeafDecodeExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: LeafDecodeReport,
}
fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}
fn record(word: &MemoryWord) -> Vec<u64> {
    let mut tuple = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    tuple.extend(word.value);
    tuple
}
fn id(names: &[String], name: &str) -> Result<u32> {
    names
        .iter()
        .position(|candidate| candidate == name)
        .map(|n| n as u32)
        .ok_or_else(|| invalid("missing leaf component"))
}
fn visits(names: &[String], frames: &[Vec<Vec<u64>>]) -> BTreeMap<String, usize> {
    names
        .iter()
        .zip(frames)
        .filter(|(_, f)| !f.is_empty())
        .map(|(n, f)| (n.clone(), f.len()))
        .collect()
}
fn append(frames: &mut [Vec<Vec<u64>>], part: Execution) {
    for (saved, produced) in frames.iter_mut().zip(part.frames) {
        saved.extend(produced)
    }
}

impl LeafDecodeReport {
    pub fn initial_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = vec![
            self.request.clone(),
            self.allocator_before.clone(),
            self.leaf_final.to_tuple(),
        ];
        if let Some(request) = &self.materialization_request {
            boundary.push(request.clone());
        }
        if !self.declarations_closed {
            boundary.extend(self.initial_memory.iter().map(record));
        }
        boundary
    }
    pub fn final_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = vec![
            self.ready.clone(),
            self.allocator_after.clone(),
            self.leaf_initial.to_tuple(),
        ];
        if self.materialization_request.is_some() {
            boundary.push(self.parsed_summary.clone());
        }
        if !self.declarations_closed {
            if let Some(demand) = &self.declaration_demand {
                boundary.push(demand.clone())
            }
            boundary.extend(self.final_memory.iter().map(record));
        }
        boundary
    }
}
impl LeafDecodeExecution {
    pub fn validate(&self, program: &Program) -> Result<()> {
        validate::local_frames(&program.source, &self.frames)?;
        let messages = validate::word_messages(&program.source, &self.frames)?;
        let mut expected_ready = self.report.parsed_summary.clone();
        if expected_ready.len() != 19 || expected_ready[0] != 76 || expected_ready[7] != 3 {
            return Err(invalid("leaf report parsed summary shape"));
        }
        expected_ready[0] = 80;
        expected_ready[5] = expected_ready[5]
            .checked_add(1)
            .ok_or_else(|| invalid("leaf report clock wraps"))?;
        expected_ready.push(self.report.leaf_initial.role.id());
        if expected_ready != self.report.ready
            || !messages
                .sends
                .contains(&self.report.leaf_initial.to_tuple())
            || !messages
                .receives
                .contains(&self.report.leaf_final.to_tuple())
        {
            return Err(invalid("leaf report differs from actual ready/cache ports"));
        }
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
            (self.report.initial_boundary(), 1),
            (self.report.final_boundary(), -1),
        ] {
            for mut tuple in tuples {
                if tuple.len() > width {
                    return Err(invalid("leaf boundary width"));
                }
                tuple.resize(width, 0);
                *balance.entry(tuple).or_default() += sign;
            }
        }
        if balance.values().any(|&v| v != 0) {
            return Err(invalid(
                "leaf parser/codec/raw/cache boundary does not close",
            ));
        }
        Ok(())
    }
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}

fn update_memory(
    memory: &mut BTreeMap<u64, MemoryWord>,
    messages: &validate::WordMessages,
) -> Result<()> {
    let raw = |t: &&Vec<u64>| t.len() == 9 && t[0..2] == [1, 20];
    let mut incoming: Vec<_> = messages.receives.iter().filter(raw).cloned().collect();
    let mut outgoing: Vec<_> = messages.sends.iter().filter(raw).cloned().collect();
    incoming.retain(|t| {
        if let Some(i) = outgoing.iter().position(|sent| sent == t) {
            outgoing.remove(i);
            false
        } else {
            true
        }
    });
    let mut updates = BTreeMap::new();
    for previous in incoming {
        let current = memory
            .get(&previous[3])
            .ok_or_else(|| invalid("undeclared leaf source word"))?;
        if record(current) != previous {
            return Err(invalid("leaf source history mismatch"));
        }
        let index = outgoing
            .iter()
            .position(|sent| sent[1..4] == previous[1..4])
            .ok_or_else(|| invalid("unpaired leaf source"))?;
        let next = outgoing.remove(index);
        if next[5..9] != previous[5..9]
            || next[4] <= previous[4]
            || updates
                .insert(
                    current.index,
                    MemoryWord {
                        timestamp: next[4],
                        ..current.clone()
                    },
                )
                .is_some()
        {
            return Err(invalid("leaf source changes bytes or repeats a key"));
        }
    }
    if !outgoing.is_empty() {
        return Err(invalid("unpaired leaf source update"));
    }
    memory.extend(updates);
    Ok(())
}

pub fn execute_open(
    program: &Program,
    names: &[String],
    mut job: LeafDecodeJob,
) -> Result<LeafDecodeExecution> {
    if job.from_cached_view {
        job.node.leaf_view_final_timestamp = 1;
    } else if job.node.leaf_view_final_timestamp != 0 {
        return Err(invalid(
            "direct leaf decoding requires a closed metadata85 promise",
        ));
    }
    let parsed = trie_nodes::execute_open(program, names, job.node)?;
    decode_parsed_open(
        program,
        names,
        parsed,
        job.role,
        job.leaf_final_timestamp,
        job.from_cached_view,
    )
}

/// Extend one actual open parser execution, retaining its original85 record,
/// raw histories and frames. No parser request/76 is synthesized or replayed.
/// Future85 stamps must have been promised by that parser:1 for cached mode,
/// zero for direct mode. Actual codec frames are reused at the matching call.
pub fn decode_parsed_open(
    program: &Program,
    names: &[String],
    parsed: trie_nodes::NodeParseExecution,
    role: LeafRole,
    leaf_final_timestamp: u64,
    from_cached_view: bool,
) -> Result<LeafDecodeExecution> {
    parsed.validate(program)?;
    if parsed.report.declarations_closed
        || parsed.report.leaf_view_final.as_ref().map(|r| r.timestamp)
            != Some(u64::from(from_cached_view))
    {
        return Err(invalid(
            "cached leaf requires its actual open metadata85 promise",
        ));
    }
    let node = parsed.report;
    let summary = &node.summary;
    if summary.len() != 19
        || summary[7] != 3
        || !node.cache_initial.is_empty()
        || !node.cache_final.is_empty()
    {
        return Err(invalid("leaf decoding requires parsed leaf summary"));
    }
    let account = matches!(role, LeafRole::Account);
    let literal = summary[6] == 1;
    if summary[6] > 1 || (account && literal) {
        return Err(invalid("unsupported leaf source/role"));
    }
    let initial_view = node
        .leaf_view_initial
        .as_ref()
        .ok_or_else(|| invalid("parsed leaf has no initial metadata85"))?;
    let final_view = node
        .leaf_view_final
        .as_ref()
        .ok_or_else(|| invalid("parsed leaf has no final metadata85"))?;
    let mut frames = parsed.frames;
    let materialization_request = if from_cached_view {
        let mut request = summary.clone();
        request[0] = 86;
        request.push(role.id());
        Some(request)
    } else {
        if initial_view.to_tuple() != final_view.to_tuple() {
            return Err(invalid("direct leaf metadata85 does not close at zero"));
        }
        None
    };
    let offset = summary[13];
    let length = summary[14];
    if !(1..=if account { 110 } else { 33 }).contains(&length) {
        return Err(invalid("leaf value length outside role bound"));
    }
    let count = if literal {
        0
    } else if account {
        5
    } else {
        2
    };
    let mut memory: BTreeMap<_, _> = node
        .final_memory
        .into_iter()
        .map(|word| (word.index, word))
        .collect();
    let active_count = if literal {
        0
    } else {
        (offset % 32 + length).div_ceil(32) as usize
    };
    let mut words = Vec::new();
    for index in 0..count {
        words.push(if index < active_count {
            memory
                .get(&(offset / 32 + index as u64))
                .ok_or_else(|| invalid("missing active leaf source"))?
                .clone()
        } else {
            MemoryWord {
                namespace: 20,
                owner: summary[3],
                index: offset / 32 + index as u64,
                timestamp: 0,
                value: [0; 4],
            }
        });
    }
    let mut source = Vec::new();
    if literal {
        for limb in &summary[15..19] {
            source.extend(limb.to_le_bytes())
        }
    } else {
        for word in &words {
            for limb in word.value {
                source.extend(limb.to_le_bytes())
            }
        }
    }
    let mut window = vec![0; if account { 112 } else { 40 }];
    let start = if literal {
        offset as usize
    } else {
        (offset % 32) as usize
    };
    let byte_count = if account { 112 } else { 33 };
    for (i, byte) in window.iter_mut().take(byte_count).enumerate() {
        *byte = source.get(start + i).copied().unwrap_or(0)
    }
    let mut arguments = vec![length];
    arguments.extend(
        window
            .chunks(8)
            .map(|lane| u64::from_le_bytes(lane.try_into().unwrap())),
    );
    let decoder = id(
        names,
        if account {
            "trie_account_decode"
        } else {
            "trie_uint256_decode"
        },
    )?;
    let codec = program.run(decoder, &arguments, |_, _, _, _| {
        Err(invalid("unexpected leaf codec advice"))
    })?;
    let mut inputs = summary[1..].to_vec();
    if !literal {
        for word in &words {
            inputs.extend(word.value)
        }
        for word in &words {
            inputs.push(word.timestamp)
        }
    }
    inputs.extend_from_slice(&codec.outputs);
    inputs.push(leaf_final_timestamp);
    inputs.push(u64::from(from_cached_view));
    let name = format!(
        "trie_leaf_decode_{}_{}",
        if account { "account" } else { "storage" },
        if literal {
            "inline".to_owned()
        } else {
            format!("buffer_{}", offset % 32)
        }
    );
    let mut cached = Some(codec);
    let part = program.run_with(id(names, &name)?, &inputs, |_, request, needed, frames| {
        let Request::Call {
            target,
            arguments: actual,
        } = request
        else {
            return Err(invalid("unexpected leaf advice"));
        };
        let call = cached
            .take()
            .ok_or_else(|| invalid("repeated leaf codec call"))?;
        if *target != decoder || *actual != arguments || needed != call.outputs.len() {
            return Err(invalid("leaf cached codec target/arguments/arity mismatch"));
        }
        for (saved, produced) in frames.iter_mut().zip(call.frames) {
            saved.extend(produced)
        }
        Ok(Some(call.outputs))
    })?;
    if cached.is_some() {
        return Err(invalid("unused leaf codec execution"));
    }
    validate::local_frames(&program.source, &part.frames)?;
    let messages = validate::word_messages(&program.source, &part.frames)?;
    if !messages.receives.contains(&initial_view.to_tuple())
        || !messages.sends.contains(&final_view.to_tuple())
        || messages
            .sends
            .iter()
            .any(|tuple| matches!(tuple.first(), Some(76)))
    {
        return Err(invalid("leaf decoder differs from actual metadata85 claim"));
    }
    if let Some(request) = &materialization_request {
        if !messages.receives.contains(request) {
            return Err(invalid("leaf cached request86 does not match summary/role"));
        }
    }
    update_memory(&mut memory, &messages)?;
    let ready = messages
        .sends
        .iter()
        .find(|t| t.len() == 20 && t[0] == 80)
        .ok_or_else(|| invalid("missing leaf ready80"))?
        .clone();
    let mut expected = summary.clone();
    expected[0] = 80;
    expected[5] = summary[5]
        .checked_add(1)
        .ok_or_else(|| invalid("leaf clock wraps"))?;
    expected.push(role.id());
    if ready != expected {
        return Err(invalid("leaf ready changes parsed summary"));
    }
    let initial_tuple = messages
        .sends
        .iter()
        .find(|t| t.len() == 17 && t[0] == 79)
        .ok_or_else(|| invalid("missing leaf initial cache"))?;
    let final_tuple = messages
        .receives
        .iter()
        .find(|t| t.len() == 17 && t[0] == 79)
        .ok_or_else(|| invalid("missing leaf final cache"))?;
    if initial_tuple[1] != summary[3]
        || initial_tuple[2] != 0
        || initial_tuple[3] != role.id()
        || final_tuple[1] != initial_tuple[1]
        || final_tuple[2] != leaf_final_timestamp
        || final_tuple[3..] != initial_tuple[3..]
    {
        return Err(invalid("leaf cache identity/type/value mismatch"));
    }
    let leaf_initial = DecodedLeafRecord {
        view_id: initial_tuple[1],
        timestamp: 0,
        role: role,
        nonce: initial_tuple[4],
        balance_or_storage: initial_tuple[5..9].try_into().unwrap(),
        storage_root: initial_tuple[9..13].try_into().unwrap(),
        code_hash: initial_tuple[13..17].try_into().unwrap(),
    };
    let leaf_final = DecodedLeafRecord {
        timestamp: leaf_final_timestamp,
        ..leaf_initial.clone()
    };
    append(&mut frames, part);
    let component_visits = visits(names, &frames);
    let execution = LeafDecodeExecution {
        frames,
        report: LeafDecodeReport {
            request: node.request,
            parsed_summary: node.summary,
            materialization_request,
            ready,
            allocator_before: node.allocator_before,
            allocator_after: node.allocator_after,
            declaration_demand: node.declaration_demand,
            initial_memory: node.initial_memory,
            final_memory: memory.into_values().collect(),
            leaf_initial,
            leaf_final,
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
    job: LeafDecodeJob,
) -> Result<LeafDecodeExecution> {
    if job.leaf_final_timestamp != 0 || job.node.cache_final_timestamp != 0 {
        return Err(invalid(
            "standalone leaf decoder cannot supply future cache readers",
        ));
    }
    let mut execution = execute_open(program, names, job)?;
    if let Some(demand) = &execution.report.declaration_demand {
        let mut cursor = 0;
        for chunk in execution.report.final_memory.chunks(8) {
            let mut inputs = vec![demand[2], demand[3], cursor, demand[4], u64::MAX];
            for word in chunk {
                inputs.extend([word.index, word.timestamp]);
                inputs.extend(word.value)
            }
            append(
                &mut execution.frames,
                program.run(
                    id(names, &format!("declare_node_{}", chunk.len()))?,
                    &inputs,
                    |_, _, _, _| Err(invalid("unexpected leaf declaration advice")),
                )?,
            );
            cursor = chunk.last().unwrap().index + 1;
        }
        append(
            &mut execution.frames,
            program.run(
                id(names, "declare_anchor_20")?,
                &[demand[2], demand[3], cursor, demand[4], u64::MAX],
                |_, _, _, _| Err(invalid("unexpected leaf anchor advice")),
            )?,
        );
    }
    execution.report.declarations_closed = true;
    execution.report.component_visits = visits(names, &execution.frames);
    execution.validate(program)?;
    Ok(execution)
}
pub fn execute_open_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<LeafDecodeExecution> {
    execute_open(program, names, serde_json::from_str(json)?)
}
pub fn execute_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<LeafDecodeExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
