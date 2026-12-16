//! Check two authenticated branch views, preserving every unselected frontier.
//! The host supplies a route; matrices and the complete padded permutation
//! boundary link both parsers, both openings, all reference reads and children.
use super::trie_shared::{
    SharedBranchChild, TrieWorkRole, append_digit, inline_payload, message, raw_record,
    reference_cursor, run,
};
use super::{trie_nodes, validate};
use crate::dsl::Program;
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairedBranchJob {
    pub old_node: trie_nodes::NodeParseJob,
    pub new_source: trie_nodes::NodeParseSource,
    pub new_ticket: u64,
    pub role: TrieWorkRole,
    pub owner: [u64; 3],
    pub generation: u64,
    pub depth: u8,
    pub prefix: [u64; 4],
    pub key_count: u32,
    pub first_suffix: [u64; 4],
    pub last_suffix: [u64; 4],
    #[serde(default)]
    pub old_requirement: u8,
    #[serde(default)]
    pub new_requirement: u8,
    pub children: Vec<SharedBranchChild>,
}

#[derive(Serialize)]
pub struct PairedBranchReport {
    pub work: Vec<u64>,
    pub children: Vec<Vec<u64>>,
    pub old_node: trie_nodes::NodeParseReport,
    pub new_node: trie_nodes::NodeParseReport,
    pub component_visits: BTreeMap<String, usize>,
}
pub struct PairedBranchExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: PairedBranchReport,
}
fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}
fn source_cursor(source: &trie_nodes::NodeParseSource, requirement: u8) -> Result<Vec<u64>> {
    let cursor = match source {
        trie_nodes::NodeParseSource::Hash {
            expected_digest, ..
        } => {
            let mut cursor = vec![1, 0, 0, u64::from(requirement)];
            cursor.extend(expected_digest);
            cursor
        }
        trie_nodes::NodeParseSource::Inline { bytes } => {
            let mut cursor = vec![2, 0, bytes.len() as u64, u64::from(requirement)];
            cursor.extend(inline_payload(bytes)?);
            cursor
        }
    };
    Ok(cursor)
}
fn open_arguments(context: &[u64], opposite: &[u64], summary: &[u64], requirement: u8) -> Vec<u64> {
    let mut arguments = context.to_vec();
    arguments.extend(opposite);
    arguments.extend([
        summary[2], summary[3], summary[4], summary[5], summary[7], summary[8],
    ]);
    arguments.extend(&summary[9..19]);
    arguments.push(u64::from(requirement));
    arguments
}
fn reference(
    report: &trie_nodes::NodeParseReport,
    digit: u8,
) -> Result<&trie_nodes::ReferenceHistoryRecord> {
    report
        .cache_initial
        .iter()
        .find(|record| record.field_index == u64::from(digit))
        .ok_or_else(|| invalid("paired branch has no field reference"))
}
fn reference_arguments(reference: &trie_nodes::ReferenceHistoryRecord) -> Vec<u64> {
    let mut fields = vec![reference.reference_kind, reference.inline_size];
    fields.extend(reference.payload);
    fields
}

impl PairedBranchReport {
    pub fn initial_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = vec![self.work.clone(), self.old_node.allocator_before.clone()];
        boundary.extend(self.old_node.initial_memory.iter().map(raw_record));
        boundary.extend(self.new_node.initial_memory.iter().map(raw_record));
        boundary
    }
    pub fn final_boundary(&self) -> Vec<Vec<u64>> {
        let mut boundary = self.children.clone();
        boundary.push(self.new_node.allocator_after.clone());
        for node in [&self.old_node, &self.new_node] {
            if let Some(demand) = &node.declaration_demand {
                boundary.push(demand.clone());
            }
            boundary.extend(node.final_memory.iter().map(raw_record));
        }
        boundary
    }
}
impl PairedBranchExecution {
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
                    return Err(invalid("paired branch boundary width"));
                }
                tuple.resize(width, 0);
                *balance.entry(tuple).or_default() += sign;
            }
        }
        if balance.values().any(|&count| count != 0) {
            return Err(invalid(
                "paired branch parser/open/frontier/child boundary does not close",
            ));
        }
        Ok(())
    }
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}

