//! RS64 zerocheck for dense F64 multiplication chiplets.
//!
//! Ports a,b,c are K-valued words satisfying a·b+c=0. Unlike Boolean RS64,
//! every high pack coordinate uses a random E challenge: the Boolean-only
//! 128 fixed weights are deliberately absent. S is the standard K subspace
//! {0,..,63}, and L={64,..,127}; neither is the old AES-subfield encoding.
//!
//! This is a subprotocol. Its caller must commit the primary witness before
//! these challenges, derive the ports through the public map/layout, and bind
//! the returned word functional to that commitment in the SAME transcript.
//! A successful local verifier without that final opening is not a proof.
use crate::{E, Error, ErrorPath, ErrorType, K, Result};
use std::sync::OnceLock;

pub const LOW: usize = 6;
pub const PACK: usize = 1 << LOW;
pub const MESSAGE: usize = PACK;
pub const MAX_INSTANCES: usize = 1 << 24;
/// A product of two degree-63 interpolants has degree126; the zero-on-S
/// interpolant fixed by the message has degree at most127.
const PRODUCT_DEGREE: u128 = 127;

/// One checked terminal functional on the three original K-word ports.
/// Coordinates are little endian: six low within-pack coordinates first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordClaim {
    pub point: Vec<E>,
    pub port_weights: [E; 3],
    pub value: E,
}

impl WordClaim {
    fn empty() -> Self {
        Self {
            point: vec![],
            port_weights: [E::ZERO; 3],
            value: E::ZERO,
        }
    }

    /// Weights on a requested public prefix of one dense word port. Any
    /// omitted coordinates are public zero padding; they contribute nothing.
    pub fn weights(&self, port: usize, prefix: usize) -> Result<Vec<E>> {
        if port >= 3
            || self.point.len() >= usize::BITS as usize
            || prefix > 1usize << self.point.len()
        {
            return Err(invalid("field-chiplet terminal functional shape mismatch"));
        }
        Ok(super::weight_table::scaled_eq_prefix(
            &self.point,
            prefix,
            self.port_weights[port],
        ))
    }

    /// Expand the common equality table once for all three port weights.
    pub fn all_weights(&self, prefix: usize) -> Result<[Vec<E>; 3]> {
        if self.point.len() >= usize::BITS as usize || prefix > 1usize << self.point.len() {
            return Err(invalid("field-chiplet terminal functional shape mismatch"));
        }
        let equality = super::weight_table::scaled_eq_prefix(&self.point, prefix, E::ONE);
        Ok(std::array::from_fn(|port| {
            equality
                .iter()
                .map(|&value| super::weight_table::multiply(value, self.port_weights[port]))
                .collect()
        }))
    }
}

fn parameters(instances: usize) -> Result<usize> {
    if instances > MAX_INSTANCES {
        return Err(invalid("field-chiplet size outside experimental limits"));
    }
    Ok(if instances == 0 {
        0
    } else {
        instances.max(PACK).next_power_of_two().ilog2() as usize - LOW
    })
}

/// Lagrange weights on the standard subspace. Prefix/suffix products handle
/// challenge points in S or L without a zero denominator or a special case.
fn lagrange(domain: usize, first: usize, z: E) -> [E; PACK] {
    debug_assert!(matches!(domain, PACK | 128));
    static DERIVATIVES: OnceLock<[K; 2]> = OnceLock::new();
    let derivatives = DERIVATIVES
        .get_or_init(|| [PACK, 128].map(|n| (1..n).fold(K::ONE, |v, j| v * K(j as u64)).inv()));
    let inverse = derivatives[usize::from(domain == 128)];
    let factors: Vec<_> = (0..domain).map(|j| z + E::from(K(j as u64))).collect();
    let mut prefix = vec![E::ONE; domain + 1];
    for j in 0..domain {
        prefix[j + 1] = prefix[j] * factors[j];
    }
    let mut suffix = E::ONE;
    let mut weights = [E::ZERO; PACK];
    for j in (0..domain).rev() {
        if (first..first + PACK).contains(&j) {
            weights[j - first] = prefix[j] * suffix * inverse;
        }
        suffix *= factors[j];
    }
    weights
}

fn message_value(message: &[E], zeta: E) -> E {
    lagrange(128, PACK, zeta)
        .iter()
        .zip(message)
        .map(|(&w, &v)| w * v)
        .sum()
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, detail)
}

fn rejected(detail: &'static str) -> Error {
    Error::new(ErrorPath::Verification, ErrorType::ProofRejected, detail)
}

