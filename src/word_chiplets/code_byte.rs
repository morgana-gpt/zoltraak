//! One shared Boolean GKR chiplet for selecting a byte from four code words.
//!
//! Raw ports are [code0, code1, code2, code3, byte_index, result]. Code words
//! are little endian; byte_index is in0..32 and result is in0..256. The raw
//! closing checks every omitted index/result bit against the committed words.
//! Internal mux wires are local workspace, not primary witness registers.
use super::boolean_gkr::{LinearBits, QuadraticGate, QuadraticLayer};
use super::raw_gkr::{self, RawBitSource, RawSpec, RawWordClaims};
use crate::{E, Result};
use std::sync::OnceLock;

const LABEL: u64 = u64::from_le_bytes(*b"BYTEv002");
pub const PORTS: usize = 6;
pub const INPUT_BITS: usize = 269;

/// Native relation oracle only; verifier acceptance comes from the GKR
/// reduction and authentication of all six returned word functionals.
pub fn holds(code: [u64; 4], byte_index: u64, result: u64) -> bool {
    if byte_index >= 32 || result >= 256 {
        return false;
    }
    let index = byte_index as usize;
    result == (code[index / 8] >> (8 * (index % 8))) & 255
}

pub fn specification() -> RawSpec {
    let mut inputs: Vec<_> = (0..4)
        .flat_map(|port| (0..64).map(move |bit| RawBitSource::Port { port, bit }))
        .collect();
    inputs.extend((0..5).map(|bit| RawBitSource::Port { port: 4, bit }));
    inputs.extend((0..8).map(|bit| RawBitSource::Port { port: 5, bit }));
    RawSpec {
        ports: PORTS,
        inputs,
        zero_masks: vec![0, 0, 0, 0, !31, !255],
    }
}

pub fn layers() -> &'static [QuadraticLayer] {
    static LAYERS: OnceLock<Vec<QuadraticLayer>> = OnceLock::new();
    LAYERS.get_or_init(|| {
        let mut layers = vec![];
        let mut value_bits = 256usize;
        let mut input_bits = INPUT_BITS;
        for stage in 0..5 {
            let next_value_bits = value_bits / 2;
            let selector = LinearBits::wire((value_bits + stage) as u16);
            let mut gates = Vec::with_capacity(next_value_bits + 13);
            for byte in 0..next_value_bits / 8 {
                for bit in 0..8 {
                    let first = LinearBits::wire((16 * byte + bit) as u16);
                    let second = LinearBits::wire((16 * byte + 8 + bit) as u16);
                    gates.push(QuadraticGate {
                        left: selector.clone(),
                        right: first.xor(&second),
                        linear: first,
                    });
                }
            }
            // Carry the five selector bits and eight expected result bits.
            for bit in 0..13 {
                gates.push(QuadraticGate {
                    linear: LinearBits::wire((value_bits + bit) as u16),
                    ..Default::default()
                });
            }
            layers.push(QuadraticLayer {
                inputs: input_bits,
                gates,
            });
            value_bits = next_value_bits;
            input_bits = next_value_bits + 13;
        }
        layers.push(QuadraticLayer {
            inputs: input_bits,
            gates: (0..8)
                .map(|bit| QuadraticGate {
                    linear: LinearBits::new([bit as u16, (value_bits + 5 + bit) as u16]),
                    ..Default::default()
                })
                .collect(),
        });
        layers
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub raw_ports: usize,
    pub input_bits: usize,
    pub layer_widths: Vec<usize>,
    pub products: usize,
    pub output_wires: usize,
}
pub fn shape() -> Shape {
    Shape {
        raw_ports: PORTS,
        input_bits: INPUT_BITS,
        layer_widths: layers().iter().map(|layer| layer.gates.len()).collect(),
        products: layers().iter().map(QuadraticLayer::products).sum(),
        output_wires: layers().iter().map(|layer| layer.gates.len()).sum(),
    }
}

pub fn read(
    count: usize,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<RawWordClaims> {
    raw_gkr::read_zero(
        layers(),
        count,
        E::new(LABEL, 0),
        &specification(),
        transcript,
    )
}

#[cfg(feature = "prover")]
pub fn prove(
    ports: [&[u64]; PORTS],
    transcript: &mut primitives::transcript::ProverState,
) -> Result<RawWordClaims> {
    raw_gkr::prove_zero(
        layers(),
        &ports,
        E::new(LABEL, 0),
        &specification(),
        transcript,
    )
}
