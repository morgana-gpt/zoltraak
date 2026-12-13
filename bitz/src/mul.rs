//! Integer multiplication reduction. The caller must derive the seed after
//! committing the words, and authenticate the resulting binary query.
use crate::{Query, Workspace, check};
use crypto_primitives::LiftElement;
use field::{DynField as F, FieldWithDynamicModulus};
use num_traits::{ConstOne, ConstZero};
use poly::DenseMultilinearExtension;
use spartan::{OuterSumcheckProof, R1csProductMles, SumcheckProof};
use std::sync::Mutex;
pub use transcript::Proof;
use transcript::{SqueezableTranscript, build_prover, build_verifier};

const DOMAIN: &[u8] = b"zoltraak/bitz/mul256/v1";
static MODULUS: Mutex<()> = Mutex::new(());

fn shape(b: usize) -> (usize, usize) {
    let k = ((b + 10) * 3).div_ceil(5).min(24);
    (k, b + 10 - k)
}

fn weights(r: &[F], k: usize) -> Vec<u128> {
    let mut out = Vec::with_capacity(1 << k);
    for mut x in poly::eq_table(&r[..k - 6]) {
        for _ in 0..64 {
            out.push(x.lift());
            x += x;
        }
    }
    out
}

fn reconstruct(r: &[F], k: usize, rho: F, claims: [F; 3], sums: &[u128]) -> bool {
    let eq = poly::eq_table(&r[k - 6..]);
    let radix = F::from(1u128 << 64);
    let mut acc = F::ZERO;
    for (range, scale) in [(0..4, F::ONE), (4..8, rho), (8..16, rho * rho)] {
        let mut w = scale;
        for lane in range {
            let col = &sums[lane * eq.len()..(lane + 1) * eq.len()];
            acc += w * col
                .iter()
                .zip(&eq)
                .map(|(&x, &e)| F::from(x) * e)
                .sum::<F>();
            w *= radix;
        }
    }
    acc == claims[0] + rho * (claims[1] + rho * claims[2])
}

// Upstream DynField shares one process-wide modulus. Give prime-field
// work its own pool so a caller waiting on the mutex cannot starve it.
// Rayon workers can steal other proofs while waiting in install(), so
// submit from outside Rayon in that case to prevent reentrant locking.
fn with_prime<T: Send>(q: u128, f: impl FnOnce() -> T + Send) -> T {
    static POOL: std::sync::LazyLock<rayon::ThreadPool> = std::sync::LazyLock::new(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(rayon::current_num_threads().min(4))
            .build()
            .unwrap()
    });
    let run = || {
        let _guard = MODULUS.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: all DynField operations run under this guard and no
        // DynField values cross the boundary to the binary reduction.
        unsafe { F::set_modulus(q) };
        POOL.install(f)
    };
    if rayon::current_thread_index().is_some() {
        std::thread::scope(|scope| scope.spawn(run).join().unwrap())
    } else {
        run()
    }
}

/// Sixteen little-endian u64 lanes, each containing all instances.
pub fn prove(ws: &mut Workspace, seed: &[u8; 32], words: &[u64]) -> Option<(Proof, Query)> {
    if words.len() < 16 || !words.len().is_power_of_two() {
        return None;
    }
    let n = words.len() / 16;
    let b = n.ilog2() as usize;
    let (k, _) = shape(b);
    let mut ps = build_prover(DOMAIN, seed);
    ps.public_message(&(b as u64).to_le_bytes());
    let weights = with_prime(ps.squeeze_prime((128 - k) as u32), || {
        let tau: Vec<F> = (0..b).map(|_| ps.squeeze()).collect();
        let radix = F::from(1u128 << 64);
        let radix2 = radix * radix;
        let mle = |start: usize, end: usize| {
            let values = (0..n)
                .map(|i| {
                    (start..end).step_by(2).rev().fold(F::ZERO, |acc, l| {
                        let x = words[l * n + i] as u128 | ((words[(l + 1) * n + i] as u128) << 64);
                        acc * radix2 + F::from(x)
                    })
                })
                .collect();
            DenseMultilinearExtension::from_evaluations(b, values).ok()
        };
        let products = R1csProductMles {
            az: mle(0, 4)?,
            bz: mle(4, 8)?,
            cz: mle(8, 16)?,
        };
        // Upstream assumes a satisfying witness and asserts the terminal identity.
        if (0..n).any(|i| products.az[i] * products.bz[i] != products.cz[i]) {
            return None;
        }
        let out = spartan::prove_outer_sumcheck(
            &mut ps,
            F::ZERO,
            poly::make_equality_factors(&tau).ok()?,
            &products,
        )
        .ok()?;
        let p = out.proof;
        for c in p.sumcheck.round_polynomials {
            ps.hint(&c);
        }
        ps.hint(&[p.az_mle_claim, p.bz_mle_claim, p.cz_mle_claim]);
        let _: F = ps.squeeze();
        Some(weights(&out.eval_points, k))
    })?;
    let bits: Vec<_> = words
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| a as u128 | ((b as u128) << 64))
        .collect();
    let query = ws.reduce(&mut ps, &bits, &weights);
    Some((ps.finish(), query))
}

