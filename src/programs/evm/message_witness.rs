//! Check a complete admitted-message witness at its literal public boundary.
//! Resource coordinators produce the frames; this check admits no private
//! protocol packet or unfinished memory/KV endpoint as an external assumption.
use super::admitted_message::{self, AdmittedMessage};
use super::native_receipt::{NativeReceiptV1, NativeReceiptV2};
use super::root_public::PublicClaims;
use crate::description::Relation;
use crate::dsl::Program;
use crate::{Error, ErrorPath, ErrorType, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MessageClaim {
    pub admission: AdmittedMessage,
    pub old_root: [u64; 4],
    pub new_root: [u64; 4],
    pub initial_next_owner: u64,
    pub final_next_owner: u64,
    pub expected: PublicClaims,
    /// Public obligations; the composed outer verifier must check recovery.
    /// Empty keeps existing JSON recipes and their boundary rows unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native_receipts: Vec<NativeReceiptV1>,
    /// Variable native I/O, still conditional on the independent library check.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native_receipts_v2: Vec<NativeReceiptV2>,
}

impl MessageClaim {
    pub fn initial_boundary(&self) -> Result<Vec<Vec<u64>>> {
        self.expected.check()?;
        let mut boundary = admitted_message::normalize(&self.admission)?.input_boundary();
        let mut roots = vec![100, self.admission.run, self.admission.generation];
        roots.extend(self.old_root);
        roots.extend(self.new_root);
        boundary.push(roots);
        boundary.push(vec![27, self.initial_next_owner]);
        Ok(boundary)
    }

    pub fn final_boundary(&self) -> Result<Vec<Vec<u64>>> {
        self.expected.check()?;
        self.check_native_receipts()?;
        let mut boundary = vec![self.expected.summary.to_tuple(self.admission.run)];
        boundary.extend(
            self.expected
                .events
                .iter()
                .map(|event| event.to_tuple(self.admission.run)),
        );
        boundary.extend(self.native_receipts.iter().map(NativeReceiptV1::to_tuple));
        for receipt in &self.native_receipts_v2 {
            boundary.extend(receipt.to_tuples()?);
        }
        boundary.push(vec![27, self.final_next_owner]);
        Ok(boundary)
    }

    /// Shape/ownership only. No native cryptographic result is authenticated
    /// until the independent outer verifier checks every listed raw receipt.
    pub fn check_native_receipts(&self) -> Result<()> {
        let mut identities = BTreeSet::new();
        for receipt in &self.native_receipts {
            receipt.check_shape()?;
            if receipt.run != self.admission.run
                || receipt.start_clock < self.admission.initial_clock
                || receipt.child < self.initial_next_owner
                || receipt.child >= self.final_next_owner
                || !identities.insert((receipt.run, receipt.child, receipt.start_clock))
            {
                return Err(invalid("native receipt run/owner/clock/duplicate identity"));
            }
        }
        for receipt in &self.native_receipts_v2 {
            receipt.check_shape()?;
            if receipt.run != self.admission.run
                || receipt.start_clock < self.admission.initial_clock
                || receipt.child < self.initial_next_owner
                || receipt.child >= self.final_next_owner
                || !identities.insert((receipt.run, receipt.child, receipt.start_clock))
            {
                return Err(invalid(
                    "native V2 receipt run/owner/clock/duplicate identity",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MessageWitness {
    pub claim: MessageClaim,
    /// One frame vector per physical component, in the compiled table's order.
    pub frames: Vec<Vec<Vec<u64>>>,
}

#[derive(Serialize)]
pub struct MessageWitnessReport {
    pub run: u64,
    pub initial_boundary: Vec<Vec<u64>>,
    pub final_boundary: Vec<Vec<u64>>,
    pub component_visits: BTreeMap<String, usize>,
    pub total_visits: usize,
    pub witness_words: usize,
    /// Explicit words on both port sides, before backend zero-padding.
    pub port_words: usize,
    pub boolean_rows: usize,
    pub boolean_terms: usize,
    pub native_rows: usize,
    pub keccak_permutations: usize,
    pub wide_integer_products: usize,
    /// These are NOT checked by local R1CS/resource validation.
    #[serde(skip_serializing_if = "is_zero")]
    pub pending_native_checks: usize,
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

fn invalid(reason: impl Into<String>) -> Error {
    Error::new(
        ErrorPath::ComponentCheck,
        ErrorType::ProofRejected,
        reason.into(),
    )
}

/// Validate against the supplied compiled component library. This does not
/// certify that an arbitrary replacement program implements EVM semantics.
pub fn validate(
    program: &Program,
    names: &[String],
    claim: &MessageClaim,
    frames: &[Vec<Vec<u64>>],
) -> Result<MessageWitnessReport> {
    Ok(validate_with_messages(program, names, claim, frames)?.0)
}

pub(crate) fn validate_with_messages(
    program: &Program,
    names: &[String],
    claim: &MessageClaim,
    frames: &[Vec<Vec<u64>>],
) -> Result<(MessageWitnessReport, super::validate::WordMessages)> {
    if names.len() != program.source.components.len()
        || names.iter().collect::<BTreeSet<_>>().len() != names.len()
    {
        return Err(invalid(
            "message component names do not match the compiled table",
        ));
    }
    let initial_boundary = claim.initial_boundary()?;
    let final_boundary = claim.final_boundary()?;
    super::validate::local_frames(&program.source, frames)?;
    let messages = super::validate::word_messages(&program.source, frames)?;
    let tuple_width = program
        .source
        .components
        .iter()
        .flat_map(|component| component.left.iter().chain(&component.right))
        .map(Vec::len)
        .chain(initial_boundary.iter().chain(&final_boundary).map(Vec::len))
        .max()
        .unwrap_or(0);
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    for (tuples, delta) in [
        (messages.sends.as_slice(), 1),
        (messages.receives.as_slice(), -1),
        (initial_boundary.as_slice(), 1),
        (final_boundary.as_slice(), -1),
    ] {
        for tuple in tuples {
            let mut padded = tuple.clone();
            padded.resize(tuple_width, 0);
            *balance.entry(padded).or_default() += delta;
        }
    }
    if balance.values().any(|&count| count != 0) {
        let residual: Vec<_> = balance
            .iter()
            .filter(|(_, count)| **count != 0)
            .take(4)
            .map(|(tuple, count)| {
                let end = tuple.iter().rposition(|&v| v != 0).map_or(0, |i| i + 1);
                (&tuple[..end], count)
            })
            .collect();
        return Err(invalid(format!(
            "complete message public/permutation boundary does not close; first residuals: {residual:?}"
        )));
    }
    let mut report = MessageWitnessReport {
        run: claim.admission.run,
        initial_boundary,
        final_boundary,
        component_visits: BTreeMap::new(),
        total_visits: 0,
        witness_words: 0,
        port_words: 0,
        boolean_rows: 0,
        boolean_terms: 0,
        native_rows: 0,
        keccak_permutations: 0,
        wide_integer_products: 0,
        pending_native_checks: claim
            .native_receipts
            .len()
            .checked_add(claim.native_receipts_v2.len())
            .ok_or_else(|| invalid("native receipt count overflow"))?,
    };
    for ((name, component), instances) in names.iter().zip(&program.source.components).zip(frames) {
        let visits = instances.len();
        if visits == 0 {
            continue;
        }
        report.component_visits.insert(name.clone(), visits);
        report.total_visits += visits;
        report.witness_words += component.witness_words as usize * visits;
        report.port_words += component
            .left
            .iter()
            .chain(&component.right)
            .map(Vec::len)
            .sum::<usize>()
            * visits;
        let constraints = match &component.relation {
            Relation::R1cs { constraints } => Some(constraints),
            Relation::MixedR1cs {
                constraints, rows, ..
            } => {
                report.native_rows += rows.len() * visits;
                Some(constraints)
            }
            Relation::FieldR1cs { rows } => {
                report.native_rows += rows.len() * visits;
                None
            }
            Relation::Mul256 => {
                report.wide_integer_products += visits;
                None
            }
            Relation::Keccak => {
                report.keccak_permutations += visits;
                None
            }
        };
        if let Some(constraints) = constraints {
            report.boolean_rows += constraints.left.len() * visits;
            report.boolean_terms += constraints
                .left
                .iter()
                .chain(&constraints.right)
                .chain(&constraints.add)
                .map(|form| form.terms.len() + usize::from(form.constant))
                .sum::<usize>()
                * visits;
        }
    }
    Ok((report, messages))
}

pub fn validate_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<MessageWitnessReport> {
    let witness: MessageWitness = serde_json::from_str(json)?;
    validate(program, names, &witness.claim, &witness.frames)
}

impl MessageWitnessReport {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}