/// Verify the complete RS64 arithmetic reduction and return its word-opening
/// obligation. The session owning `t` must discharge that obligation to W.
pub fn verify(
    t: &mut leanvm_verifier::transcript::Transcript<'_>,
    instances: usize,
) -> Result<WordClaim> {
    let high_bits = parameters(instances)?;
    if instances == 0 {
        return Ok(WordClaim::empty());
    }
    t.grind_check(leanvm_verifier::grinding_bits(high_bits.max(1) as u128))?;
    let beta: Vec<_> = (0..high_bits).map(|_| t.sample()).collect();
    let message = t.next_scalars(MESSAGE)?;
    t.grind_check(leanvm_verifier::grinding_bits(PRODUCT_DEGREE))?;
    let zeta = t.sample();
    let mut claim = message_value(&message, zeta);
    let mut high = Vec::with_capacity(high_bits);
    for _ in 0..high_bits {
        let polynomial = t.sumcheck_round_poly(4, claim, None)?;
        let r = t.sample();
        claim = crate::transcript::poly_eval(&polynomial, r);
        high.push(r);
    }
    let operands = t.next_scalars(3)?;
    if claim != crate::transcript::eq_eval(&beta, &high) * (operands[0] * operands[1] + operands[2])
    {
        return Err(rejected("field-chiplet high-pack terminal equation"));
    }
    // All three terminal operand values were read/bound before this batching.
    let port_weights = std::array::from_fn(|_| t.sample());
    claim = (0..3).map(|j| port_weights[j] * operands[j]).sum();
    let mut low = Vec::with_capacity(LOW);
    for _ in 0..LOW {
        let polynomial = t.sumcheck_round_poly(3, claim, None)?;
        let r = t.sample();
        claim = crate::transcript::poly_eval(&polynomial, r);
        low.push(r);
    }
    let value = t.next_scalar()?;
    let interpolation = lagrange(PACK, 0, zeta);
    let weight: E = crate::transcript::eq_kernel(&low)
        .iter()
        .zip(interpolation)
        .map(|(&a, b)| a * b)
        .sum();
    if claim != weight * value {
        return Err(rejected(
            "field-chiplet low-coordinate normalization equation",
        ));
    }
    low.extend(high);
    Ok(WordClaim {
        point: low,
        port_weights,
        value,
    })
}

#[cfg(feature = "prover")]
mod prover {
    use super::*;
    use primitives::field::{F64, F128, F128Unreduced};
    use primitives::transcript::ProverState;

    fn native(value: E) -> F128 {
        F128::new(value.c0, value.c1)
    }

    fn scalar(value: F128) -> E {
        E::new(value.c0, value.c1)
    }

    /// Cached public twiddles. Only the L coset is evaluated after interpolation.
    struct CosetTransform {
        interpolation: pcs::ntt::AdditiveNttF64,
        forward: [Vec<F64>; LOW],
    }

