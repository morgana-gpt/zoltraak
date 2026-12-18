//! Generic raw-word boundary for a dedicated local Boolean GKR chiplet.
//!
//! The public input map selects the circuit's source bits. Any omitted bits
//! that must be zero are CHECKED on complete raw slice claims, then all original
//! word ports are bound by the ring switch. They are never merely assumed zero.
use super::and64;
use super::bit_bridge::{self, RingMap, WordFunctional};
use super::boolean_gkr::{self, NormalizedClaim, PackedBits, QuadraticLayer};
use crate::error::ErrorType;
use crate::transcript::prefix_weight;
use crate::{E, Error, ErrorPath, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawBitSource {
    Port {
        port: u8,
        bit: u8,
    },
    /// Public 1 on live invocations and 0 on padding, without a witness port.
    Active,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawSpec {
    pub ports: usize,
    /// One source for each circuit input wire, in the circuit's exact order.
    pub inputs: Vec<RawBitSource>,
    /// For each raw port, all selected bit coordinates must be zero.
    pub zero_masks: Vec<u64>,
}

impl RawSpec {
    pub fn full_words(ports: usize) -> Self {
        assert!((1..=64).contains(&ports));
        Self {
            ports,
            inputs: (0..ports)
                .flat_map(|port| {
                    (0..64).map(move |bit| RawBitSource::Port {
                        port: port as u8,
                        bit,
                    })
                })
                .collect(),
            zero_masks: vec![0; ports],
        }
    }

    pub fn validate(&self, input_bits: usize) -> Result<()> {
        if !(1..=64).contains(&self.ports)
            || self.zero_masks.len() != self.ports
            || self.inputs.len() != input_bits
            || input_bits == 0
            || input_bits > usize::from(u16::MAX)
        {
            return Err(invalid("raw GKR input specification width mismatch"));
        }
        for source in &self.inputs {
            if let RawBitSource::Port { port, bit } = source {
                if usize::from(*port) >= self.ports || *bit >= 64 {
                    return Err(invalid("raw GKR input bit outside its word port"));
                }
            }
        }
        Ok(())
    }

    /// Pack only the local chiplet's input wires. Transposition happens in
    /// 64-call blocks, using the existing fast word transpose kernel.
    #[cfg(feature = "prover")]
    pub fn pack_input(&self, ports: &[&[u64]]) -> Result<PackedBits> {
        self.validate(self.inputs.len())?;
        let count = ports.first().map_or(0, |p| p.len());
        if count == 0
            || count > 1 << 24
            || ports.len() != self.ports
            || ports.iter().any(|p| p.len() != count)
        {
            return Err(invalid("raw GKR witness port geometry mismatch"));
        }
        let blocks = parallel::map_collect(count.div_ceil(64), |pack| {
            let start = 64 * pack;
            let live = (count - start).min(64);
            let mut raw = vec![[0u64; 64]; self.ports];
            for (bits, words) in raw.iter_mut().zip(ports) {
                bits[..live].copy_from_slice(&words[start..start + live]);
                donor::__generic::transpose64(bits);
            }
            let active = if live == 64 {
                u64::MAX
            } else {
                (1u64 << live) - 1
            };
            self.inputs
                .iter()
                .map(|source| match *source {
                    RawBitSource::Port { port, bit } => raw[usize::from(port)][usize::from(bit)],
                    RawBitSource::Active => active,
                })
                .collect::<Vec<_>>()
        });
        let words = parallel::map_collect(self.inputs.len(), |i| {
            blocks.iter().map(|block| block[i]).collect()
        });
        Ok(PackedBits { count, words })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawWordClaims {
    pub count: usize,
    pub target: E,
    pub ports: Vec<WordFunctional>,
}

impl RawWordClaims {
    /// Reference evaluation; authenticating these ports is a caller obligation.
    pub fn evaluate_ports(&self, ports: &[&[u64]]) -> Result<E> {
        if ports.len() != self.ports.len() || ports.iter().any(|p| p.len() != self.count) {
            return Err(invalid("raw GKR word-functional port width mismatch"));
        }
        let mut value = E::ZERO;
        for (functional, &words) in self.ports.iter().zip(ports) {
            value += functional
                .evaluate_words(words)
                .map_err(|_| invalid("raw GKR word-functional domain mismatch"))?;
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

fn normalize(spec: &RawSpec, count: usize, claim: &NormalizedClaim, raw: &[[E; 64]]) -> Result<()> {
    spec.validate(claim.wire_weights.len())?;
    if raw.len() != spec.ports {
        return Err(invalid("raw GKR slice port count mismatch"));
    }
    for (slices, &zero_mask) in raw.iter().zip(&spec.zero_masks) {
        let mut bits = zero_mask;
        while bits != 0 {
            if slices[bits.trailing_zeros() as usize] != E::ZERO {
                return Err(rejected("raw GKR checked zero bit is nonzero"));
            }
            bits &= bits - 1;
        }
    }
    let active = prefix_weight(&claim.point, count);
    let mut value = E::ZERO;
    for (&weight, source) in claim.wire_weights.iter().zip(&spec.inputs) {
        value += weight
            * match *source {
                RawBitSource::Port { port, bit } => raw[usize::from(port)][usize::from(bit)],
                RawBitSource::Active => active,
            };
    }
    if claim.value != claim.factor * value {
        return Err(rejected("raw GKR leaf normalization mismatch"));
    }
    Ok(())
}

fn claims(
    count: usize,
    point: Vec<E>,
    raw: &[[E; 64]],
    scales: &[E],
    map: RingMap,
) -> Result<RawWordClaims> {
    let combined = std::array::from_fn(|i| raw.iter().zip(scales).map(|(s, &a)| s[i] * a).sum());
    let ports = scales
        .iter()
        .map(|&a| {
            map.word_functional(point.clone(), a)
                .map_err(|_| invalid("raw GKR ring geometry mismatch"))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(RawWordClaims {
        count,
        target: map.target(&combined),
        ports,
    })
}

pub fn read_zero(
    layers: &[QuadraticLayer],
    count: usize,
    header: E,
    spec: &RawSpec,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<RawWordClaims> {
    spec.validate(
        layers
            .first()
            .ok_or_else(|| invalid("empty raw GKR circuit"))?
            .inputs,
    )?;
    let leaf = boolean_gkr::read_zero(layers, count, header, transcript)?;
    let normalized = boolean_gkr::read_normalization(leaf, transcript)?;
    let mut raw = vec![[E::ZERO; 64]; spec.ports];
    for slices in &mut raw {
        *slices = transcript.next_scalars(64)?.try_into().unwrap();
    }
    normalize(spec, count, &normalized, &raw)?;
    // All original raw ports are fixed before port batching or Phi.
    let scales = transcript.samples(spec.ports);
    let map = bit_bridge::read_map(transcript)?;
    claims(count, normalized.point, &raw, &scales, map)
}

#[cfg(feature = "prover")]
pub fn prove_zero(
    layers: &[QuadraticLayer],
    ports: &[&[u64]],
    header: E,
    spec: &RawSpec,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<RawWordClaims> {
    use crate::verifier::prover::{native, scalar};
    spec.validate(
        layers
            .first()
            .ok_or_else(|| invalid("empty raw GKR circuit"))?
            .inputs,
    )?;
    let input = spec.pack_input(ports)?;
    let count = input.count;
    let leaf = boolean_gkr::prove_zero(layers, &input, header, transcript)?;
    let normalized = boolean_gkr::prove_normalization(leaf, &input, transcript)?;
    let mut raw = vec![[E::ZERO; 64]; spec.ports];
    for i in 0..spec.ports {
        raw[i] = and64::weighted_slices(&[ports[i]], &[E::ONE], &normalized.point)?;
        transcript.add_scalars(&raw[i].map(native));
    }
    let scales: Vec<_> = (0..spec.ports)
        .map(|_| scalar(transcript.sample()))
        .collect();
    let map = bit_bridge::sample_map(transcript);
    claims(count, normalized.point, &raw, &scales, map)
}
