//! Separately keyed BE Keccak-f interface with 75 big-endian lane words.
//! Native rounds remain LE; the donor packing basis and terminal bits use
//! the public BE convention. The global word-affine map is unchanged.
//! No donor commitment or PCS invocation is made here.
use super::{
    bit_bridge::{self, RingMap},
    factored::ImageTerm,
    functional::Rank1Term,
    keccak_state::half_states_be as half_states,
    tiling::ChipletId,
};
use crate::{E, Error, ErrorPath, K, Result};

pub const ID: ChipletId = ChipletId(18);
pub const LANES: usize = 25;
pub const PORTS: usize = 3 * LANES;
pub const DEPTH: usize = 12;
pub const MAX_INSTANCES: usize = 1 << 20;
const SLOT_BITS: usize = 6;
const BATCHES: usize = LANES + 2;
fn invalid(message: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, message)
}
fn multiply(a: E, b: E) -> E {
    super::weight_table::multiply(a, b)
}
fn log_steps(count: usize) -> Result<usize> {
    if count > MAX_INSTANCES {
        return Err(invalid("Keccak instance count exceeds adapter limit"));
    }
    Ok(count.max(512).next_power_of_two().ilog2() as usize)
}
fn eq(point: &[E], address: usize) -> E {
    point.iter().enumerate().fold(E::ONE, |a, (bit, &r)| {
        multiply(
            a,
            if address >> bit & 1 == 0 {
                E::ONE + r
            } else {
                r
            },
        )
    })
}
/// Sum of the Boolean equality weights below a public live prefix.
fn prefix_mass(point: &[E], count: usize) -> E {
    if count == 1usize << point.len() {
        return E::ONE;
    }
    let (mut sum, mut equal) = (E::ZERO, E::ONE);
    for bit in (0..point.len()).rev() {
        if count >> bit & 1 != 0 {
            sum += multiply(equal, E::ONE + point[bit]);
            equal = multiply(equal, point[bit]);
        } else {
            equal = multiply(equal, E::ONE + point[bit]);
        }
    }
    sum
}