pub fn verify(seed: &[u8; 32], b: usize, proof: &Proof) -> Option<Query> {
    if b > 32 {
        return None;
    }
    let (k, s) = shape(b);
    let mut vs = build_verifier(DOMAIN, seed, proof);
    vs.public_message(&(b as u64).to_le_bytes());
    let q = vs.squeeze_prime((128 - k) as u32);
    with_prime(q, || {
        let tau: Vec<F> = (0..b).map(|_| vs.squeeze()).collect();
        let round_polynomials = (0..b).map(|_| vs.hint().ok()).collect::<Option<_>>()?;
        let claims: [F; 3] = vs.hint().ok()?;
        let [az_mle_claim, bz_mle_claim, cz_mle_claim] = claims;
        let p = OuterSumcheckProof {
            sumcheck: SumcheckProof { round_polynomials },
            az_mle_claim,
            bz_mle_claim,
            cz_mle_claim,
        };
        let r = p.verify(&mut vs, F::ZERO, &tau).ok()?.eval_points;
        let rho = vs.squeeze();
        let query = check(&mut vs, &weights(&r, k), 1 << s, q, |sums| {
            reconstruct(&r, k, rho, claims, sums)
        })?;
        vs.check_eof().ok()?;
        Some(query)
    })
}

/// Number of 16-byte transcript elements, including the outer sumcheck.
pub fn lengths(b: usize) -> (usize, usize) {
    let (k, s) = shape(b);
    ((1 << s) + k * (2 * s + k + 1), 4 * b + 3)
}

#[test]
fn integer_products() {
    for b in [0, 1, 2, 3, 6, 10] {
        let n = 1 << b;
        let mut words = vec![0; 16 * n];
        // (2^256-1)*x = (x-1)*2^256 + (2^256-x).
        for i in 0..n {
            let x = u64::MAX - i as u64;
            for l in [0, 1, 2, 3, 9, 10, 11] {
                words[l * n + i] = u64::MAX;
            }
            words[4 * n + i] = x;
            words[8 * n + i] = x.wrapping_neg();
            words[12 * n + i] = x - 1;
        }
        let (mut p, q) = prove(&mut Workspace::default(), &[9; 32], &words).unwrap();
        assert_eq!((p.narg_string.len(), p.hints.len()), {
            let (x, y) = lengths(b);
            (16 * x, 16 * y)
        });
        assert_eq!(verify(&[9; 32], b, &p), Some(q));
        assert!(verify(&[8; 32], b, &p).is_none());
        p.narg_string[0] ^= 1;
        assert!(verify(&[9; 32], b, &p).is_none());
        p.narg_string[0] ^= 1;
        p.hints.pop();
        assert!(verify(&[9; 32], b, &p).is_none());
    }
}

#[test]
fn concurrent_moduli() {
    use rayon::prelude::*;
    (0..8u8).into_par_iter().for_each(|i| {
        let words = vec![0; 16usize << i];
        let (p, q) = prove(&mut Workspace::default(), &[i; 32], &words).unwrap();
        assert_eq!(verify(&[i; 32], i as usize, &p), Some(q));
    });
}

#[test]
fn dense_limbs_and_binary_opening() {
    let mut state = 0x734e5224e5a7abc1u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut ws = Workspace::default();
    for b in [8, 4, 0, 5] {
        let n = 1 << b;
        let mut words = vec![0; 16 * n];
        for i in 0..n {
            for l in 0..8 {
                words[l * n + i] = random();
            }
            // Schoolbook reference with a 128-bit accumulator.
            for j in 0..4 {
                let mut carry = 0;
                for k in 0..4 {
                    let pos = (8 + j + k) * n + i;
                    let x = words[j * n + i] as u128 * words[(4 + k) * n + i] as u128
                        + words[pos] as u128
                        + carry;
                    words[pos] = x as u64;
                    carry = x >> 64;
                }
                words[(12 + j) * n + i] = carry as u64;
            }
        }
        let (mut p, q) = prove(&mut ws, &[1; 32], &words).unwrap();
        assert_eq!(verify(&[1; 32], b, &p).as_ref(), Some(&q));
        let mut total = crate::E::ZERO;
        for (j, word) in words.into_iter().enumerate() {
            for bit in 0..64 {
                if word >> bit & 1 == 1 {
                    let pos = j * 64 + bit;
                    total += q.row[pos % q.row.len()] * q.column[pos / q.row.len()];
                }
            }
        }
        assert_eq!(total, q.value);
        let end = p.hints.len();
        p.hints[end - 16] ^= 1;
        assert!(verify(&[1; 32], b, &p).is_none());
    }
}
