// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
mod simd;
mod unpacked;

use crate::{
    Digest,
    transcript::{ProofTranscript, grinding_bits},
    verifier::prover::{native, poly, prefix::challenge, scalar},
};
use leanvm_verifier::transcript::sumcheck;
use primitives::hash::positions::linear;
use simd::{Lut, V};
use std::{
    arch::x86_64::*,
    time::{Duration, Instant},
};
const IV: Digest = Digest([0x43; 32]);
const SEED: Digest = Digest([0x72; 32]);
struct Fixture {
    cache: Cache,
    output: Cache,
    depth: usize,
    log_n: usize,
}
impl Fixture {
    /// Segment index above instance bits, never inside a 16-instance pack.
    /// Use a fixed random tape so all segmentations start from identical inputs.
    fn new(log_n: usize, depth: usize) -> Self {
        assert!((9..=18).contains(&log_n) && [3, 6, 12, 24].contains(&depth));
        let blocks = 1 << (log_n - 9);
        let segments = 24 / depth;
        let mut input = vec![Vec::new(); blocks * segments];
        let mut output = input.clone();
        for g in 0..blocks {
            let mut rng = ProverState::new(IV.words(), [g as u64, 0, 0, 1]);
            let mut state: Vec<[u64; 8]> = (0..BITS)
                .map(|_| {
                    let limbs: [_; 4] = std::array::from_fn(|_| rng.sample().to_limbs());
                    limbs.as_flattened().try_into().unwrap()
                })
                .collect();
            let extract = |s: &[[u64; 8]]| -> [u64; 25] {
                std::array::from_fn(|j| (0..64).fold(0, |w, b| w | ((s[64 * j + b][0] & 1) << b)))
            };
            let mut reference = extract(&state);
            keccak256::keccak_f(&mut reference);
            for seg in 0..segments {
                let index = seg * blocks + g;
                let trace = &mut input[index];
                trace.reserve(BITS * (depth + 1));
                trace.extend_from_slice(&state);
                for step in 0..depth {
                    let start = trace.len();
                    trace.resize(start + BITS, [0; 8]);
                    let u = &mut trace[start..];
                    linear(&state, u, donor::__generic::xor8);
                    let rc = keccak256::RC[seg * depth + step];
                    for j in 0..BITS {
                        // SAFETY: the aligned vector type and plane cover 64 bytes.
                        unsafe {
                            let read =
                                |i: usize| std::mem::transmute::<[u64; 8], [__m256i; 2]>(u[i]);
                            let (a, b, c) = (read(j), read(along(j, 1)), read(along(j, 2)));
                            let mask =
                                _mm256_set1_epi64x(if j < 64 && rc >> j & 1 == 1 { -1 } else { 0 });
                            let v = std::array::from_fn(|k| {
                                _mm256_xor_si256(
                                    _mm256_xor_si256(a[k], mask),
                                    _mm256_andnot_si256(b[k], c[k]),
                                )
                            });
                            state[j] = std::mem::transmute::<[__m256i; 2], [u64; 8]>(v);
                        }
                    }
                }
                output[index] = state.clone();
            }
            assert_eq!(extract(&state), reference);
        }
        Self {
            cache: Cache { blocks: input },
            output: Cache { blocks: output },
            depth,
            log_n,
        }
    }
    fn initial(&self) -> Claim {
        let mut rng = ProverState::new(SEED.words(), IV.words());
        let point = rng.sample_vec(self.cache.written().ilog2() as usize + 9);
        let mut weights = eq_table(&rng.sample_vec(11));
        weights.truncate(BITS);
        let value = poly::dot(&weights, &at_point(&self.output, &point));
        Claim {
            point,
            weights,
            value,
            mu: [F128::ONE; 16],
        }
    }
    fn iota(&self, claim: &Claim, step: usize, packed: bool) -> F128 {
        let lo = self.log_n - if packed { 4 } else { 0 };
        let scale = if packed {
            claim.mu.iter().sum()
        } else {
            F128::ONE
        };
        let mut total = F128::ZERO;
        for (seg, w) in eq_table(&claim.point[lo..]).into_iter().enumerate() {
            let mut mask = keccak256::RC[seg * self.depth + step];
            let mut dot = F128::ZERO;
            while mask != 0 {
                dot += claim.weights[mask.trailing_zeros() as usize];
                mask &= mask - 1;
            }
            total += w * dot;
        }
        total * scale
    }
}

