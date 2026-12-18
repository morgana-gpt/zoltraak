//! Addition with derived carries and a raw-word opening boundary.
//!
//! The local RS64 product operates on transformed bit words, but its closing
//! normalization authenticates the original three to five ports. Shifts and
//! masks in the derived product never pass unchecked through the K-linear matrix.
//!
//! Each dense batch has one public boundary layout. A program may gather its
//! first, interior and final limbs into four fixed forms according to whether
//! the initial and outgoing carry boundaries are bound. Carry values are raw
//! word ports, not public value-specific batch tags. Only their low bits enter
//! the addition relation; whole-word Booleanity is a separate source constraint.
use super::and64::{self, ArithmeticClaim};
use super::bit_bridge::{self, RingMap, WordFunctional};
use super::relations::AddBoundary;
use crate::error::ErrorType;
use crate::transcript::dot;
use crate::{E, Error, ErrorPath, Result};

const LABEL: u64 = u64::from_le_bytes(*b"ADD64v02");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddWordClaims {
    pub count: usize,
    pub boundary: AddBoundary,
    pub target: E,
    /// Original ports `[a, b, sum, initial_if_bound, outgoing_if_bound]`.
    pub ports: Vec<WordFunctional>,
}

impl AddWordClaims {
    /// Reference evaluation only; the caller must authenticate this functional.
    pub fn evaluate_ports(&self, ports: &[&[u64]]) -> Result<E> {
        if ports.len() != self.boundary.ports()
            || ports.len() != self.ports.len()
            || ports.iter().any(|p| p.len() != self.count)
        {
            return Err(invalid("addition word-functional port length mismatch"));
        }
        let mut out = E::ZERO;
        for (functional, words) in self.ports.iter().zip(ports) {
            out += functional
                .evaluate_words(words)
                .map_err(|_| invalid("addition word-functional domain mismatch"))?;
        }
        Ok(out)
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, detail)
}

fn rejected(detail: &'static str) -> Error {
    Error::new(ErrorPath::Verification, ErrorType::ProofRejected, detail)
}

fn header(count: usize, boundary: AddBoundary) -> E {
    let mode = u64::from(boundary.bind_initial) | (u64::from(boundary.bind_outgoing) << 1);
    E::new(
        LABEL,
        ((count as u64) << 8) | ((boundary.ports() as u64) << 2) | mode,
    )
}

fn claims(
    count: usize,
    boundary: AddBoundary,
    point: Vec<E>,
    raw: &[[E; 64]],
    scales: &[E],
    map: RingMap,
) -> Result<AddWordClaims> {
    let combined =
        std::array::from_fn(|i| raw.iter().zip(scales).map(|(bits, &s)| s * bits[i]).sum());
    let mut functionals = Vec::with_capacity(boundary.ports());
    for &scale in scales {
        functionals.push(
            map.word_functional(point.clone(), scale)
                .map_err(|_| invalid("addition bridge geometry mismatch"))?,
        );
    }
    Ok(AddWordClaims {
        count,
        boundary,
        target: map.target(&combined),
        ports: functionals,
    })
}

/// Check all transformations using raw port slices, before their ring switch.
fn normalize(boundary: AddBoundary, frontier: &ArithmeticClaim, raw: &[[E; 64]]) -> Result<()> {
    let carries: [E; 64] = std::array::from_fn(|i| raw[0][i] + raw[1][i] + raw[2][i]);
    let mut left = [E::ZERO; 64];
    let mut right = [E::ZERO; 64];
    let mut product = [E::ZERO; 64];
    for i in 0..64 {
        if i == 63 && !boundary.bind_outgoing {
            continue;
        }
        left[i] = raw[1][i] + raw[2][i];
        right[i] = raw[0][i] + raw[2][i];
        product[i] = carries[i]
            + if i < 63 {
                carries[i + 1]
            } else {
                raw[boundary.outgoing_port().unwrap()][0]
            };
    }
    for (bits, &actual) in [left, right, product].iter().zip(&frontier.terminal) {
        if dot(&frontier.mu, bits) != actual {
            return Err(rejected("addition raw-port normalization mismatch"));
        }
    }
    if let Some(initial) = boundary.initial_port() {
        if carries[0] != raw[initial][0] {
            return Err(rejected("addition initial carry mismatch"));
        }
    }
    Ok(())
}

/// Verify the local arithmetic and return raw-word functionals. The caller
/// must authenticate their sum against the committed public image layout.
pub fn read(
    count: usize,
    boundary: AddBoundary,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<AddWordClaims> {
    let frontier = and64::read_arithmetic(count, header(count, boundary), transcript)?;
    let mut raw = vec![[E::ZERO; 64]; boundary.ports()];
    for port in &mut raw {
        *port = transcript.next_scalars(64)?.try_into().unwrap();
    }
    normalize(boundary, &frontier, &raw)?;
    // All original raw slice claims are fixed before these port scales or Phi.
    let scales = transcript.samples(boundary.ports());
    let map = bit_bridge::read_map(transcript)?;
    claims(count, boundary, frontier.point, &raw, &scales, map)
}

#[cfg(feature = "prover")]
pub fn prove(
    ports: &[&[u64]],
    boundary: AddBoundary,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<AddWordClaims> {
    use crate::verifier::prover::{native, scalar};
    if ports.len() != boundary.ports() {
        return Err(invalid("addition input port arity mismatch"));
    }
    let count = ports[0].len();
    and64::dimensions(count)?;
    if ports.iter().any(|p| p.len() != count) {
        return Err(invalid("addition input port length mismatch"));
    }
    let mask = if !boundary.bind_outgoing {
        u64::MAX >> 1
    } else {
        u64::MAX
    };
    // These are chiplet-local words, not extra execution or carry witnesses.
    // The verifier's raw-slice normalization checks their exact transformations.
    let transformed: [Vec<u64>; 3] = std::array::from_fn(|port| {
        parallel::map_collect(count, |i| {
            let (a, b, sum) = (ports[0][i], ports[1][i], ports[2][i]);
            let next = boundary.outgoing_port().map_or(0, |port| ports[port][i]);
            match port {
                0 => (b ^ sum) & mask,
                1 => (a ^ sum) & mask,
                _ => {
                    let carries = a ^ b ^ sum;
                    (carries ^ (carries >> 1) ^ ((next & 1) << 63)) & mask
                }
            }
        })
    });
    let frontier = and64::prove_arithmetic(
        transformed.each_ref().map(Vec::as_slice),
        header(count, boundary),
        transcript,
    )?;
    drop(transformed);
    let mut raw = vec![[E::ZERO; 64]; boundary.ports()];
    for port in 0..boundary.ports() {
        raw[port] = and64::weighted_slices(&[ports[port]], &[E::ONE], &frontier.point)?;
        transcript.add_scalars(&raw[port].map(native));
    }
    let scales: Vec<_> = (0..boundary.ports())
        .map(|_| scalar(transcript.sample()))
        .collect();
    let map = bit_bridge::sample_map(transcript);
    claims(count, boundary, frontier.point, &raw, &scales, map)
}