/// Discharge every one of the sixteen branch fields. Selected fields emit
/// child work; unselected fields must match byte-for-byte through their
/// actual readonly histories. Both source buffers remain open.
pub fn execute_open(
    program: &Program,
    names: &[String],
    mut job: PairedBranchJob,
) -> Result<PairedBranchExecution> {
    if job.old_node.cache_final_timestamp != 0
        || !job.old_node.cache_final_timestamps.is_empty()
        || job.old_node.leaf_view_final_timestamp != 0
    {
        return Err(invalid("paired branch owns its reference closing stamps"));
    }
    if job.owner[2] > u64::from(u32::MAX) {
        return Err(invalid("paired storage owner is not160 bits"));
    }
    let mut selected = BTreeMap::new();
    for child in &job.children {
        if child.digit >= 16 || selected.insert(child.digit, child).is_some() {
            return Err(invalid("paired branch child digits must be unique nibbles"));
        }
    }
    let old_buffer = matches!(
        &job.old_node.source,
        trie_nodes::NodeParseSource::Hash { .. }
    );
    let new_buffer = matches!(&job.new_source, trie_nodes::NodeParseSource::Hash { .. });
    let old_cursor = source_cursor(&job.old_node.source, job.old_requirement)?;
    let new_cursor = source_cursor(&job.new_source, job.new_requirement)?;
    let mut context = vec![job.old_node.run, job.role.id()];
    context.extend(job.owner);
    context.extend([job.generation, u64::from(job.depth)]);
    context.extend(job.prefix);
    context.push(u64::from(job.key_count));
    context.extend(job.first_suffix);
    context.extend(job.last_suffix);
    let mut work = vec![81];
    work.extend(&context);
    work.extend(&old_cursor);
    work.extend(&new_cursor);
    job.old_node.cache_final_timestamp = 1;
    let old = trie_nodes::execute_open(program, names, job.old_node)?;
    let new_job = trie_nodes::NodeParseJob {
        run: context[0],
        ticket: job.new_ticket,
        next_owner: old.report.allocator_after[1],
        source: job.new_source,
        cache_final_timestamp: 1,
        cache_final_timestamps: vec![],
        leaf_view_final_timestamp: 0,
    };
    let new = trie_nodes::execute_open(program, names, new_job)?;
    if old.report.summary[7] != 1 || new.report.summary[7] != 1 {
        return Err(invalid("paired branch route requires two parsed branches"));
    }
    let mut frames = old.frames;
    for (saved, additional) in frames.iter_mut().zip(new.frames) {
        saved.extend(additional);
    }
    let opened_old = run(
        program,
        names,
        &mut frames,
        if old_buffer {
            "trie_side_open_old_hash"
        } else {
            "trie_side_open_old_inline"
        },
        &open_arguments(
            &context,
            &new_cursor,
            &old.report.summary,
            job.old_requirement,
        ),
    )?;
    let halfway = message(&opened_old.sends, 81)?;
    let opened_new = run(
        program,
        names,
        &mut frames,
        if new_buffer {
            "trie_side_open_new_hash"
        } else {
            "trie_side_open_new_inline"
        },
        &open_arguments(
            &context,
            &halfway[21..29],
            &new.report.summary,
            job.new_requirement,
        ),
    )?;
    let normalized = message(&opened_new.sends, 81)?;
    let mut arguments = context.clone();
    arguments.extend([normalized[22], normalized[30]]);
    let begin = run(
        program,
        names,
        &mut frames,
        "trie_branch_pair_begin",
        &arguments,
    )?;
    let mut cursor = message(&begin.sends, 83)?;
    let mut children = Vec::new();
    let selected_digits: Vec<_> = selected.keys().copied().collect();
    for digit in 0..16 {
        let old_ref = reference(&old.report, digit)?;
        let new_ref = reference(&new.report, digit)?;
        let mut arguments = cursor[1..25].to_vec();
        let step = if let Some(child) = selected.get(&digit) {
            arguments.push(u64::from(child.key_count));
            arguments.extend(child.first_suffix);
            arguments.extend(child.last_suffix);
            arguments.extend(reference_arguments(old_ref));
            arguments.extend(reference_arguments(new_ref));
            let suffix = match (
                selected_digits.first() == Some(&digit),
                selected_digits.last() == Some(&digit),
            ) {
                (true, true) => "only",
                (true, false) => "first",
                (false, true) => "last",
                (false, false) => "middle",
            };
            let step = run(
                program,
                names,
                &mut frames,
                &format!("trie_branch_pair_child_{suffix}"),
                &arguments,
            )?;
            let mut expected = vec![81];
            expected.extend(&context[..6]);
            expected.push(u64::from(job.depth) + 1);
            expected.extend(append_digit(job.prefix, digit));
            expected.push(u64::from(child.key_count));
            expected.extend(child.first_suffix);
            expected.extend(child.last_suffix);
            expected.extend(reference_cursor(old_ref));
            expected.extend(reference_cursor(new_ref));
            if message(&step.sends, 81)? != expected {
                return Err(invalid("paired branch emitted different child work"));
            }
            children.push(expected);
            step
        } else {
            // Supply the old reference only. Actual new-view history must
            // match it in the permutation equation; no host equality oracle.
            arguments.extend(reference_arguments(old_ref));
            run(
                program,
                names,
                &mut frames,
                "trie_branch_pair_skip",
                &arguments,
            )?
        };
        cursor = message(&step.sends, 83)?;
    }
    run(
        program,
        names,
        &mut frames,
        "trie_branch_pair_finish",
        &cursor[1..23],
    )?;
    let component_visits = names
        .iter()
        .zip(&frames)
        .filter(|(_, visits)| !visits.is_empty())
        .map(|(name, visits)| (name.clone(), visits.len()))
        .collect();
    let execution = PairedBranchExecution {
        frames,
        report: PairedBranchReport {
            work,
            children,
            old_node: old.report,
            new_node: new.report,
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
) -> Result<PairedBranchExecution> {
    execute_open(program, names, serde_json::from_str(json)?)
}