/// Each 64-bit slice is eight byte tables, followed by a SIMD dot over slices.
fn at_point(cache: &Cache, point: &[F128]) -> Vec<F128> {
    let lut = Lut::<8>::new(&eq_table(&point[..6]));
    let eq: Vec<_> = eq_table(&point[6..]).into_iter().map(V::splat).collect();
    let mut out = vec![F128::ZERO; BITS];
    parallel::chunks_mut(&mut out, 64, |group, part| {
        for (v, chunk) in part.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let j = 64 * group + 4 * v;
            let term = |i: usize| {
                let block = cache.state(0, i / 8);
                let x = lut.eval(std::array::from_fn(|k| {
                    block[8 * (j + k) + i % 8].to_le_bytes()
                }));
                x.mul_unreduced(eq[i])
            };
            let mut acc = term(0);
            for i in 1..eq.len() {
                acc ^= term(i);
            }
            *chunk = acc.reduce().to_array();
        }
    });
    out
}

fn initial_claim(input: &Claim, packed: bool) -> Claim {
    let mut c = input.clone();
    if packed {
        c.mu = eq_table(&c.point[..4]).try_into().unwrap();
        c.point.drain(..4);
    }
    c
}

enum Engine {
    Packed(Scratch),
    Skip(usize, unpacked::Tables),
}
struct Run {
    proof: Vec<u8>,
    layers: Duration,
    total: Duration,
}
impl Engine {
    fn prove(&mut self, f: &Fixture, input: &Claim) -> Run {
        let start = Instant::now();
        let mut ps = ProverState::new(IV.words(), SEED.words());
        let packed = matches!(self, Self::Packed(_));
        let mut claim = initial_claim(input, packed);
        ps.add_scalar(claim.value);
        for step in (0..f.depth).rev() {
            claim.value += f.iota(&claim, step, packed);
            claim = match self {
                Self::Packed(s) => prove_layer(&mut ps, &f.cache, s, step, &claim, challenge),
                Self::Skip(c, s) => unpacked::layer(*c, &mut ps, &f.cache, s, step, &claim),
            };
        }
        let layers = start.elapsed();
        // Normalize both to one input MLE claim, including RMFE's four extra variables.
        let (mut weights, mut data) = if packed {
            let mut weights = Vec::with_capacity(BITS * 16);
            let mu: [_; 4] = std::array::from_fn(|j| V::load(&claim.mu.as_chunks::<4>().0[j]));
            for w in claim.weights {
                for &m in &mu {
                    weights.extend((m * V::splat(w)).to_array());
                }
            }
            (weights, at_packs(&f.cache, &claim.point).into_flattened())
        } else {
            (claim.weights, at_point(&f.cache, &claim.point))
        };
        let n = data.len().next_power_of_two();
        weights.resize(n, F128::ZERO);
        data.resize(n, F128::ZERO);
        let (_, _, value) = poly::product(&mut ps, weights, data);
        ps.add_scalar(value);
        let proof = ps.into_proof();
        Run {
            proof,
            layers,
            total: start.elapsed(),
        }
    }
}

