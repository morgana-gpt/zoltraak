//! Integer multiplication reduction. The caller must derive the seed after
//! committing the words, and authenticate the resulting binary query.
use crate::{Query, Workspace, check};
use field::{DynField as F, FieldWithDynamicModulus};
use num_traits::{ConstOne, ConstZero};
use poly::DenseMultilinearExtension;
use rayon::prelude::*;
use spartan::{OuterSumcheckProof, R1csProductMles, SumcheckProof};
use std::sync::Mutex;
pub use transcript::Proof;
use transcript::{Encoding, SqueezableTranscript, build_prover, build_verifier};

const DOMAIN: &[u8] = b"zoltraak/bitz/mul256/v2";
static MODULUS: Mutex<()> = Mutex::new(());

fn shape(b: usize) -> (usize, usize) {
    let k = ((b + 10) * 3).div_ceil(5).min(24);
    (k, b + 10 - k)
}

#[cfg_attr(
    feature = "profile-verifier",
    tracing::instrument(name = "BitZ weights", skip_all)
)]
fn weights(r: &[F], k: usize) -> Vec<u128> {
    let mut out = Vec::with_capacity(1 << k);
    for mut x in poly::eq_table(&r[..k - 6]) {
        for _ in 0..64 {
            // BitZ encodes the canonical representative as a little-endian u128.
            out.push(u128::from_le_bytes(
                x.encode()
                    .as_ref()
                    .try_into()
                    .expect("16-byte DynField encoding"),
            ));
            x += x;
        }
    }
    out
}

