//! Fixed 21-by-21-bit integer multiplication circuit for a local GKR engine.
//!
//! Only raw words a, b and c cross the protocol boundary. Partial products and
//! carry-save states are deterministic local circuit values, not free auxiliary
//! witness words. The local GKR proof reduces this fixed circuit to three raw
//! word functionals, which the caller authenticates through the public transport.
use super::bit_bridge::{self, RingMap, WordFunctional};
use super::boolean_gkr::{self, NormalizedClaim};
use super::boolean_gkr::{LinearBits, PackedBits, QuadraticGate, QuadraticLayer};
use crate::E;
use crate::error::ErrorType;
use crate::{Error, ErrorPath, Result};
use std::collections::BTreeMap;

pub const OPERAND_BITS: usize = 21;
pub const PRODUCT_BITS: usize = 42;
pub const INPUT_BITS: usize = 2 * OPERAND_BITS + PRODUCT_BITS;

#[derive(Clone, Debug)]
pub struct Narrow21Circuit {
    pub layers: Vec<QuadraticLayer>,
}

struct Builder {
    inputs: usize,
    gates: Vec<QuadraticGate>,
    seen: BTreeMap<QuadraticGate, u16>,
}

type Row = [Option<u16>; PRODUCT_BITS];

fn form(indices: impl IntoIterator<Item = Option<u16>>) -> LinearBits {
    LinearBits::new(indices.into_iter().flatten())
}

impl Builder {
    fn new(inputs: usize) -> Self {
        Self {
            inputs,
            gates: vec![],
            seen: BTreeMap::new(),
        }
    }

    fn gate(&mut self, mut gate: QuadraticGate) -> Option<u16> {
        if gate.left == gate.right {
            gate.linear = gate.linear.xor(&gate.left);
            gate.left = LinearBits::default();
            gate.right = LinearBits::default();
        } else if gate.left.terms.is_empty() || gate.right.terms.is_empty() {
            gate.left = LinearBits::default();
            gate.right = LinearBits::default();
        } else if gate.left > gate.right {
            std::mem::swap(&mut gate.left, &mut gate.right);
        }
        if gate.left.terms.is_empty() && gate.linear.terms.is_empty() {
            return None;
        }
        if let Some(&old) = self.seen.get(&gate) {
            return Some(old);
        }
        let index = self.gates.len() as u16;
        self.seen.insert(gate.clone(), index);
        self.gates.push(gate);
        Some(index)
    }

    fn linear(&mut self, value: LinearBits) -> Option<u16> {
        self.gate(QuadraticGate {
            linear: value,
            ..Default::default()
        })
    }

    fn copy_row(&mut self, row: &Row) -> Row {
        std::array::from_fn(|i| self.linear(form([row[i]])))
    }

    fn finish(self) -> QuadraticLayer {
        QuadraticLayer {
            inputs: self.inputs,
            gates: self.gates,
        }
    }
}

impl Default for Narrow21Circuit {
    fn default() -> Self {
        Self::new()
    }
}

impl Narrow21Circuit {
    pub fn new() -> Self {
        let mut layers = vec![];
        let mut first = Builder::new(INPUT_BITS);
        let mut rows: Vec<Row> = (0..OPERAND_BITS)
            .map(|i| {
                let mut row = [None; PRODUCT_BITS];
                for j in 0..OPERAND_BITS {
                    row[i + j] = first.gate(QuadraticGate {
                        left: LinearBits::wire(i as u16),
                        right: LinearBits::wire((OPERAND_BITS + j) as u16),
                        linear: LinearBits::default(),
                    });
                }
                row
            })
            .collect();
        let mut product: Row =
            std::array::from_fn(|i| first.linear(LinearBits::wire((2 * OPERAND_BITS + i) as u16)));
        let first = first.finish();
        let mut width = first.gates.len();
        layers.push(first);
        while rows.len() > 2 {
            let mut next = Builder::new(width);
            let mut output = Vec::with_capacity(rows.len().div_ceil(3) * 2);
            for triple in rows.chunks_exact(3) {
                let [x, y, z] = [&triple[0], &triple[1], &triple[2]];
                let sum: Row = std::array::from_fn(|i| next.linear(form([x[i], y[i], z[i]])));
                let mut carry = [None; PRODUCT_BITS];
                for i in 0..PRODUCT_BITS - 1 {
                    carry[i + 1] = next.gate(QuadraticGate {
                        left: form([x[i], z[i]]),
                        right: form([y[i], z[i]]),
                        linear: form([z[i]]),
                    });
                }
                output.extend([sum, carry]);
            }
            for row in rows.chunks_exact(3).remainder() {
                output.push(next.copy_row(row));
            }
            product = next.copy_row(&product);
            let next = next.finish();
            width = next.gates.len();
            layers.push(next);
            rows = output;
        }
        let mut last = Builder::new(width);
        let [a, b] = [&rows[0], &rows[1]];
        let carries: [LinearBits; PRODUCT_BITS] =
            std::array::from_fn(|i| form([a[i], b[i], product[i]]));
        for i in 0..PRODUCT_BITS {
            last.gate(QuadraticGate {
                left: form([b[i], product[i]]),
                right: form([a[i], product[i]]),
                linear: if i + 1 < PRODUCT_BITS {
                    carries[i].xor(&carries[i + 1])
                } else {
                    carries[i].clone()
                },
            });
        }
        last.linear(carries[0].clone());
        layers.push(last.finish());
        Self { layers }
    }

    pub fn validate(&self) -> Result<()> {
        let mut width = INPUT_BITS;
        for layer in &self.layers {
            layer.validate()?;
            if layer.inputs != width {
                return Err(Error::must_not_happen(
                    ErrorPath::Description,
                    "narrow circuit layer width mismatch",
                ));
            }
            width = layer.gates.len();
        }
        if self.layers.len() != 9 || width != PRODUCT_BITS + 1 {
            return Err(Error::must_not_happen(
                ErrorPath::Description,
                "narrow circuit fixed shape mismatch",
            ));
        }
        Ok(())
    }

