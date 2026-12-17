//! Two-word prefix-mask proof with no intermediate mask or power witness.
//!
//! Six GF(2)-affine folds yield 63 Boolean products and one terminal linear
//! zero. They are packed into one shared AND arithmetic reduction. Its closing
//! normalization reconstructs the transformed bits from the ORIGINAL amount
//! and mask slices before ring switching to their K-word functionals.
use super::and64::{self, ArithmeticClaim};
use super::bit_bridge::{self, RingMap, WordFunctional};
use crate::error::ErrorType;
use crate::transcript::{dot, prefix_weight};
use crate::{E, Error, ErrorPath, Result};
use std::sync::OnceLock;

const LABEL: u64 = u64::from_le_bytes(*b"MASK64v1");

/// Public mask convention. The amount is always an integer in 0..64.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskMode {
    /// mask = 2^amount - 1, including mask = 0 when amount = 0.
    LowPrefix,
    /// mask = 2^(64-amount) - 1, including all ones when amount = 0.
    LeftRetained,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaskWordClaims {
    pub count: usize,
    pub mode: MaskMode,
    pub target: E,
    /// Original amount and mask words, respectively.
    pub ports: [WordFunctional; 2],
}

impl MaskWordClaims {
    /// Development reference only; the public transport authenticates the words.
    pub fn evaluate_ports(&self, ports: [&[u64]; 2]) -> Result<E> {
        if ports.iter().any(|p| p.len() != self.count) {
            return Err(invalid("mask word-functional port length mismatch"));
        }
        let mut value = E::ZERO;
        for (functional, words) in self.ports.iter().zip(ports) {
            value += functional
                .evaluate_words(words)
                .map_err(|_| invalid("mask word-functional domain mismatch"))?;
        }
        Ok(value)
    }
}

/// One GF(2)-affine bit form on the two original words.
#[derive(Clone, Copy, Debug, Default)]
struct RawBit {
    amount: u64,
    mask: u64,
    constant: bool,
}

impl RawBit {
    fn xor(self, other: Self) -> Self {
        Self {
            amount: self.amount ^ other.amount,
            mask: self.mask ^ other.mask,
            constant: self.constant ^ other.constant,
        }
    }

    fn at(self, raw: &[[E; 64]; 2], active: E) -> E {
        let mut value = if self.constant { active } else { E::ZERO };
        for (port, mut bits) in [self.amount, self.mask].into_iter().enumerate() {
            while bits != 0 {
                value += raw[port][bits.trailing_zeros() as usize];
                bits &= bits - 1;
            }
        }
        value
    }
}

struct Transform {
    operands: [[RawBit; 64]; 3],
}

fn transform(mode: MaskMode) -> &'static Transform {
    static LOW: OnceLock<Transform> = OnceLock::new();
    static LEFT: OnceLock<Transform> = OnceLock::new();
    let cell = match mode {
        MaskMode::LowPrefix => &LOW,
        MaskMode::LeftRetained => &LEFT,
    };
    cell.get_or_init(|| {
        let mut current: Vec<RawBit> = (0..64)
            .map(|i| match mode {
                MaskMode::LowPrefix => RawBit {
                    mask: 1u64 << i,
                    ..Default::default()
                },
                MaskMode::LeftRetained => RawBit {
                    mask: 1u64 << (63 - i),
                    constant: true,
                    ..Default::default()
                },
            })
            .collect();
        let mut operands = [[RawBit::default(); 64]; 3];
        let one = RawBit {
            constant: true,
            ..Default::default()
        };
        let mut offset = 0;
        for bit in (0..6).rev() {
            let half = current.len() / 2;
            let b = RawBit {
                amount: 1u64 << bit,
                ..Default::default()
            };
            let mut next = Vec::with_capacity(half);
            for i in 0..half {
                let low = current[i];
                let high = current[half + i];
                operands[0][offset + i] = b;
                operands[1][offset + i] = low.xor(high).xor(one);
                operands[2][offset + i] = high;
                next.push(low.xor(high).xor(b));
            }
            offset += half;
            current = next;
        }
        debug_assert_eq!(offset, 63);
        operands[2][63] = current[0];
        Transform { operands }
    })
}

