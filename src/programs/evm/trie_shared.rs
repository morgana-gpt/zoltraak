//! Open one shared authenticated branch and split only its selected digits.
//! Routing choices are witnesses: local matrices and the complete permutation
//! boundary check the parser, cursor, reference history and child-work links.
use super::{copy::MemoryWord, trie_nodes, validate};
use crate::dsl::{Execution, Program};
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrieWorkRole {
    StorageCommit,
    Account,
    StorageDiscard,
}
impl TrieWorkRole {
    pub(crate) fn id(self) -> u64 {
        match self {
            Self::StorageCommit => 0,
            Self::Account => 1,
            Self::StorageDiscard => 2,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedBranchChild {
    pub digit: u8,
    pub key_count: u32,
    pub first_suffix: [u64; 4],
    pub last_suffix: [u64; 4],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedBranchJob {
    pub node: trie_nodes::NodeParseJob,
    pub role: TrieWorkRole,
    pub owner: [u64; 3],
    pub generation: u64,
    pub depth: u8,
    pub prefix: [u64; 4],
    pub key_count: u32,
    pub first_suffix: [u64; 4],
    pub last_suffix: [u64; 4],
    /// Each hash reference may independently be a root reference. Inline
    /// references have no root bit. Either expected-branch bit is honored.
    #[serde(default)]
    pub old_requirement: u8,
    #[serde(default)]
    pub new_requirement: u8,
    pub children: Vec<SharedBranchChild>,
}

#[derive(Serialize)]
pub struct SharedBranchReport {
    pub work: Vec<u64>,
    pub children: Vec<Vec<u64>>,
    pub node: trie_nodes::NodeParseReport,
    pub component_visits: BTreeMap<String, usize>,
}

pub struct SharedBranchExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: SharedBranchReport,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}
pub(crate) fn raw_record(word: &MemoryWord) -> Vec<u64> {
    let mut tuple = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    tuple.extend(word.value);
    tuple
}
fn append(frames: &mut [Vec<Vec<u64>>], produced: Execution) {
    for (saved, part) in frames.iter_mut().zip(produced.frames) {
        saved.extend(part);
    }
}
pub(crate) fn run(
    program: &Program,
    names: &[String],
    frames: &mut [Vec<Vec<u64>>],
    name: &str,
    arguments: &[u64],
) -> Result<validate::WordMessages> {
    let id = names
        .iter()
        .position(|candidate| candidate == name)
        .ok_or_else(|| invalid("missing shared-trie component"))?;
    let produced = program.run(id as u32, arguments, |_, site, context, count| {
        super::integers::witness_advice(site, context, count)
    })?;
    validate::local_frames(&program.source, &produced.frames)?;
    let messages = validate::word_messages(&program.source, &produced.frames)?;
    append(frames, produced);
    Ok(messages)
}
pub(crate) fn message(messages: &[Vec<u64>], flag: u64) -> Result<Vec<u64>> {
    let mut matches = messages.iter().filter(|tuple| tuple.first() == Some(&flag));
    let tuple = matches
        .next()
        .ok_or_else(|| invalid("missing shared-trie message"))?;
    if matches.next().is_some() {
        return Err(invalid("multiple shared-trie messages"));
    }
    Ok(tuple.clone())
}
pub(crate) fn inline_payload(bytes: &[u8]) -> Result<[u64; 4]> {
    if bytes.is_empty() || bytes.len() >= 32 {
        return Err(invalid("shared inline node size"));
    }
    let mut padded = [0; 32];
    padded[..bytes.len()].copy_from_slice(bytes);
    Ok(std::array::from_fn(|limb| {
        let start = 24 - 8 * limb;
        u64::from_be_bytes(padded[start..start + 8].try_into().unwrap())
    }))
}
pub(crate) fn reference_cursor(reference: &trie_nodes::ReferenceHistoryRecord) -> Vec<u64> {
    let mut cursor = vec![reference.reference_kind, 0, reference.inline_size, 0];
    cursor.extend(reference.payload);
    cursor
}
pub(crate) fn append_digit(prefix: [u64; 4], digit: u8) -> [u64; 4] {
    std::array::from_fn(|limb| {
        (prefix[limb] << 4)
            | if limb == 0 {
                u64::from(digit)
            } else {
                prefix[limb - 1] >> 60
            }
    })
}

impl SharedBranchReport {
    pub fn initial_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = vec![self.work.clone(), self.node.allocator_before.clone()];
        boundary.extend(self.node.initial_memory.iter().map(raw_record));
        boundary
    }
    pub fn final_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = self.children.clone();
        boundary.push(self.node.allocator_after.clone());
        if let Some(demand) = &self.node.declaration_demand {
            boundary.push(demand.clone());
        }
        boundary.extend(self.node.final_memory.iter().map(raw_record));
        boundary
    }
}
impl SharedBranchExecution {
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
        let mut balance = BTreeMap::<Vec<u64>, i64>::new();
        for (tuples, sign) in [
            (messages.sends, 1),
            (messages.receives, -1),
            (self.report.initial_boundary(), 1),
            (self.report.final_boundary(), -1),
        ] {
            for mut tuple in tuples {
                if tuple.len() > width {
                    return Err(invalid("shared-trie boundary width"));
                }
                tuple.resize(width, 0);
                *balance.entry(tuple).or_default() += sign;
            }
        }
        if balance.values().any(|&count| count != 0) {
            return Err(invalid(
                "shared-trie parser/cursor/child boundary does not close",
            ));
        }
        Ok(())
    }
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}

