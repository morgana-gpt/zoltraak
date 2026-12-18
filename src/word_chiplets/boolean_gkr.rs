//! Sparse, homogeneous quadratic layers for local Boolean chiplet circuits.
//!
//! Circuit values are packed across invocations, only inside this module's
//! local chiplet workspace. They are not additional committed execution words.
//! A reverse GKR reduction must finish at the caller's authenticated raw words.
use crate::error::ErrorType;
use crate::transcript::{dot, eq_eval, eq_index, eq_kernel, grinding_bits, poly_eval};
use crate::verifier::rs64;
use crate::{E, Error, ErrorPath, Result};

/// A GF(2)-linear form on the preceding layer. Terms are canonical XOR indices.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LinearBits {
    pub terms: Vec<u16>,
}

impl LinearBits {
    pub fn new(terms: impl IntoIterator<Item = u16>) -> Self {
        let mut terms: Vec<_> = terms.into_iter().collect();
        terms.sort_unstable();
        let mut out = Vec::with_capacity(terms.len());
        let mut i = 0;
        while i < terms.len() {
            let start = i;
            while i < terms.len() && terms[i] == terms[start] {
                i += 1;
            }
            if (i - start) % 2 != 0 {
                out.push(terms[start]);
            }
        }
        Self { terms: out }
    }

    pub fn wire(index: u16) -> Self {
        Self { terms: vec![index] }
    }

    pub fn xor(&self, other: &Self) -> Self {
        Self::new(self.terms.iter().chain(&other.terms).copied())
    }

    fn valid(&self, inputs: usize) -> bool {
        self.terms.iter().all(|&i| usize::from(i) < inputs)
            && self.terms.windows(2).all(|pair| pair[0] < pair[1])
    }

    fn at(&self, words: &[Vec<u64>], pack: usize) -> u64 {
        self.terms
            .iter()
            .fold(0, |out, &i| out ^ words[usize::from(i)][pack])
    }
}

/// One output bit: left(inputs) * right(inputs) + linear(inputs), over GF(2).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuadraticGate {
    pub left: LinearBits,
    pub right: LinearBits,
    pub linear: LinearBits,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuadraticLayer {
    pub inputs: usize,
    pub gates: Vec<QuadraticGate>,
}

impl QuadraticLayer {
    pub fn validate(&self) -> Result<()> {
        if self.inputs == 0
            || self.inputs > usize::from(u16::MAX)
            || self.gates.is_empty()
            || self.gates.len() > usize::from(u16::MAX)
        {
            return Err(invalid("local Boolean layer width outside u16 bounds"));
        }
        for gate in &self.gates {
            if !gate.left.valid(self.inputs)
                || !gate.right.valid(self.inputs)
                || !gate.linear.valid(self.inputs)
            {
                return Err(invalid("noncanonical local Boolean wiring"));
            }
        }
        Ok(())
    }

    pub fn products(&self) -> usize {
        self.gates
            .iter()
            .filter(|g| !g.left.terms.is_empty() && !g.right.terms.is_empty())
            .count()
    }

    /// Transpose one local wiring map. Coefficients remain in E; no challenge
    /// is truncated to a base-field word or moved through a bit transformation.
    pub fn transpose(&self, gate_weights: &[E], mixture: [E; 3]) -> Result<Vec<E>> {
        self.validate()?;
        if gate_weights.len() != self.gates.len() {
            return Err(invalid("local Boolean transpose width mismatch"));
        }
        let mut out = vec![E::ZERO; self.inputs];
        for (gate, &weight) in self.gates.iter().zip(gate_weights) {
            for (form, scale) in [&gate.left, &gate.right, &gate.linear]
                .into_iter()
                .zip(mixture)
            {
                let contribution = weight * scale;
                for &index in &form.terms {
                    out[usize::from(index)] += contribution;
                }
            }
        }
        Ok(out)
    }

    #[cfg(feature = "prover")]
    pub fn evaluate(&self, input: &PackedBits) -> Result<PackedBits> {
        self.validate()?;
        input.validate()?;
        if input.words.len() != self.inputs {
            return Err(invalid("local Boolean layer input width mismatch"));
        }
        Ok(PackedBits {
            count: input.count,
            words: parallel::map_collect(self.gates.len(), |i| {
                let gate = &self.gates[i];
                (0..input.count.div_ceil(64))
                    .map(|pack| {
                        (gate.left.at(&input.words, pack) & gate.right.at(&input.words, pack))
                            ^ gate.linear.at(&input.words, pack)
                    })
                    .collect()
            }),
        })
    }
}