#[derive(Clone, Debug)]
pub struct KeccakWordClaims {
    pub count: usize,
    pub target: E,
    pub terms: Vec<ImageTerm>,
}
impl KeccakWordClaims {
    fn empty() -> Self {
        Self {
            count: 0,
            target: E::ZERO,
            terms: vec![],
        }
    }
    pub fn scaled_terms(&self, batch: E) -> Vec<ImageTerm> {
        self.terms
            .iter()
            .cloned()
            .map(|mut term| {
                match &mut term {
                    ImageTerm::Point(t) => t.scale = multiply(t.scale, batch),
                    ImageTerm::Additive { scale, .. } => *scale = multiply(*scale, batch),
                }
                term
            })
            .collect()
    }
    /// Compatibility with the existing dense functional verifier. Preferred
    /// structured transport keeps each additive map as a single descriptor.
    pub fn rank1_terms(&self, batch: E) -> Vec<Rank1Term> {
        let mut terms = vec![];
        for term in &self.terms {
            match term {
                ImageTerm::Point(t) => terms.push(Rank1Term {
                    scale: multiply(t.scale, batch),
                    ..t.clone()
                }),
                ImageTerm::Additive {
                    chiplet,
                    port,
                    scale,
                    functional,
                } => {
                    let mut point = functional.point().to_vec();
                    let scale = multiply(*scale, batch);
                    for &coefficient in functional.coefficients() {
                        if coefficient != E::ZERO {
                            terms.push(Rank1Term {
                                chiplet: *chiplet,
                                port: *port,
                                scale: multiply(scale, coefficient),
                                point: point.clone(),
                            });
                        }
                        for value in &mut point {
                            *value = value.square();
                        }
                    }
                }
            }
        }
        terms
    }
    #[cfg(feature = "prover")]
    pub fn dense_weights(&self, instances: usize) -> Result<Vec<Vec<E>>> {
        if instances > MAX_INSTANCES || instances < self.count {
            return Err(invalid(
                "Keccak dense functional count outside adapter limits",
            ));
        }
        let mut ports = vec![vec![E::ZERO; instances]; PORTS];
        for term in &self.terms {
            let (port, weights) = match term {
                ImageTerm::Point(t) => {
                    if t.chiplet != ID || usize::from(t.port) >= PORTS {
                        return Err(invalid("Keccak point term has invalid port or chiplet"));
                    }
                    (t.port, t.weights_prefix(instances)?)
                }
                ImageTerm::Additive {
                    chiplet,
                    port,
                    scale,
                    functional,
                } => {
                    if *chiplet != ID || usize::from(*port) >= PORTS {
                        return Err(invalid("Keccak additive term has invalid port or chiplet"));
                    }
                    (
                        *port,
                        functional
                            .weights_prefix(instances)
                            .map_err(|_| invalid("Keccak ring functional shape mismatch"))?
                            .into_iter()
                            .map(|x| multiply(x, *scale))
                            .collect(),
                    )
                }
            };
            for (out, value) in ports[usize::from(port)].iter_mut().zip(weights) {
                *out += value;
            }
        }
        Ok(ports)
    }
}
struct Endpoints {
    word_point: Vec<E>,
    word_value: E,
    bit_point: Vec<E>,
    slices: [E; 64],
}
fn normalize(
    count: usize,
    instance: Vec<E>,
    output: [E; LANES],
    endpoint: Endpoints,
    map: RingMap,
    batches: [E; BATCHES],
) -> Result<KeccakWordClaims> {
    let log = log_steps(count)?;
    if instance.len() != log
        || endpoint.word_point.len() != log + SLOT_BITS
        || endpoint.bit_point.len() != log + SLOT_BITS
    {
        return Err(invalid("Keccak donor endpoint dimensions disagree"));
    }
    let (mid0, out0) = half_states([0; LANES]);
    let (word_instance, word_slot) = endpoint.word_point.split_at(log);
    let (bit_instance, bit_slot) = endpoint.bit_point.split_at(log);
    let word_pad = E::ONE + prefix_mass(word_instance, count);
    let bit_pad = E::ONE + prefix_mass(bit_instance, count);
    let output_pad = E::ONE + prefix_mass(&instance, count);
    let word_slots: [E; 50] = std::array::from_fn(|slot| eq(word_slot, slot));
    let bit_slots: [E; 50] = std::array::from_fn(|slot| eq(bit_slot, slot));
    let mut corrected_word = endpoint.word_value;
    let mut corrected_slices = endpoint.slices;
    for lane in 0..LANES {
        corrected_word += multiply(word_pad, word_slots[LANES + lane]) * K(mid0[lane]);
        let padding = multiply(bit_pad, bit_slots[LANES + lane]);
        let mut bits = mid0[lane];
        while bits != 0 {
            corrected_slices[bits.trailing_zeros() as usize] += padding;
            bits &= bits - 1;
        }
    }
    let (word_batch, bit_batch) = (batches[LANES], batches[LANES + 1]);
    let mut target =
        multiply(word_batch, corrected_word) + multiply(bit_batch, map.target(&corrected_slices));
    let mut terms = Vec::with_capacity(125);
    for lane in 0..LANES {
        let corrected = output[lane] + output_pad * K(out0[lane]);
        target += multiply(batches[lane], corrected);
        terms.push(ImageTerm::Point(Rank1Term {
            chiplet: ID,
            port: (50 + lane) as u16,
            scale: batches[lane],
            point: instance.clone(),
        }));
    }
    for port in 0..50 {
        terms.push(ImageTerm::Point(Rank1Term {
            chiplet: ID,
            port: port as u16,
            scale: multiply(word_batch, word_slots[port]),
            point: word_instance.to_vec(),
        }));
        terms.push(ImageTerm::Additive {
            chiplet: ID,
            port: port as u16,
            scale: bit_batch,
            functional: map
                .word_functional(bit_instance.to_vec(), bit_slots[port])
                .map_err(|_| invalid("Keccak additive endpoint geometry mismatch"))?,
        });
    }
    Ok(KeccakWordClaims {
        count,
        target,
        terms,
    })
}

