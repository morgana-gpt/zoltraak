//! Dedicated six-stage Boolean barrel-shift baseline for comparison.
//!
//! This is an actual local RS64/GKR protocol. It exposes only amount, input
//! and result words. Mask/field-multiplication lowerings remain separate choices.
use super::boolean_gkr::{LinearBits, QuadraticGate, QuadraticLayer};
use super::raw_gkr::{self, RawBitSource, RawSpec, RawWordClaims};
use crate::{E, Result};

const LABEL: u64 = u64::from_le_bytes(*b"SHFT64v1");
const STATE_BITS: usize = 134;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShiftMode {
    Left,
    Right,
}

pub type ShiftWordClaims = RawWordClaims;

pub fn circuit(mode: ShiftMode) -> Vec<QuadraticLayer> {
    let mut layers = Vec::with_capacity(7);
    // State order is 64 data bits, six amount bits, then 64 result bits.
    for stage in 0..6 {
        let shift = 1usize << stage;
        let mut gates = Vec::with_capacity(STATE_BITS);
        for i in 0usize..64 {
            let neighbor = match mode {
                ShiftMode::Left => i.checked_sub(shift),
                ShiftMode::Right => (i + shift < 64).then_some(i + shift),
            };
            gates.push(QuadraticGate {
                left: LinearBits::wire((64 + stage) as u16),
                right: LinearBits::new(std::iter::once(i as u16).chain(neighbor.map(|i| i as u16))),
                linear: LinearBits::wire(i as u16),
            });
        }
        gates.extend((64..STATE_BITS).map(|i| QuadraticGate {
            linear: LinearBits::wire(i as u16),
            ..Default::default()
        }));
        layers.push(QuadraticLayer {
            inputs: STATE_BITS,
            gates,
        });
    }
    layers.push(QuadraticLayer {
        inputs: STATE_BITS,
        gates: (0..64)
            .map(|i| QuadraticGate {
                linear: LinearBits::new([i as u16, (70 + i) as u16]),
                ..Default::default()
            })
            .collect(),
    });
    layers
}

pub fn raw_spec() -> RawSpec {
    let inputs = (0..64)
        .map(|bit| RawBitSource::Port { port: 1, bit })
        .chain((0..6).map(|bit| RawBitSource::Port { port: 0, bit }))
        .chain((0..64).map(|bit| RawBitSource::Port { port: 2, bit }))
        .collect();
    RawSpec {
        ports: 3,
        inputs,
        zero_masks: vec![!63u64, 0, 0],
    }
}

fn header(count: usize, mode: ShiftMode) -> E {
    E::new(
        LABEL,
        ((count as u64) << 1) | u64::from(mode == ShiftMode::Right),
    )
}

pub fn read(
    count: usize,
    mode: ShiftMode,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<ShiftWordClaims> {
    raw_gkr::read_zero(
        &circuit(mode),
        count,
        header(count, mode),
        &raw_spec(),
        transcript,
    )
}

#[cfg(feature = "prover")]
pub fn prove(
    ports: [&[u64]; 3],
    mode: ShiftMode,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<ShiftWordClaims> {
    raw_gkr::prove_zero(
        &circuit(mode),
        &ports,
        header(ports[0].len(), mode),
        &raw_spec(),
        transcript,
    )
}