    /// Convert only the required 84 raw input bits into local packed wires.
    /// The proof must separately enforce the 21/21/42 raw-word ranges.
    pub fn input_words(ports: [&[u64]; 3]) -> Result<PackedBits> {
        let count = ports[0].len();
        if count == 0 || count > 1 << 24 || ports.iter().any(|p| p.len() != count) {
            return Err(Error::must_not_happen(
                ErrorPath::Witness,
                "narrow input port length mismatch",
            ));
        }
        let mut words = vec![vec![0u64; count.div_ceil(64)]; INPUT_BITS];
        for (port, width, start) in [
            (0, OPERAND_BITS, 0),
            (1, OPERAND_BITS, OPERAND_BITS),
            (2, PRODUCT_BITS, 2 * OPERAND_BITS),
        ] {
            for (index, &value) in ports[port].iter().enumerate() {
                let mut bits = value & ((1u64 << width) - 1);
                while bits != 0 {
                    words[start + bits.trailing_zeros() as usize][index / 64] |=
                        1u64 << (index % 64);
                    bits &= bits - 1;
                }
            }
        }
        Ok(PackedBits { count, words })
    }
}

const LABEL: u64 = u64::from_le_bytes(*b"MUL21v01");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NarrowWordClaims {
    pub count: usize,
    pub target: E,
    /// Original raw operands a, b and the committed integer product c.
    pub ports: [WordFunctional; 3],
}

impl NarrowWordClaims {
    pub fn evaluate_ports(&self, ports: [&[u64]; 3]) -> Result<E> {
        if ports.iter().any(|p| p.len() != self.count) {
            return Err(invalid("narrow word-functional port length mismatch"));
        }
        let mut value = E::ZERO;
        for (functional, words) in self.ports.iter().zip(ports) {
            value += functional
                .evaluate_words(words)
                .map_err(|_| invalid("narrow word-functional domain mismatch"))?;
        }
        Ok(value)
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, detail)
}
fn rejected(detail: &'static str) -> Error {
    Error::new(ErrorPath::Verification, ErrorType::ProofRejected, detail)
}

fn normalize(raw: &[[E; 64]; 3], claim: &NormalizedClaim) -> Result<()> {
    let mut value = E::ZERO;
    let mut offset = 0;
    for (port, width) in [(0, OPERAND_BITS), (1, OPERAND_BITS), (2, PRODUCT_BITS)] {
        if raw[port][width..].iter().any(|&x| x != E::ZERO) {
            return Err(rejected("narrow raw operand or product width mismatch"));
        }
        for i in 0..width {
            value += claim.wire_weights[offset + i] * raw[port][i];
        }
        offset += width;
    }
    if offset != claim.wire_weights.len() || claim.value != claim.factor * value {
        return Err(rejected("narrow raw input normalization mismatch"));
    }
    Ok(())
}

fn claims(
    count: usize,
    point: Vec<E>,
    raw: &[[E; 64]; 3],
    scales: [E; 3],
    map: RingMap,
) -> Result<NarrowWordClaims> {
    let combined = std::array::from_fn(|i| (0..3).map(|j| scales[j] * raw[j][i]).sum());
    let mut ports = Vec::with_capacity(3);
    for scale in scales {
        ports.push(
            map.word_functional(point.clone(), scale)
                .map_err(|_| invalid("narrow bridge geometry mismatch"))?,
        );
    }
    Ok(NarrowWordClaims {
        count,
        target: map.target(&combined),
        ports: ports.try_into().unwrap(),
    })
}

/// Verify the dedicated integer-multiplication circuit and reduce its raw
/// word openings. The public transport and commitment still authenticate these.
pub fn read(
    count: usize,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<NarrowWordClaims> {
    let circuit = Narrow21Circuit::new();
    circuit.validate()?;
    let leaf = boolean_gkr::read_zero(
        &circuit.layers,
        count,
        E::new(LABEL, count as u64),
        transcript,
    )?;
    let normalized = boolean_gkr::read_normalization(leaf, transcript)?;
    let mut raw = [[E::ZERO; 64]; 3];
    for slices in &mut raw {
        *slices = transcript.next_scalars(64)?.try_into().unwrap();
    }
    normalize(&raw, &normalized)?;
    let scales = transcript.samples(3).try_into().unwrap();
    let map = bit_bridge::read_map(transcript)?;
    claims(count, normalized.point, &raw, scales, map)
}

#[cfg(feature = "prover")]
pub fn prove(
    ports: [&[u64]; 3],
    transcript: &mut primitives::transcript::ProverState,
) -> Result<NarrowWordClaims> {
    use crate::verifier::prover::{native, scalar};
    let circuit = Narrow21Circuit::new();
    circuit.validate()?;
    let count = ports[0].len();
    let input = Narrow21Circuit::input_words(ports)?;
    let leaf = boolean_gkr::prove_zero(
        &circuit.layers,
        &input,
        E::new(LABEL, count as u64),
        transcript,
    )?;
    let normalized = boolean_gkr::prove_normalization(leaf, &input, transcript)?;
    let mut raw = [[E::ZERO; 64]; 3];
    for i in 0..3 {
        raw[i] = super::and64::weighted_slices(&[ports[i]], &[E::ONE], &normalized.point)?;
        transcript.add_scalars(&raw[i].map(native));
    }
    let scales = std::array::from_fn(|_| scalar(transcript.sample()));
    let map = bit_bridge::sample_map(transcript);
    claims(count, normalized.point, &raw, scales, map)
}
