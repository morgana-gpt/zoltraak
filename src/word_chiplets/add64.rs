//! Addition with derived carries and a raw-word opening boundary.
//!
//! The local RS64 product operates on transformed bit words, but its closing
//! normalization authenticates the original five ports. Shifts in the derived
//! product never pass unchecked through the K-linear matrix.
//!
//! Ports are `[a, b, sum, outgoing, initial_residual]`. The outgoing low bit
//! binds the top carry; the residual low bit must vanish. The compiler supplies
//! `a XOR b XOR sum XOR expected_cin` as the first limb's residual and zero for
//! an interior limb, whose carry is linked by its predecessor. Upper bits of
//! outgoing and residual have no constraints. This one form uses exactly 64
//! Boolean carry products and one linear bit check, with no extra gate row.
use super::and64::{self, ArithmeticClaim};
use super::bit_bridge::{self, RingMap, WordFunctional};
use crate::error::ErrorType;
use crate::transcript::dot;
use crate::{E, Error, ErrorPath, Result};

const LABEL: u64 = u64::from_le_bytes(*b"ADD64v03");
pub const PORTS: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddWordClaims {
    pub count: usize,
    pub target: E,
    /// Original ports `[a, b, sum, outgoing, initial_residual]`.
    pub ports: [WordFunctional; PORTS],
}

impl AddWordClaims {
    /// Reference evaluation only; the caller must authenticate this functional.
    pub fn evaluate_ports(&self, ports: [&[u64]; PORTS]) -> Result<E> {
        if ports.iter().any(|p| p.len() != self.count) {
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

fn header(count: usize) -> E {
    E::new(LABEL, ((count as u64) << 8) | PORTS as u64)
}

fn claims(
    count: usize,
    point: Vec<E>,
    raw: &[[E; 64]; PORTS],
    scales: [E; PORTS],
    map: RingMap,
) -> Result<AddWordClaims> {
    #[cfg(feature = "prover")]
    let _span = tracing::info_span!("Word Add claim construction").entered();
    let combined =
        std::array::from_fn(|i| raw.iter().zip(scales).map(|(bits, s)| s * bits[i]).sum());
    let mut functionals = Vec::with_capacity(PORTS);
    for scale in scales {
        functionals.push(
            map.word_functional(point.clone(), scale)
                .map_err(|_| invalid("addition bridge geometry mismatch"))?,
        );
    }
    Ok(AddWordClaims {
        count,
        target: map.target(&combined),
        ports: functionals.try_into().unwrap(),
    })
}

/// Check all transformations using raw port slices, before their ring switch.
fn normalize(frontier: &ArithmeticClaim, raw: &[[E; 64]; PORTS]) -> Result<()> {
    let carries: [E; 64] = std::array::from_fn(|i| raw[0][i] + raw[1][i] + raw[2][i]);
    let mut left = [E::ZERO; 64];
    let mut right = [E::ZERO; 64];
    let mut product = [E::ZERO; 64];
    for i in 0..64 {
        left[i] = raw[1][i] + raw[2][i];
        right[i] = raw[0][i] + raw[2][i];
        product[i] = carries[i] + if i < 63 { carries[i + 1] } else { raw[3][0] };
    }
    for (bits, &actual) in [left, right, product].iter().zip(&frontier.terminal) {
        if dot(&frontier.mu, bits) != actual {
            return Err(rejected("addition raw-port normalization mismatch"));
        }
    }
    if raw[4][0] != E::ZERO {
        return Err(rejected("addition initial residual is nonzero"));
    }
    Ok(())
}

/// Verify the local arithmetic and return raw-word functionals. The caller
/// must authenticate their sum against the committed public image layout.
pub fn read(
    count: usize,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<AddWordClaims> {
    let frontier = and64::read_arithmetic(count, header(count), transcript)?;
    let mut raw = [[E::ZERO; 64]; PORTS];
    for port in &mut raw {
        *port = transcript.next_scalars(64)?.try_into().unwrap();
    }
    normalize(&frontier, &raw)?;
    // All original raw slice claims are fixed before these port scales or Phi.
    let scales = transcript.samples(PORTS).try_into().unwrap();
    let map = bit_bridge::read_map(transcript)?;
    claims(count, frontier.point, &raw, scales, map)
}

#[cfg(feature = "prover")]
pub fn prove(
    ports: [&[u64]; PORTS],
    transcript: &mut primitives::transcript::ProverState,
) -> Result<AddWordClaims> {
    use crate::verifier::prover::{native, scalar};
    let count = ports[0].len();
    and64::dimensions(count)?;
    if ports.iter().any(|p| p.len() != count) {
        return Err(invalid("addition input port length mismatch"));
    }
    // These are chiplet-local words, not extra execution or carry witnesses.
    // The verifier's raw-slice normalization checks their exact transformations.
    let transformed: [Vec<u64>; 3] = {
        let _span = tracing::info_span!("Word Add packed affine operands").entered();
        std::array::from_fn(|port| {
            parallel::map_collect(count, |i| {
                let (a, b, sum) = (ports[0][i], ports[1][i], ports[2][i]);
                let next = ports[3][i];
                match port {
                    0 => b ^ sum,
                    1 => a ^ sum,
                    _ => {
                        let carries = a ^ b ^ sum;
                        carries ^ (carries >> 1) ^ ((next & 1) << 63)
                    }
                }
            })
        })
    };
    let frontier = and64::prove_arithmetic(
        transformed.each_ref().map(Vec::as_slice),
        header(count),
        transcript,
    )?;
    drop(transformed);
    let mut raw = [[E::ZERO; 64]; PORTS];
    for port in 0..PORTS {
        raw[port] = and64::weighted_slices(&[ports[port]], &[E::ONE], &frontier.point)?;
        transcript.add_scalars(&raw[port].map(native));
    }
    let scales = std::array::from_fn(|_| scalar(transcript.sample()));
    let map = bit_bridge::sample_map(transcript);
    claims(count, frontier.point, &raw, scales, map)
}
