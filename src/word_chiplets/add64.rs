//! Addition with derived carries and a raw-word opening boundary.
//!
//! The local RS64 product operates on transformed bit words, but its closing
//! normalization authenticates the ORIGINAL four ports. Shifts and masks in
//! the derived product never pass unchecked through the K-linear matrix.
//!
//! Each dense batch has one public boundary layout. A program may gather its
//! first, interior and final limbs into a small fixed collection of such
//! batches; these are boundary modes of one family, not new opcode families.
use super::and64::{self, ArithmeticClaim};
use super::bit_bridge::{self, RingMap, WordFunctional};
use super::relations::{Add64Layout, AddExit};
use crate::error::ErrorType;
use crate::transcript::{dot, prefix_weight};
use crate::{E, Error, ErrorPath, Result};

const LABEL: u64 = u64::from_le_bytes(*b"ADD64v01");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddWordClaims {
    pub count: usize,
    pub layout: Add64Layout,
    pub target: E,
    /// Original ports a, b, sum and next-carry word, in that order.
    pub ports: [WordFunctional; 4],
}

impl AddWordClaims {
    /// Reference evaluation only; the caller must authenticate this functional.
    pub fn evaluate_ports(&self, ports: [&[u64]; 4]) -> Result<E> {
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

fn header(count: usize, layout: Add64Layout) -> E {
    let initial = match layout.initial_carry {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    let exit = match layout.exit {
        AddExit::Continue => 0,
        AddExit::Modular => 1,
        AddExit::BindBoolean => 2,
    };
    E::new(LABEL, ((count as u64) << 8) | (exit << 2) | initial)
}

fn claims(
    count: usize,
    layout: Add64Layout,
    point: Vec<E>,
    raw: &[[E; 64]; 4],
    scales: [E; 4],
    map: RingMap,
) -> Result<AddWordClaims> {
    let combined = std::array::from_fn(|i| (0..4).map(|j| scales[j] * raw[j][i]).sum());
    let mut functionals = Vec::with_capacity(4);
    for scale in scales {
        functionals.push(
            map.word_functional(point.clone(), scale)
                .map_err(|_| invalid("addition bridge geometry mismatch"))?,
        );
    }
    Ok(AddWordClaims {
        count,
        layout,
        target: map.target(&combined),
        ports: functionals.try_into().unwrap(),
    })
}

/// Check all transformations using raw port slices, before their ring switch.
fn normalize(
    count: usize,
    layout: Add64Layout,
    frontier: &ArithmeticClaim,
    raw: &[[E; 64]; 4],
) -> Result<()> {
    let carries: [E; 64] = std::array::from_fn(|i| raw[0][i] + raw[1][i] + raw[2][i]);
    let mut left = [E::ZERO; 64];
    let mut right = [E::ZERO; 64];
    let mut product = [E::ZERO; 64];
    for i in 0..64 {
        if i == 63 && layout.exit == AddExit::Modular {
            continue;
        }
        left[i] = raw[1][i] + raw[2][i];
        right[i] = raw[0][i] + raw[2][i];
        product[i] = carries[i] + if i < 63 { carries[i + 1] } else { raw[3][0] };
    }
    for (bits, &actual) in [left, right, product].iter().zip(&frontier.terminal) {
        if dot(&frontier.mu, bits) != actual {
            return Err(rejected("addition raw-port normalization mismatch"));
        }
    }
    if let Some(initial) = layout.initial_carry {
        let active = prefix_weight(&frontier.point, count);
        let expected = if initial { active } else { E::ZERO };
        if carries[0] != expected {
            return Err(rejected("addition initial carry mismatch"));
        }
    }
    if layout.exit == AddExit::BindBoolean && raw[3][1..].iter().any(|&s| s != E::ZERO) {
        return Err(rejected("addition final carry is not Boolean"));
    }
    Ok(())
}

/// Verify the local arithmetic and return raw-word functionals. The caller
/// must authenticate their sum against the committed public image layout.
pub fn read(
    count: usize,
    layout: Add64Layout,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<AddWordClaims> {
    let frontier = and64::read_arithmetic(count, header(count, layout), transcript)?;
    let mut raw = [[E::ZERO; 64]; 4];
    for port in &mut raw {
        *port = transcript.next_scalars(64)?.try_into().unwrap();
    }
    normalize(count, layout, &frontier, &raw)?;
    // All 256 raw slice claims are fixed before either these port scales or Phi.
    let scales = transcript.samples(4).try_into().unwrap();
    let map = bit_bridge::read_map(transcript)?;
    claims(count, layout, frontier.point, &raw, scales, map)
}

#[cfg(feature = "prover")]
pub fn prove(
    ports: [&[u64]; 4],
    layout: Add64Layout,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<AddWordClaims> {
    use crate::verifier::prover::{native, scalar};
    let count = ports[0].len();
    and64::dimensions(count)?;
    if ports.iter().any(|p| p.len() != count) {
        return Err(invalid("addition input port length mismatch"));
    }
    let mask = if layout.exit == AddExit::Modular {
        u64::MAX >> 1
    } else {
        u64::MAX
    };
    // These are chiplet-local words, not extra execution or carry witnesses.
    // The verifier's raw-slice normalization checks their exact transformations.
    let transformed: [Vec<u64>; 3] = std::array::from_fn(|port| {
        parallel::map_collect(count, |i| {
            let [a, b, sum, next] = ports.map(|p| p[i]);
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
        header(count, layout),
        transcript,
    )?;
    drop(transformed);
    let mut raw = [[E::ZERO; 64]; 4];
    for port in 0..4 {
        raw[port] = and64::weighted_slices(&[ports[port]], &[E::ONE], &frontier.point)?;
        transcript.add_scalars(&raw[port].map(native));
    }
    let scales = std::array::from_fn(|_| scalar(transcript.sample()));
    let map = bit_bridge::sample_map(transcript);
    claims(count, layout, frontier.point, &raw, scales, map)
}
