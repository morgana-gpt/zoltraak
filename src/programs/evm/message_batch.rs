//! Checked aggregation of original message witnesses under one fixed source.
//! Transaction ordering, prepayment/fees and native recovery remain outer
//! verifier obligations; equality of adjacent message roots is NOT assumed.
use super::message_witness::{self, MessageClaim, MessageWitnessReport};
use crate::dsl::Program;
use crate::{Error, ErrorPath, ErrorType, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub type MessageFrames = Vec<Vec<Vec<u64>>>;

fn invalid(reason: impl Into<String>) -> Error {
    Error::new(
        ErrorPath::ComponentCheck,
        ErrorType::ProofRejected,
        reason.into(),
    )
}

/// The order of `claims` is the transaction order supplied and authenticated
/// by the outer verifier. This function authenticates neither transactions
/// nor intermediate preparation/fee transitions.
pub fn boundaries_many(claims: &[MessageClaim]) -> Result<(Vec<Vec<u64>>, Vec<Vec<u64>>)> {
    let first = claims
        .first()
        .ok_or_else(|| invalid("empty message batch"))?;
    let last = claims
        .last()
        .ok_or_else(|| invalid("empty message batch"))?;
    let mut runs = BTreeSet::new();
    let mut generations = BTreeSet::new();
    let mut input_owners = BTreeSet::new();
    let mut initial = Vec::new();
    let mut final_rows = Vec::new();
    let mut next_owner = first.initial_next_owner;
    for claim in claims {
        if !runs.insert(claim.admission.run) || !generations.insert(claim.admission.generation) {
            return Err(invalid("message batch repeats a run or generation"));
        }
        if claim.initial_next_owner != next_owner
            || next_owner == 0
            || claim.final_next_owner <= next_owner
        {
            return Err(invalid(
                "message batch allocator stream is not continuous and increasing",
            ));
        }
        next_owner = claim.final_next_owner;
        if !claim.admission.input.bytes.is_empty() {
            let owner = claim.admission.input.owner;
            if !input_owners.insert(owner)
                || (first.initial_next_owner..last.final_next_owner).contains(&owner)
            {
                return Err(invalid(
                    "message batch input provider repeats or overlaps allocated owners",
                ));
            }
        }
        let mut incoming = claim.initial_boundary()?;
        let mut outgoing = claim.final_boundary()?;
        // These endpoints are constructed by MessageClaim, not arbitrary
        // supplied packets. Internal equal endpoints close on the original bus.
        if incoming.pop() != Some(vec![27, claim.initial_next_owner])
            || outgoing.pop() != Some(vec![27, claim.final_next_owner])
        {
            return Err(invalid("message batch allocator boundary shape"));
        }
        initial.extend(incoming);
        final_rows.extend(outgoing);
    }
    initial.push(vec![27, first.initial_next_owner]);
    final_rows.push(vec![27, last.final_next_owner]);
    Ok((initial, final_rows))
}

/// Checked addition, before the backend rounds aggregate visits into packs.
pub fn sum_counts(counts: &[Vec<u32>], components: usize) -> Result<Vec<u32>> {
    let mut total = vec![0u32; components];
    for row in counts {
        if row.len() != components {
            return Err(invalid("message batch source count vector width"));
        }
        for (sum, &count) in total.iter_mut().zip(row) {
            *sum = sum
                .checked_add(count)
                .ok_or_else(|| invalid("message batch source visit count overflow"))?;
        }
    }
    Ok(total)
}

pub fn counts_by_message(frames: &[MessageFrames], components: usize) -> Result<Vec<Vec<u32>>> {
    frames
        .iter()
        .map(|message| {
            if message.len() != components {
                return Err(invalid("message batch source frame table width"));
            }
            message
                .iter()
                .map(|visits| {
                    u32::try_from(visits.len())
                        .map_err(|_| invalid("message batch source visit count overflow"))
                })
                .collect()
        })
        .collect()
}

/// Move each original word exactly once; no regenerated advice or reordered
/// physical components. Instance order is message order within each component.
pub fn concatenate_frames(frames: Vec<MessageFrames>, components: usize) -> Result<MessageFrames> {
    let counts = counts_by_message(&frames, components)?;
    let _ = sum_counts(&counts, components)?;
    let mut combined = vec![vec![]; components];
    for message in frames {
        for (destination, mut visits) in combined.iter_mut().zip(message) {
            destination.append(&mut visits);
        }
    }
    Ok(combined)
}

#[derive(Serialize)]
pub struct MessageBatchReport {
    pub runs: Vec<u64>,
    pub component_counts: Vec<u32>,
    pub initial_boundary: Vec<Vec<u64>>,
    pub final_boundary: Vec<Vec<u64>>,
    pub messages: Vec<MessageWitnessReport>,
    /// Transport/local validation does NOT check these recovery predicates.
    pub pending_native_checks: usize,
}

impl MessageBatchReport {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

fn accumulate(
    balance: &mut BTreeMap<Vec<u64>, i64>,
    rows: &[Vec<u64>],
    width: usize,
    delta: i64,
) -> Result<()> {
    for row in rows {
        let mut padded = row.clone();
        padded.resize(width, 0);
        let value = balance.entry(padded).or_default();
        *value = value
            .checked_add(delta)
            .ok_or_else(|| invalid("message batch multiset count overflow"))?;
    }
    Ok(())
}

/// Validate every original local relation and per-message closure, then the
/// full aggregate multiset with only the block allocator endpoints external.
/// No native cryptography, transaction admission or fee transition is inferred.
pub fn validate_many(
    program: &Program,
    names: &[String],
    claims: &[MessageClaim],
    frames: &[MessageFrames],
) -> Result<MessageBatchReport> {
    if claims.len() != frames.len() {
        return Err(invalid("message batch claim/frame count"));
    }
    let (initial_boundary, final_boundary) = boundaries_many(claims)?;
    let components = program.source.components.len();
    let component_counts = sum_counts(&counts_by_message(frames, components)?, components)?;
    let width = program
        .source
        .components
        .iter()
        .flat_map(|component| component.left.iter().chain(&component.right))
        .map(Vec::len)
        .chain(initial_boundary.iter().chain(&final_boundary).map(Vec::len))
        .max()
        .unwrap_or(0);
    let mut balance = BTreeMap::new();
    accumulate(&mut balance, &initial_boundary, width, 1)?;
    accumulate(&mut balance, &final_boundary, width, -1)?;
    let mut messages = Vec::with_capacity(claims.len());
    let mut pending_native_checks = 0usize;
    for (claim, source_frames) in claims.iter().zip(frames) {
        let (report, words) =
            message_witness::validate_with_messages(program, names, claim, source_frames)?;
        accumulate(&mut balance, &words.sends, width, 1)?;
        accumulate(&mut balance, &words.receives, width, -1)?;
        pending_native_checks = pending_native_checks
            .checked_add(report.pending_native_checks)
            .ok_or_else(|| invalid("message batch native receipt count overflow"))?;
        messages.push(report);
    }
    if balance.values().any(|&count| count != 0) {
        return Err(invalid(
            "complete aggregate message public/permutation boundary does not close",
        ));
    }
    Ok(MessageBatchReport {
        runs: claims.iter().map(|claim| claim.admission.run).collect(),
        component_counts,
        initial_boundary,
        final_boundary,
        messages,
        pending_native_checks,
    })
}