#[cfg_attr(
    feature = "profile-verifier",
    tracing::instrument(name = "BitZ reconstruction", skip_all)
)]
fn reconstruct(r: &[F], k: usize, rho: F, claims: [F; 3], sums: &[u128]) -> bool {
    let eq = poly::eq_table(&r[k - 6..]);
    let radix = F::from(1u128 << 64);
    let mut acc = F::ZERO;
    for (range, scale) in [(0..4, F::ONE), (4..8, rho), (8..16, rho * rho)] {
        let mut w = scale;
        for lane in range {
            let col = sums[lane..].iter().step_by(16);
            acc += w * col.zip(&eq).map(|(&x, &e)| F::from(x) * e).sum::<F>();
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
            .num_threads(rayon::current_num_threads().min(24))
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

// For copies of at least 1 MiB, spread the first writes over the
// independent destination chunks. The source order is unchanged.
fn copy_chunks(dst: &mut [u64], width: usize, copy: impl Fn((usize, &mut [u64])) + Sync + Send) {
    debug_assert!(dst.len().is_multiple_of(width));
    if size_of_val(dst) >= 1 << 20 && rayon::current_num_threads() > 1 {
        dst.par_chunks_exact_mut(width).enumerate().for_each(copy);
    } else {
        dst.chunks_exact_mut(width).enumerate().for_each(copy);
    }
}

/// Gather the compact commitment's lane-major power-of-two blocks into
/// one lane-major domain. The offset is determined by the block size,
/// independent of physical commitment order. Borrow a single full block.
pub fn gather<'a>(
    live: usize,
    blocks: impl IntoIterator<Item = &'a [u64]>,
) -> Option<std::borrow::Cow<'a, [u64]>> {
    use std::borrow::Cow;
    let mut blocks = blocks.into_iter();
    if live.is_power_of_two() {
        let block = blocks.next()?;
        return (block.len() == live.checked_mul(16)? && blocks.next().is_none())
            .then_some(Cow::Borrowed(block));
    }
    if live == 0 {
        return None;
    }
    let n = live.checked_next_power_of_two()?;
    let total = n.checked_mul(16)?;
    let mut spans = Vec::with_capacity(live.count_ones() as usize);
    let mut seen = 0;
    for block in blocks {
        let len = block.len() / 16;
        if !len.is_power_of_two() || len * 16 != block.len() || live & len == 0 || seen & len != 0 {
            return None;
        }
        seen |= len;
        let start = live & !(2 * len - 1);
        spans.push((start, len, block));
    }
    if seen != live {
        return None;
    }
    // Each job fills one complete lane, including every input tile.
    let mut words = vec![0; total];
    copy_chunks(&mut words, n, |(lane, dst)| {
        for &(start, len, block) in &spans {
            dst[start..start + len].copy_from_slice(&block[lane * len..][..len]);
        }
    });
    Some(Cow::Owned(words))
}

/// Sixteen little-endian u64 lanes, each containing all instances.
pub fn prove(ws: &mut Workspace, seed: &[u8; 32], words: &[u64]) -> Option<(Proof, Query)> {
    prove_padded(ws, seed, words, words.len() / 16)
}

// A single extra instance can leave almost half of every lane padded.
// Check the same suffix of every lane, distributing large scans like copies.
fn nonzero_padding(words: &[u64], n: usize, live: usize) -> bool {
    let invalid = |lane: &[u64]| lane[live..].iter().any(|&x| x != 0);
    if (n - live) * 16 * size_of::<u64>() >= 1 << 20 && rayon::current_num_threads() > 1 {
        words.par_chunks_exact(n).any(invalid)
    } else {
        words.chunks_exact(n).any(invalid)
    }
}

/// The committed prefix is followed by zero instances in each lane.
/// The padded domain uses the identical transcript as a full dense proof.
pub fn prove_padded(
    ws: &mut Workspace,
    seed: &[u8; 32],
    words: &[u64],
    live: usize,
) -> Option<(Proof, Query)> {
    if words.len() < 16 || !words.len().is_power_of_two() {
        return None;
    }
    let n = words.len() / 16;
    if live == 0 || live.checked_next_power_of_two()? != n || nonzero_padding(words, n, live) {
        return None;
    }
    let b = n.ilog2() as usize;
    let (k, _) = shape(b);
    let mut ps = build_prover(DOMAIN, seed);
    ps.public_message(&(b as u64).to_le_bytes());
    let weights = with_prime(ps.squeeze_prime((128 - k) as u32), || {
        let tau: Vec<F> = (0..b).map(|_| ps.squeeze()).collect();
        let radix = F::from(1u128 << 64);
        let radix2 = radix * radix;
        // A 256-instance job writes 4 KiB per table and leaves enough work
        // to spread even a 12k-instance batch across the prime pool.
        let instances = || (0..live).into_par_iter().with_min_len(256);
        let mle = |start: usize, end: usize| {
            let values: Vec<_> = instances()
                .map(|i| {
                    let pair = |l: usize| {
                        let x = words[l * n + i] as u128 | ((words[(l + 1) * n + i] as u128) << 64);
                        F::from(x)
                    };
                    // Start with the high pair to avoid multiplying zero.
                    (start..end - 2)
                        .step_by(2)
                        .rev()
                        .fold(pair(end - 2), |acc, l| acc * radix2 + pair(l))
                })
                .chain(rayon::iter::repeat_n(F::ZERO, n - live))
                .collect();
            DenseMultilinearExtension::from_evaluations(b, values).ok()
        };
        // The product has twice as many limbs as either operand. Build
        // all three tables inside the pool protected by with_prime.
        let (cz, (az, bz)) = rayon::join(|| mle(8, 16), || rayon::join(|| mle(0, 4), || mle(4, 8)));
        let products = R1csProductMles {
            az: az?,
            bz: bz?,
            cz: cz?,
        };
        // Upstream assumes a satisfying witness and asserts the terminal identity.
        if instances().any(|i| products.az[i] * products.bz[i] != products.cz[i]) {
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
    // Column index = 16 * instance_group + lane. Every full zero group
    // contributes exactly one word of sixteen identity nibbles per LUT.
    let stride = 1usize << (k - 6);
    let columns = 16 * live.div_ceil(stride);
    let mut bits = vec![0u128; words.len() / 2];
    let dst = bytemuck::cast_slice_mut::<u128, u64>(&mut bits);
    copy_chunks(
        &mut dst[..columns * stride],
        16 * stride,
        |(group, chunk)| {
            for (lane, col) in chunk.chunks_exact_mut(stride).enumerate() {
                let start = lane * n + group * stride;
                col.copy_from_slice(&words[start..start + stride]);
            }
        },
    );
    let query = ws.reduce_prefix(&mut ps, &bits, &weights, columns);
    Some((ps.finish(), canonical(query)))
}

// Return to the RCS bit order [bit, instance, lane].
fn canonical(mut q: Query) -> Query {
    q.column_point.rotate_left(4);
    q.column = crate::eq_table_serial(&q.column_point);
    q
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
        Some(canonical(query))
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
    // Shrink, grow past the old allocation, then shrink again. No part
    // of a previous witness may contribute to a subsequent proof.
    for b in [8, 4, 0, 5, 9, 2] {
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

#[test]
fn padded_transcript_matches_dense() {
    for live in [
        3usize, 9, 17, 33, 65, 129, 193, 257, 385, 513, 779, 1023, 2049, 8193, 16385,
    ] {
        let n = live.next_power_of_two();
        let mut w = vec![0; 16 * n];
        for i in 0..live {
            let a = (i as u64 + 1).wrapping_mul(0xcac17248567349);
            let b = !a;
            w[3 * n + i] = a;
            w[7 * n + i] = b;
            let c = a as u128 * b as u128;
            w[14 * n + i] = c as u64;
            w[15 * n + i] = (c >> 64) as u64;
        }
        let mut ws = Workspace::default();
        let (p, q) = prove_padded(&mut ws, &[23; 32], &w, live).unwrap();
        let k = shape(n.ilog2() as usize).0;
        let stride = 1 << (k - 6);
        assert_eq!(ws.0.len(), live.next_multiple_of(stride) * 128);
        let (dense, dq) = prove(&mut ws, &[23; 32], &w).unwrap();
        assert!(p == dense, "transcript mismatch for {live}");
        assert_eq!(dq, q);
        assert_eq!(verify(&[23; 32], n.ilog2() as usize, &p), Some(q));
        w[live] = 1;
        assert!(prove_padded(&mut ws, &[23; 32], &w, live).is_none());
    }
}

#[test]
fn gather_preserves_lane_order_and_padding() {
    for live in [13usize, 12289] {
        let n = live.next_power_of_two();
        let mut expected = vec![0u64; 16 * n];
        for (lane, row) in expected.chunks_exact_mut(n).enumerate() {
            for (i, x) in row[..live].iter_mut().enumerate() {
                *x = (1 + lane * n + i) as u64;
            }
        }
        // Smallest block first, so physical order differs from logical order.
        let mut blocks = Vec::new();
        let mut end = live;
        while end > 0 {
            let len = 1 << end.trailing_zeros();
            let block: Vec<_> = expected
                .chunks_exact(n)
                .flat_map(|lane| &lane[end - len..end])
                .copied()
                .collect();
            blocks.push(block);
            end -= len;
        }
        assert_eq!(
            gather(live, blocks.iter().map(Vec::as_slice))
                .unwrap()
                .as_ref(),
            expected
        );
        assert!(gather(live, blocks[1..].iter().map(Vec::as_slice)).is_none());
        assert!(gather(live, [blocks[0].as_slice(); 2]).is_none());
    }
}

#[test]
fn large_padding_is_checked_at_both_ends_of_every_lane() {
    let n = 1usize << 15;
    let live = n / 2 + 1;
    let mut words = vec![0u64; 16 * n];
    for lane in words.chunks_exact_mut(n) {
        lane[live - 1] = u64::MAX;
    }
    assert!(!nonzero_padding(&words, n, live));
    for lane in 0..16 {
        for i in [live, n - 1] {
            let offset = lane * n + i;
            words[offset] = 1;
            assert!(nonzero_padding(&words, n, live));
            words[offset] = 0;
        }
    }
}