/// Children remain explicit outgoing work. Raw immutable-node histories also
/// remain open so later traversal stages can share the authenticated buffer.
/// This is a branch stage, not a complete account/storage-root authenticator.
pub fn execute_open(
    program: &Program,
    names: &[String],
    mut job: SharedBranchJob,
) -> Result<SharedBranchExecution> {
    if job.children.is_empty() || job.children.len() > 16 {
        return Err(invalid("shared branch needs 1…16 selected children"));
    }
    if job.node.cache_final_timestamp != 0
        || !job.node.cache_final_timestamps.is_empty()
        || job.node.leaf_view_final_timestamp != 0
    {
        return Err(invalid(
            "shared branch owns its parser cache closing stamps",
        ));
    }
    if job.owner[2] > u64::from(u32::MAX) {
        return Err(invalid("shared storage owner is not160 bits"));
    }
    job.node.cache_final_timestamps = vec![0; 16];
    for child in &job.children {
        let closing = job
            .node
            .cache_final_timestamps
            .get_mut(usize::from(child.digit))
            .ok_or_else(|| invalid("shared branch digit is not a nibble"))?;
        *closing = 1;
    }
    let (buffer, reference_kind, inline_size, payload) = match &job.node.source {
        trie_nodes::NodeParseSource::Hash {
            expected_digest, ..
        } => (true, 1, 0, *expected_digest),
        trie_nodes::NodeParseSource::Inline { bytes } => {
            (false, 2, bytes.len() as u64, inline_payload(bytes)?)
        }
    };
    let mut context = vec![job.node.run, job.role.id()];
    context.extend(job.owner);
    context.extend([job.generation, u64::from(job.depth)]);
    context.extend(job.prefix);
    context.push(u64::from(job.key_count));
    context.extend(job.first_suffix);
    context.extend(job.last_suffix);
    let mut work = vec![81];
    work.extend(&context);
    for requirement in [job.old_requirement, job.new_requirement] {
        work.extend([reference_kind, 0, inline_size, u64::from(requirement)]);
        work.extend(payload);
    }
    let parsed = trie_nodes::execute_open(program, names, job.node)?;
    if parsed.report.summary[7] != 1 {
        return Err(invalid("shared branch route requires a parsed branch"));
    }
    let summary = &parsed.report.summary;
    let mut arguments = context.clone();
    arguments.extend([
        summary[2], summary[3], summary[4], summary[5], summary[7], summary[8],
    ]);
    arguments.extend(&summary[9..19]);
    arguments.extend([
        u64::from(job.old_requirement),
        u64::from(job.new_requirement),
    ]);
    let mut frames = parsed.frames;
    let opened = run(
        program,
        names,
        &mut frames,
        if buffer {
            "trie_shared_open_hash"
        } else {
            "trie_shared_open_inline"
        },
        &arguments,
    )?;
    let normalized = message(&opened.sends, 81)?;
    let mut arguments = normalized[1..21].to_vec();
    arguments.push(normalized[22]);
    let begin = run(
        program,
        names,
        &mut frames,
        "trie_shared_branch_begin",
        &arguments,
    )?;
    let mut cursor = message(&begin.sends, 82)?;
    let mut children = Vec::new();
    let child_prefix = append_digit(job.prefix, 0);
    for (index, child) in job.children.iter().enumerate() {
        let reference = parsed
            .report
            .cache_initial
            .iter()
            .find(|record| record.field_index == u64::from(child.digit))
            .ok_or_else(|| invalid("shared branch has no selected reference"))?;
        let mut arguments = cursor[1..24].to_vec();
        arguments.extend([u64::from(child.digit), u64::from(child.key_count)]);
        arguments.extend(child.first_suffix);
        arguments.extend(child.last_suffix);
        arguments.extend([reference.reference_kind, reference.inline_size]);
        arguments.extend(reference.payload);
        let suffix = match (index == 0, index + 1 == job.children.len()) {
            (true, true) => "only",
            (true, false) => "first",
            (false, true) => "last",
            (false, false) => "middle",
        };
        let step = run(
            program,
            names,
            &mut frames,
            &format!("trie_shared_branch_child_{suffix}"),
            &arguments,
        )?;
        cursor = message(&step.sends, 82)?;
        let mut child_context = context[..6].to_vec();
        child_context.push(u64::from(job.depth) + 1);
        let mut prefix = child_prefix;
        prefix[0] |= u64::from(child.digit);
        child_context.extend(prefix);
        child_context.push(u64::from(child.key_count));
        child_context.extend(child.first_suffix);
        child_context.extend(child.last_suffix);
        let mut expected = vec![81];
        expected.extend(child_context);
        let child_cursor = reference_cursor(reference);
        expected.extend(&child_cursor);
        expected.extend(&child_cursor);
        if message(&step.sends, 81)? != expected {
            return Err(invalid("shared branch emitted a different child work item"));
        }
        children.push(expected);
    }
    run(
        program,
        names,
        &mut frames,
        "trie_shared_branch_finish",
        &cursor[1..23],
    )?;
    let component_visits = names
        .iter()
        .zip(&frames)
        .filter(|(_, visits)| !visits.is_empty())
        .map(|(name, visits)| (name.clone(), visits.len()))
        .collect();
    let execution = SharedBranchExecution {
        frames,
        report: SharedBranchReport {
            work,
            children,
            node: parsed.report,
            component_visits,
        },
    };
    execution.validate(program)?;
    Ok(execution)
}

pub fn execute_open_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<SharedBranchExecution> {
    execute_open(program, names, serde_json::from_str(json)?)
}