/// Native generation of the three local arithmetic words. This computation
/// creates no separately committed fold values; the verifier checks its exact
/// affine transformations against the original two ports.
fn arithmetic_words(amount: u64, mask: u64, mode: MaskMode) -> [u64; 3] {
    let mut current = match mode {
        MaskMode::LowPrefix => mask,
        MaskMode::LeftRetained => !mask.reverse_bits(),
    };
    let mut words = [0u64; 3];
    let mut offset = 0;
    for (bit, half) in (0..6).rev().zip([32, 16, 8, 4, 2, 1]) {
        let ones = (1u64 << half) - 1;
        let low = current & ones;
        let high = (current >> half) & ones;
        let repeated = 0u64.wrapping_sub((amount >> bit) & 1) & ones;
        words[0] |= repeated << offset;
        words[1] |= (low ^ high ^ ones) << offset;
        words[2] |= high << offset;
        current = low ^ high ^ repeated;
        offset += half;
    }
    words[2] |= (current & 1) << 63;
    words
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, detail)
}
fn rejected(detail: &'static str) -> Error {
    Error::new(ErrorPath::Verification, ErrorType::ProofRejected, detail)
}

fn header(count: usize, mode: MaskMode) -> E {
    E::new(
        LABEL,
        ((count as u64) << 1) | u64::from(mode == MaskMode::LeftRetained),
    )
}

fn normalize(
    count: usize,
    mode: MaskMode,
    frontier: &ArithmeticClaim,
    raw: &[[E; 64]; 2],
) -> Result<()> {
    if raw[0][6..].iter().any(|&s| s != E::ZERO) {
        return Err(rejected("mask amount exceeds six bits"));
    }
    let active = prefix_weight(&frontier.point, count);
    for (forms, &terminal) in transform(mode).operands.iter().zip(&frontier.terminal) {
        let bits: [E; 64] = std::array::from_fn(|i| forms[i].at(raw, active));
        if dot(&frontier.mu, &bits) != terminal {
            return Err(rejected("mask raw-port normalization mismatch"));
        }
    }
    Ok(())
}

fn claims(
    count: usize,
    mode: MaskMode,
    point: Vec<E>,
    raw: &[[E; 64]; 2],
    scales: [E; 2],
    map: RingMap,
) -> Result<MaskWordClaims> {
    let combined = std::array::from_fn(|i| scales[0] * raw[0][i] + scales[1] * raw[1][i]);
    let ports = [
        map.word_functional(point.clone(), scales[0])
            .map_err(|_| invalid("mask bridge geometry mismatch"))?,
        map.word_functional(point, scales[1])
            .map_err(|_| invalid("mask bridge geometry mismatch"))?,
    ];
    Ok(MaskWordClaims {
        count,
        mode,
        target: map.target(&combined),
        ports,
    })
}

/// Verify the local mask relation and return its two raw-word obligations.
pub fn read(
    count: usize,
    mode: MaskMode,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<MaskWordClaims> {
    let frontier = and64::read_arithmetic(count, header(count, mode), transcript)?;
    let mut raw = [[E::ZERO; 64]; 2];
    for slices in &mut raw {
        *slices = transcript.next_scalars(64)?.try_into().unwrap();
    }
    normalize(count, mode, &frontier, &raw)?;
    // Both raw ports are fixed before either these scales or Phi is sampled.
    let scales = transcript.samples(2).try_into().unwrap();
    let map = bit_bridge::read_map(transcript)?;
    claims(count, mode, frontier.point, &raw, scales, map)
}

#[cfg(feature = "prover")]
pub fn prove(
    ports: [&[u64]; 2],
    mode: MaskMode,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<MaskWordClaims> {
    use crate::verifier::prover::{native, scalar};
    let count = ports[0].len();
    and64::dimensions(count)?;
    if ports[1].len() != count {
        return Err(invalid("mask input port length mismatch"));
    }
    let transformed: [Vec<u64>; 3] = std::array::from_fn(|port| {
        parallel::map_collect(count, |i| {
            arithmetic_words(ports[0][i], ports[1][i], mode)[port]
        })
    });
    let frontier = and64::prove_arithmetic(
        transformed.each_ref().map(Vec::as_slice),
        header(count, mode),
        transcript,
    )?;
    drop(transformed);
    let mut raw = [[E::ZERO; 64]; 2];
    for i in 0..2 {
        raw[i] = and64::weighted_slices(&[ports[i]], &[E::ONE], &frontier.point)?;
        transcript.add_scalars(&raw[i].map(native));
    }
    let scales = std::array::from_fn(|_| scalar(transcript.sample()));
    let map = bit_bridge::sample_map(transcript);
    claims(count, mode, frontier.point, &raw, scales, map)
}