/// One Boolean wire per row, with 64 invocations packed into each machine word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedBits {
    pub count: usize,
    pub words: Vec<Vec<u64>>,
}

impl PackedBits {
    pub fn validate(&self) -> Result<()> {
        if self.count == 0
            || self.count > 1 << 24
            || self.words.is_empty()
            || self.words.len() > usize::from(u16::MAX)
        {
            return Err(invalid("local Boolean witness dimensions outside limits"));
        }
        let packs = self.count.div_ceil(64);
        let tail = self.count % 64;
        for row in &self.words {
            if row.len() != packs || tail != 0 && row[packs - 1] >> tail != 0 {
                return Err(invalid("local Boolean witness has invalid zero padding"));
            }
        }
        Ok(())
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}

fn rejected(detail: &'static str) -> Error {
    Error::new(ErrorPath::Verification, ErrorType::ProofRejected, detail)
}

/// Weighted claim on one local circuit state. The low six invocation bits
/// carry arbitrary interpolation weights; `point` addresses the higher packs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BitClaim {
    pub value: E,
    pub mu: [E; 64],
    pub point: Vec<E>,
    pub wire_weights: Vec<E>,
}

/// After the six low invocation coordinates have been normalized, the caller
/// checks `value = factor * sum_i wire_weights[i] * raw_slice[i]`. No division
/// by a potentially zero interpolation weight is used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NormalizedClaim {
    pub value: E,
    pub factor: E,
    pub point: Vec<E>,
    pub wire_weights: Vec<E>,
}

fn circuit_dimensions(layers: &[QuadraticLayer], count: usize) -> Result<(usize, usize)> {
    if count == 0 || count > 1 << 24 || layers.is_empty() || layers.len() > 64 {
        return Err(invalid("local GKR dimensions outside experimental limits"));
    }
    let mut width = layers[0].inputs;
    for layer in layers {
        layer.validate()?;
        if layer.inputs != width {
            return Err(invalid("local GKR layer widths do not match"));
        }
        width = layer.gates.len();
    }
    let pack_bits = count.next_power_of_two().ilog2().saturating_sub(6) as usize;
    Ok((pack_bits, width.next_power_of_two().ilog2() as usize))
}