/// Read local GKR only. Every returned term must still be authenticated to W.
pub fn read(
    count: usize,
    t: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<KeccakWordClaims> {
    let log = log_steps(count)?;
    if count == 0 {
        return Ok(KeccakWordClaims::empty());
    }
    t.grind_check(leanvm_verifier::grinding_bits(log as u128))?;
    let instance = t.samples(log);
    let output: [E; LANES] = t
        .next_scalars(LANES)?
        .try_into()
        .map_err(|_| invalid("Keccak final claim has wrong width"))?;
    let openings = leanvm_verifier::keccak::verify_keccak_with_word_order(
        t,
        leanvm_verifier::keccak::KeccakShape {
            log_steps: log,
            depth: DEPTH,
        },
        &instance,
        &output,
        leanvm_verifier::keccak::KeccakWordOrder::BigEndianBytes,
    )?;
    let (word_point, word_value) = openings
        .outputs
        .ok_or_else(|| invalid("Keccak depth-12 word endpoint missing"))?;
    let endpoint = Endpoints {
        word_point,
        word_value,
        bit_point: openings.inputs.0,
        slices: openings
            .inputs
            .1
            .try_into()
            .map_err(|_| invalid("Keccak slice endpoint has wrong width"))?,
    };
    // Final lanes and both donor endpoints precede Phi and independent batches.
    let map = bit_bridge::read_map(t)?;
    let batches = std::array::from_fn(|_| t.sample());
    normalize(count, instance, output, endpoint, map, batches)
}

#[cfg(feature = "prover")]
pub fn prove(
    ports: &[&[u64]],
    ps: &mut primitives::transcript::ProverState,
) -> Result<KeccakWordClaims> {
    use primitives::{
        field::{F64, F128, F128Unreduced},
        multilinear::eq_table_serial,
    };
    fn scalar(x: F128) -> E {
        E::new(x.c0, x.c1)
    }
    if ports.len() != PORTS {
        return Err(invalid("Keccak expects 75 word ports"));
    }
    let count = ports[0].len();
    if ports.iter().any(|p| p.len() != count) {
        return Err(invalid("Keccak word ports have unequal lengths"));
    }
    let log = log_steps(count)?;
    if count == 0 {
        return Ok(KeccakWordClaims::empty());
    }
    let shape = donor::Shape::new(count, DEPTH);
    let n = shape.n();
    let (mid0, out0) = half_states([0; LANES]);
    let mut committed = vec![F64(0); 1 << shape.stack_log()];
    for slot in 0..50 {
        for (out, &word) in committed[slot * n..slot * n + count]
            .iter_mut()
            .zip(ports[slot])
        {
            *out = F64(word);
        }
        if slot >= LANES {
            committed[slot * n + count..(slot + 1) * n].fill(F64(mid0[slot - LANES]));
        }
    }
    let witness = donor::Witness::from_committed_with_word_order(
        shape,
        count,
        &committed,
        leanvm_verifier::keccak::KeccakWordOrder::BigEndianBytes,
    );
    ps.grind(leanvm_verifier::grinding_bits(log as u128));
    let instance = ps.sample_vec(log);
    let weights = eq_table_serial(&instance);
    let instance_e: Vec<_> = instance.iter().copied().map(scalar).collect();
    let pad = E::ONE + prefix_mass(&instance_e, count);
    let output: Vec<F128> = parallel::map_collect(LANES, |lane| {
        let mut value = F128Unreduced::ZERO;
        for (&word, &weight) in ports[50 + lane].iter().zip(&weights) {
            value ^= weight.mul_base_unreduced(F64(word));
        }
        let correction = pad * K(out0[lane]);
        value.reduce() + F128::new(correction.c0, correction.c1)
    });
    let output: [F128; LANES] = output
        .try_into()
        .map_err(|_| invalid("Keccak output projection width mismatch"))?;
    ps.add_scalars(&output);
    let openings = witness.prove_with_word_order(
        ps,
        &committed,
        &donor::OutputClaim {
            instance,
            lanes: output,
        },
        leanvm_verifier::keccak::KeccakWordOrder::BigEndianBytes,
    );
    drop(witness);
    drop(committed);
    drop(weights);
    let word = openings
        .outputs
        .ok_or_else(|| invalid("Keccak prover word endpoint missing"))?;
    let endpoint = Endpoints {
        word_point: word.point.into_iter().map(scalar).collect(),
        word_value: scalar(word.value),
        bit_point: openings.inputs.point.into_iter().map(scalar).collect(),
        slices: openings
            .inputs
            .slices
            .into_iter()
            .map(scalar)
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| invalid("Keccak prover slice endpoint width mismatch"))?,
    };
    let map = bit_bridge::sample_map(ps);
    let batches = std::array::from_fn(|_| scalar(ps.sample()));
    normalize(
        count,
        instance_e,
        output.map(scalar),
        endpoint,
        map,
        batches,
    )
}