/// Independent replay through the verifier's transcript, outside the timer.
/// Check the final evaluation directly on the witness, without using either
/// prover opening routine.
fn verify(f: &Fixture, input: &Claim, packed: bool, proof: &[u8]) {
    let mut t = ProofTranscript::new(proof, IV, SEED, true);
    assert_eq!(native(t.next_scalar().unwrap()), input.value);
    let mut c = initial_claim(input, packed);
    for step in (0..f.depth).rev() {
        let mut val = c.value + f.iota(&c, step, packed);
        let mut kappa = F128::ONE;
        if packed {
            let poly = t.next_scalars(PRODUCT_BITS).unwrap();
            let projection = crate::verifier::rmfe::projection_weights(&c.mu.map(scalar));
            assert_eq!(native(crate::transcript::dot(&projection, &poly)), val);
            t.grind_check(grinding_bits((PRODUCT_BITS - 1) as u128))
                .unwrap();
            let s = t.sample();
            val = poly_eval(&poly.into_iter().map(native).collect::<Vec<_>>(), native(s));
            c.mu = crate::verifier::rmfe::embedding_weights(s).map(native);
            kappa = c.mu.iter().sum();
        }
        let eqs = c.point.iter().map(|&v| Some(scalar(v))).collect::<Vec<_>>();
        let (point, v) = sumcheck(&mut t, scalar(val), 3, &eqs).unwrap();
        c.point = point.into_iter().map(native).collect();
        let (pos, v) = sumcheck(&mut t, v, 4, &[None; 11]).unwrap();
        let eq = eq_table(&pos.into_iter().map(native).collect::<Vec<_>>());
        let [a, b, d] = std::array::from_fn(|_| native(t.next_scalar().unwrap()));
        assert_eq!(
            native(v),
            poly::dot(&eq[..BITS], &c.weights) * (kappa * a + (kappa + b) * d),
            "depth {step}, packed={packed}"
        );
        t.grind_check(grinding_bits(2)).unwrap();
        let beta = native(t.sample());
        c.value = a + beta * (b + beta * d);
        let mut w = vec![F128::ZERO; BITS];
        for j in 0..BITS {
            w[j] += eq[j];
            w[along(j, 1)] += beta * eq[j];
            w[along(j, 2)] += beta.square() * eq[j];
        }
        c.weights = linear_transpose(&w);
    }
    let low = if packed { 4 } else { 0 };
    let (p, v) = sumcheck(&mut t, scalar(c.value), 3, &vec![None; 11 + low]).unwrap();
    let p: Vec<_> = p.into_iter().map(native).collect();
    let wires = eq_table(&p[low..]);
    let scale = if packed {
        poly::dot(&eq_table(&p[..low]), &c.mu)
    } else {
        F128::ONE
    };
    let x = native(t.next_scalar().unwrap());
    assert_eq!(native(v), scale * poly::dot(&wires[..BITS], &c.weights) * x);
    t.finish().unwrap();
    let point = [&p[..low], &c.point].concat();
    let eq = eq_table(&point);
    let mut direct = F128Unreduced::ZERO;
    // Untimed oracle: iterate the set bits rather than using the prover LUTs.
    for (j, &w) in wires[..BITS].iter().enumerate() {
        let mut acc = F128::ZERO;
        for g in 0..f.cache.written() {
            for (k, &bits) in words(f.cache.state(0, g), j).iter().enumerate() {
                let mut m = bits;
                while m != 0 {
                    acc += eq[512 * g + 64 * k + m.trailing_zeros() as usize];
                    m &= m - 1;
                }
            }
        }
        direct ^= acc.mul_unreduced(w);
    }
    assert_eq!(x, direct.reduce());
}

fn compare(log: usize, depth: usize, reps: usize, c: usize) -> Vec<u8> {
    let f = Fixture::new(log, depth);
    let input = f.initial();
    let mut engines = [
        Engine::Packed(Scratch::new(f.cache.written())),
        Engine::Skip(c, unpacked::Tables::new(f.cache.written(), c)),
    ];
    let reference: [_; 2] = std::array::from_fn(|i| {
        let run = engines[i].prove(&f, &input);
        verify(&f, &input, i == 0, &run.proof);
        run.proof
    });
    // Restore both engines' working sets after the independent oracle.
    if reps > 0 {
        for id in [1, 0] {
            assert_eq!(engines[id].prove(&f, &input).proof, reference[id]);
        }
    }
    for i in 0..reps {
        // AB/BA crossover. Compare every timed proof to its verified warmup.
        for j in 0..2 {
            let id = j ^ (i % 2);
            let run = engines[id].prove(&f, &input);
            assert_eq!(run.proof, reference[id]);
            println!(
                "chi,{},{log},{depth},{i},{j},{},{},{},{}",
                parallel::num_threads(),
                ["rmfe", "skip"][id],
                run.layers.as_nanos(),
                run.total.as_nanos(),
                run.proof.len()
            );
        }
    }
    reference.into_iter().next_back().unwrap()
}

#[test]
fn checked_reductions() {
    for (log, depth) in [(9, 24), (10, 12), (9, 6), (10, 3)] {
        let a = compare(log, depth, 0, 4);
        for c in [5, 6] {
            assert_eq!(a, compare(log, depth, 0, c));
        }
    }
}

#[test]
#[ignore = "run with scripts/bench_chi.py"]
fn bench_chi() {
    let arg = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.into());
    parallel::set_num_threads(arg("CHI_THREADS", "1").parse().unwrap());
    let reps: usize = arg("CHI_REPS", "10").parse().unwrap();
    assert!(reps > 0 && reps.is_multiple_of(2));
    for log in arg("CHI_LOG", "10,12,14").split(',') {
        for depth in arg("CHI_DEPTH", "3,12,24").split(',') {
            compare(
                log.parse().unwrap(),
                depth.parse().unwrap(),
                reps,
                arg("CHI_SKIP", "4").parse().unwrap(),
            );
        }
    }
}