/// Reduce a fixed circuit's all-zero output claim to its input bits. The
/// caller's public statement must bind the circuit, count, role and layout.
pub fn read_zero(
    layers: &[QuadraticLayer],
    count: usize,
    header: E,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<BitClaim> {
    let (pack_bits, output_bits) = circuit_dimensions(layers, count)?;
    if transcript.next_scalar()? != header {
        return Err(rejected("local GKR role header mismatch"));
    }
    transcript.grind_check(grinding_bits((6 + pack_bits + output_bits) as u128))?;
    let mu: [E; 64] = eq_kernel(&transcript.samples(6)).try_into().unwrap();
    let point = transcript.samples(pack_bits);
    let mut wire_weights = eq_kernel(&transcript.samples(output_bits));
    wire_weights.truncate(layers.last().unwrap().gates.len());
    let mut claim = BitClaim {
        value: E::ZERO,
        mu,
        point,
        wire_weights,
    };
    for layer in layers.iter().rev() {
        if layer.products() == 0 {
            claim.wire_weights =
                layer.transpose(&claim.wire_weights, [E::ZERO, E::ZERO, E::ONE])?;
            continue;
        }
        let values: [E; 128] = transcript.next_scalars(128)?.try_into().unwrap();
        if dot(&claim.mu, &values[..64]) != claim.value {
            return Err(rejected("local GKR nonzero-claim RS samples mismatch"));
        }
        transcript.grind_check(grinding_bits(127))?;
        let zeta = transcript.sample();
        let mut value = rs64::evaluate_all(&values, zeta);
        let position_bits = layer.gates.len().next_power_of_two().ilog2() as usize;
        let mut point = Vec::with_capacity(pack_bits + position_bits);
        for _ in 0..pack_bits + position_bits {
            let polynomial = transcript.sumcheck_round_poly(4, value, None)?;
            let r = transcript.sample();
            value = poly_eval(&polynomial, r);
            point.push(r);
        }
        let terminal: [E; 3] = transcript.next_scalars(3)?.try_into().unwrap();
        let positions = &point[pack_bits..];
        let gate_weights: Vec<_> = (0..layer.gates.len())
            .map(|i| eq_index(positions, i))
            .collect();
        let weight =
            eq_eval(&claim.point, &point[..pack_bits]) * dot(&claim.wire_weights, &gate_weights);
        if value != weight * (terminal[0] * terminal[1] + terminal[2]) {
            return Err(rejected("local GKR cubic terminal mismatch"));
        }
        let mixture: [E; 3] = transcript.samples(3).try_into().unwrap();
        claim = BitClaim {
            value: dot(&mixture, &terminal),
            mu: rs64::weights(zeta),
            point: point[..pack_bits].to_vec(),
            wire_weights: layer.transpose(&gate_weights, mixture)?,
        };
    }
    Ok(claim)
}

pub fn read_normalization(
    claim: BitClaim,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<NormalizedClaim> {
    let mut weights = claim.mu.to_vec();
    let mut value = claim.value;
    let mut point = Vec::with_capacity(6);
    for _ in 0..6 {
        let polynomial = transcript.sumcheck_round_poly(3, value, None)?;
        let r = transcript.sample();
        point.push(r);
        value = poly_eval(&polynomial, r);
        for i in 0..weights.len() / 2 {
            weights[i] = weights[2 * i] + r * (weights[2 * i] + weights[2 * i + 1]);
        }
        weights.truncate(weights.len() / 2);
    }
    point.extend(claim.point);
    Ok(NormalizedClaim {
        value,
        factor: weights[0],
        point,
        wire_weights: claim.wire_weights,
    })
}

/// Prove the fixed circuit by reverse layered GKR. All internal witness states
/// are deterministic evaluations; no unconstrained auxiliary state is admitted.
#[cfg(feature = "prover")]
pub fn prove_zero(
    layers: &[QuadraticLayer],
    input: &PackedBits,
    header: E,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<BitClaim> {
    use crate::verifier::prover::{native, rs64 as kernels, scalar};
    use primitives::field::F128;
    use primitives::multilinear::eq_table;
    let (pack_bits, output_bits) = circuit_dimensions(layers, input.count)?;
    input.validate()?;
    if input.words.len() != layers[0].inputs {
        return Err(invalid("local GKR input wire width mismatch"));
    }
    let mut states = vec![std::borrow::Cow::Borrowed(input)];
    for layer in layers {
        let next = layer.evaluate(states.last().unwrap().as_ref())?;
        states.push(std::borrow::Cow::Owned(next));
    }
    transcript.add_scalar(native(header));
    transcript.grind(grinding_bits((6 + pack_bits + output_bits) as u128));
    let low: Vec<_> = (0..6).map(|_| transcript.sample()).collect();
    let mu = eq_table(&low)
        .into_iter()
        .map(scalar)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let point = (0..pack_bits)
        .map(|_| scalar(transcript.sample()))
        .collect();
    let top: Vec<_> = (0..output_bits).map(|_| transcript.sample()).collect();
    let mut wire_weights: Vec<_> = eq_table(&top).into_iter().map(scalar).collect();
    wire_weights.truncate(layers.last().unwrap().gates.len());
    let mut claim = BitClaim {
        value: E::ZERO,
        mu,
        point,
        wire_weights,
    };
    for (level, layer) in layers.iter().enumerate().rev() {
        if layer.products() == 0 {
            claim.wire_weights =
                layer.transpose(&claim.wire_weights, [E::ZERO, E::ZERO, E::ONE])?;
            continue;
        }
        let prior = &states[level];
        let next = &states[level + 1];
        let packs = prior.count.div_ceil(64);
        let operands: [Vec<Vec<u64>>; 3] = std::array::from_fn(|port| {
            parallel::map_collect(layer.gates.len(), |i| {
                let gate = &layer.gates[i];
                let form = [&gate.left, &gate.right, &gate.linear][port];
                (0..packs).map(|pack| form.at(&prior.words, pack)).collect()
            })
        });
        let rows: Vec<_> = (0..layer.gates.len())
            .map(|row| kernels::Operands {
                component: 0,
                row,
                words: std::array::from_fn(|j| operands[j][row].as_slice()),
            })
            .collect();
        let row_weights: Vec<_> = claim.wire_weights.iter().copied().map(native).collect();
        let pack_weights = eq_table(&claim.point.iter().copied().map(native).collect::<Vec<_>>());
        let output_rows: Vec<_> = next
            .words
            .iter()
            .zip(&row_weights)
            .map(|(bits, &scale)| (scale, bits.as_slice()))
            .collect();
        let on_s = kernels::normalize(&output_rows, &pack_weights);
        let on_l = tracing::info_span!("Local GKR weighted RS64 message")
            .in_scope(|| kernels::message_weighted(&rows, &row_weights, &pack_weights));
        transcript.add_scalars(&on_s);
        transcript.add_scalars(&on_l);
        transcript.grind(grinding_bits(127));
        let zeta = scalar(transcript.sample());
        let mu = rs64::weights(zeta);
        let folded = kernels::fold(&rows, &mu.map(native));
        drop(rows);
        drop(operands);
        let position_domain = layer.gates.len().next_power_of_two();
        let pack_domain = 1usize << pack_bits;
        let cells = position_domain
            .checked_mul(pack_domain)
            .ok_or_else(|| invalid("local GKR field table overflow"))?;
        let table = parallel::map_collect(cells, |i| {
            let row = i / pack_domain;
            let pack = i % pack_domain;
            if row < layer.gates.len() {
                let abc = folded[row].get(pack).copied().unwrap_or([F128::ZERO; 3]);
                [
                    row_weights[row] * pack_weights[pack],
                    abc[0],
                    abc[1],
                    abc[2],
                ]
            } else {
                [F128::ZERO; 4]
            }
        });
        drop(folded);
        let (point, terminal_row) = super::and64::prove_products(table, transcript);
        let terminal: [F128; 3] = terminal_row[1..].try_into().unwrap();
        transcript.add_scalars(&terminal);
        let mixture: [E; 3] = std::array::from_fn(|_| scalar(transcript.sample()));
        let position_point: Vec<_> = point[pack_bits..].iter().copied().map(scalar).collect();
        let gate_weights: Vec<_> = (0..layer.gates.len())
            .map(|i| eq_index(&position_point, i))
            .collect();
        claim = BitClaim {
            value: dot(&mixture, &terminal.map(scalar)),
            mu,
            point: point[..pack_bits].iter().copied().map(scalar).collect(),
            wire_weights: layer.transpose(&gate_weights, mixture)?,
        };
    }
    Ok(claim)
}

#[cfg(feature = "prover")]
pub fn prove_normalization(
    claim: BitClaim,
    input: &PackedBits,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<NormalizedClaim> {
    use crate::verifier::prover::{native, rs64 as kernels, scalar};
    use primitives::multilinear::eq_table;
    if input.words.len() != claim.wire_weights.len() {
        return Err(invalid("local GKR leaf wire width mismatch"));
    }
    let packs = eq_table(&claim.point.iter().copied().map(native).collect::<Vec<_>>());
    let rows: Vec<_> = input
        .words
        .iter()
        .zip(&claim.wire_weights)
        .map(|(bits, &weight)| (native(weight), bits.as_slice()))
        .collect();
    let mut values = kernels::normalize(&rows, &packs);
    let mut weights = claim.mu.map(native).to_vec();
    let mut point = Vec::with_capacity(6);
    for _ in 0..6 {
        let polynomial = crate::kernels::sumcheck::product_round(&weights, &values);
        transcript.add_round_poly(&polynomial, false);
        let r = transcript.sample();
        point.push(scalar(r));
        for table in [&mut values, &mut weights] {
            for i in 0..table.len() / 2 {
                table[i] = table[2 * i] + r * (table[2 * i] + table[2 * i + 1]);
            }
            table.truncate(table.len() / 2);
        }
    }
    point.extend(claim.point);
    Ok(NormalizedClaim {
        value: scalar(values[0] * weights[0]),
        factor: scalar(weights[0]),
        point,
        wire_weights: claim.wire_weights,
    })
}