    fn transform() -> &'static CosetTransform {
        static TRANSFORM: OnceLock<CosetTransform> = OnceLock::new();
        TRANSFORM.get_or_init(|| {
            let full = pcs::ntt::AdditiveNttF64::standard(LOW + 1);
            CosetTransform {
                interpolation: pcs::ntt::AdditiveNttF64::standard(LOW),
                forward: std::array::from_fn(|layer| {
                    (0..1usize << layer)
                        .map(|block| full.twiddle(layer + 1, (1 << layer) + block))
                        .collect()
                }),
            }
        })
    }

    fn coset(input: &[u64], pack: usize) -> [F64; PACK] {
        let mut values =
            std::array::from_fn(|i| F64(input.get(PACK * pack + i).copied().unwrap_or(0)));
        let transform = transform();
        transform.interpolation.inverse_transform(&mut values);
        for (layer, twiddles) in transform.forward.iter().enumerate() {
            let half = PACK >> (layer + 1);
            for (block, &twiddle) in values.chunks_exact_mut(2 * half).zip(twiddles) {
                let (top, bottom) = block.split_at_mut(half);
                for (top, bottom) in top.iter_mut().zip(bottom) {
                    let a = *top + *bottom * twiddle;
                    (*top, *bottom) = (a, a + *bottom);
                }
            }
        }
        values
    }

    fn message(ports: [&[u64]; 3], weights: &[F128]) -> [F128; MESSAGE] {
        let totals = parallel::fold_reduce(
            weights.len(),
            || [F128Unreduced::ZERO; MESSAGE],
            |out, pack| {
                let [a, b, c] = ports.map(|port| coset(port, pack));
                for i in 0..MESSAGE {
                    out[i] ^= weights[pack].mul_base_unreduced(a[i] * b[i] + c[i]);
                }
            },
            |mut a, b| {
                for i in 0..MESSAGE {
                    a[i] ^= b[i];
                }
                a
            },
        );
        totals.map(F128Unreduced::reduce)
    }

    fn fold_ports(ports: [&[u64]; 3], packs: usize, weights: &[F128; PACK]) -> [Vec<F128>; 3] {
        let folded = parallel::map_collect(packs, |pack| {
            std::array::from_fn::<_, 3, _>(|port| {
                (0..PACK)
                    .fold(F128Unreduced::ZERO, |sum, low| {
                        sum ^ weights[low].mul_base_unreduced(F64(ports[port]
                            .get(PACK * pack + low)
                            .copied()
                            .unwrap_or(0)))
                    })
                    .reduce()
            })
        });
        std::array::from_fn(|port| folded.iter().map(|row| row[port]).collect())
    }

    /// Cubic coefficients c0,c2,c3 for Σ w(X)(a(X)b(X)+c(X)).
    /// The running claim determines c1; the transcript never sends it.
    fn cubic(tables: &[Vec<F128>; 4]) -> [F128; 4] {
        let pairs = tables[0].len() / 2;
        let totals = parallel::fold_reduce(
            pairs,
            || [F128Unreduced::ZERO; 3],
            |out, pair| {
                let [[a0, a1], [b0, b1], [c0, c1], [w0, w1]] = tables
                    .each_ref()
                    .map(|table| [table[2 * pair], table[2 * pair + 1]]);
                let p0 = a0 * b0;
                let p1 = a1 * b1;
                let pd = (a0 + a1) * (b0 + b1);
                let u0 = p0 + c0;
                let ud = pd + p0 + p1 + c0 + c1;
                let wd = w0 + w1;
                out[0] ^= w0.mul_unreduced(u0);
                out[1] ^= w0.mul_unreduced(pd) ^ wd.mul_unreduced(ud);
                out[2] ^= wd.mul_unreduced(pd);
            },
            |mut a, b| {
                for j in 0..3 {
                    a[j] ^= b[j];
                }
                a
            },
        );
        [
            totals[0].reduce(),
            F128::ZERO,
            totals[1].reduce(),
            totals[2].reduce(),
        ]
    }

    fn bind(table: &mut Vec<F128>, r: F128) {
        *table = parallel::map_collect(table.len() / 2, |i| {
            table[2 * i] + r * (table[2 * i] + table[2 * i + 1])
        });
    }

    fn original_low(ports: [&[u64]; 3], high: &[F128], scales: [F128; 3]) -> Vec<F128> {
        let weights = primitives::multilinear::eq_table(high);
        let totals = parallel::fold_reduce(
            weights.len(),
            || [F128Unreduced::ZERO; PACK],
            |out, pack| {
                let scales = scales.map(|v| v * weights[pack]);
                for (port, &scale) in ports.iter().zip(&scales) {
                    for low in 0..PACK {
                        let word = F64(port.get(PACK * pack + low).copied().unwrap_or(0));
                        out[low] ^= scale.mul_base_unreduced(word);
                    }
                }
            },
            |mut a, b| {
                for j in 0..PACK {
                    a[j] ^= b[j];
                }
                a
            },
        );
        totals.into_iter().map(F128Unreduced::reduce).collect()
    }

    pub(super) fn prove(ps: &mut ProverState, ports: [&[u64]; 3]) -> Result<WordClaim> {
        let instances = ports[0].len();
        if ports.iter().any(|port| port.len() != instances) {
            return Err(invalid("field-chiplet port lengths disagree"));
        }
        let high_bits = parameters(instances)?;
        if instances == 0 {
            return Ok(WordClaim::empty());
        }
        ps.grind(leanvm_verifier::grinding_bits(high_bits.max(1) as u128));
        let beta = ps.sample_vec(high_bits);
        let weights = primitives::multilinear::eq_table(&beta);
        let message =
            tracing::info_span!("Word field RS64 message").in_scope(|| message(ports, &weights));
        ps.add_scalars(&message);
        ps.grind(leanvm_verifier::grinding_bits(PRODUCT_DEGREE));
        let zeta = ps.sample();
        let mu = lagrange(PACK, 0, scalar(zeta)).map(native);
        let [a, b, c] = tracing::info_span!("Word field RS64 fold")
            .in_scope(|| fold_ports(ports, weights.len(), &mu));
        let mut tables = [a, b, c, weights];
        let mut high = Vec::with_capacity(high_bits);
        {
            let _span = tracing::info_span!("Word field RS64 high rounds").entered();
            for _ in 0..high_bits {
                ps.add_round_poly(&cubic(&tables), false);
                let r = ps.sample();
                high.push(r);
                for table in &mut tables {
                    bind(table, r);
                }
            }
        }
        let values = [tables[0][0], tables[1][0], tables[2][0]];
        ps.add_scalars(&values);
        let port_weights = std::array::from_fn(|_| ps.sample());
        let mut low = tracing::info_span!("Word field RS64 normalization table")
            .in_scope(|| original_low(ports, &high, port_weights));
        let mut interpolation = mu.to_vec();
        let mut point = Vec::with_capacity(LOW + high_bits);
        {
            let _span = tracing::info_span!("Word field RS64 six normalization rounds").entered();
            for _ in 0..LOW {
                let polynomial = crate::kernels::sumcheck::product_round(&interpolation, &low);
                ps.add_round_poly(&polynomial, false);
                let r = ps.sample();
                point.push(scalar(r));
                bind(&mut interpolation, r);
                bind(&mut low, r);
            }
        }
        ps.add_scalar(low[0]);
        point.extend(high.into_iter().map(scalar));
        Ok(WordClaim {
            point,
            port_weights: port_weights.map(scalar),
            value: scalar(low[0]),
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn additive_ntt_coset_is_the_same_degree_63_polynomial() {
            let coefficients: Vec<_> = (0..PACK)
                .map(|i| K((i as u64 + 17).wrapping_mul(0x9e3779b97f4a7c15)))
                .collect();
            let evaluate = |x: u64| {
                coefficients
                    .iter()
                    .rev()
                    .fold(K::ZERO, |v, &a| v * K(x) + a)
                    .0
            };
            let values: Vec<_> = (0..PACK).map(|i| evaluate(i as u64)).collect();
            let extension = coset(&values, 0);
            for (i, value) in extension.into_iter().enumerate() {
                assert_eq!(value.0, evaluate((PACK + i) as u64));
            }
        }
    }
}

/// Produce the arithmetic reduction in the caller's already-committed session.
/// Invalid ports can produce a transcript, but cannot satisfy verification and
/// the returned opening together (up to the protocol's soundness error).
#[cfg(feature = "prover")]
pub fn prove(
    ps: &mut primitives::transcript::ProverState,
    ports: [&[u64]; 3],
) -> Result<WordClaim> {
    prover::prove(ps, ports)
}

#[cfg(all(test, feature = "prover"))]
mod tests {
    use super::*;
    use crate::Digest;
    use primitives::transcript::ProverState;

    fn domains() -> (Digest, Digest) {
        (
            Digest(keccak256::hash(b"word-field-RS64-check")),
            Digest(keccak256::hash(b"fixed-local-check-input")),
        )
    }

    #[test]
    fn interpolation_at_all_subspace_and_coset_nodes_is_exact() {
        for point in 0..128 {
            let weights = lagrange(128, PACK, E::from(K(point as u64)));
            for (i, &weight) in weights.iter().enumerate() {
                assert_eq!(weight, if point == PACK + i { E::ONE } else { E::ZERO });
            }
        }
        let zeta = E::new(0x123456789abcdef0, 0xabcdef0123456789);
        assert_eq!(lagrange(PACK, 0, zeta).iter().copied().sum::<E>(), E::ONE);
    }

    #[test]
    fn local_reduction_returns_the_actual_word_functional_at_ragged_sizes() {
        // This checks only the arithmetic subprotocol + its opening obligation.
        // The full execution protocol must authenticate that obligation to PCS.
        let (iv, public) = domains();
        for count in [0, 1, 17, 63, 64, 65, 129, 257, 1024] {
            let a: Vec<_> = (0..count)
                .map(|i| (i as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15))
                .collect();
            let b: Vec<_> = (0..count)
                .map(|i| (i as u64 + 3).wrapping_mul(0xd1b54a32d192ed03))
                .collect();
            let c: Vec<_> = a.iter().zip(&b).map(|(&a, &b)| (K(a) * K(b)).0).collect();
            let ports = [&a[..], &b[..], &c[..]];
            let mut ps = ProverState::new(iv.words(), public.words());
            let expected = prove(&mut ps, ports).unwrap();
            let proof = ps.into_proof();
            let mut t = leanvm_verifier::transcript::Transcript::new(&proof, iv, public, true);
            let claim = verify(&mut t, count).unwrap();
            t.finish().unwrap();
            assert_eq!(claim, expected);
            let value = ports.iter().enumerate().fold(E::ZERO, |sum, (port, data)| {
                sum + claim
                    .weights(port, count)
                    .unwrap()
                    .iter()
                    .zip(*data)
                    .map(|(&weight, &word)| weight * K(word))
                    .sum::<E>()
            });
            assert_eq!(claim.value, value);
            if count != 0 {
                let mut wrong = c.clone();
                wrong[count - 1] ^= 1;
                let mut ps = ProverState::new(iv.words(), public.words());
                prove(&mut ps, [&a, &b, &wrong]).unwrap();
                let proof = ps.into_proof();
                let mut t = leanvm_verifier::transcript::Transcript::new(&proof, iv, public, true);
                assert!(
                    verify(&mut t, count).is_err(),
                    "corrupt final partial-pack product must reject"
                );
            }
        }
    }
}
