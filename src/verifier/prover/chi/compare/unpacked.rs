// SPDX-License-Identifier: Apache-2.0
//! AVX2 version of recursion.fast #256's unpacked GKR (3ef32e7f).
//! Start from the four-variable skip and streaming quad. Also benchmark
//! extending one or two more dimensions before switching to field values.
//! The witness is Zoltraak's 512-bit cache.
use super::{
    simd::{Lut, Sum, V, planes},
    *,
};
use crate::verifier::prover::prefix::challenge;
use std::arch::x86_64::*;
const WIDTH: usize = BITS / 4;
type Row = [V; WIDTH];

/// Positions at infinity take a difference in each operand, so only
/// the homogeneous quadratic part of chi contributes there.
const BINARY: [bool; TERNARY] = {
    let mut flags = [false; TERNARY];
    let mut t = 0;
    while t < TERNARY {
        flags[t] = (t % 3 != 2) && (t / 3 % 3 != 2) && (t / 9 % 3 != 2) && (t / 27 != 2);
        t += 1;
    }
    flags
};

/// Extend 16 masks to 81 in place, inserting the difference after each pair.
/// Process dimensions in descending order so writes never clobber unread inputs.
#[inline(always)]
fn extend(wires: &[[u64; 8]]) -> [__m256i; TERNARY] {
    // SAFETY: this module requires AVX2.
    unsafe {
        let mut a = [_mm256_setzero_si256(); TERNARY];
        a[..16].copy_from_slice(&planes(wires));
        for (stride, groups) in [(8, 1), (4, 3), (2, 9), (1, 27)] {
            for g in (0..groups).rev() {
                for k in 0..stride {
                    let i = 2 * g * stride + k;
                    let (lo, hi) = (a[i], a[i + stride]);
                    let j = 3 * g * stride + k;
                    a[j + 2 * stride] = _mm256_xor_si256(lo, hi);
                    a[j + stride] = hi;
                    a[j] = lo;
                }
            }
        }
        a
    }
}

/// A word starts with 32 evaluations at the low four ternary digits.
/// For C=5, even/odd bits are choices of coordinate 4. For C=6, every
/// nibble holds four choices of coordinates 4 and 5. The extra products
/// of differences fill one or two more groups of masks. See index() below.
#[inline(always)]
fn chi_masks<const C: usize>(expanded: &[[__m256i; TERNARY]; 5], x: usize) -> [__m256i; 192] {
    // SAFETY: these register operations only require AVX2.
    unsafe {
        let mut masks = [_mm256_setzero_si256(); 192];
        for t in 0..TERNARY {
            let b = expanded[(x + 1) % 5][t];
            let c = expanded[(x + 2) % 5][t];
            masks[t] = if BINARY[t] {
                _mm256_xor_si256(expanded[x][t], _mm256_andnot_si256(b, c))
            } else {
                _mm256_and_si256(b, c)
            };
            if C > 4 {
                let diff = |a| _mm256_xor_si256(a, _mm256_srli_epi32::<1>(a));
                let (u, v) = (diff(b), diff(c));
                let q = _mm256_and_si256(_mm256_and_si256(u, v), _mm256_set1_epi32(0x55555555));
                if C == 5 {
                    let dst = &mut masks[TERNARY + t / 2];
                    *dst = _mm256_or_si256(
                        *dst,
                        if t % 2 == 0 {
                            q
                        } else {
                            _mm256_slli_epi32::<1>(q)
                        },
                    );
                } else {
                    let diff2 = |a| _mm256_xor_si256(a, _mm256_srli_epi32::<2>(a));
                    let r = _mm256_and_si256(diff2(b), diff2(c));
                    let r = _mm256_or_si256(
                        _mm256_slli_epi32::<1>(_mm256_and_si256(r, _mm256_set1_epi32(0x11111111))),
                        _mm256_slli_epi32::<2>(_mm256_and_si256(r, _mm256_set1_epi32(0x22222222))),
                    );
                    masks[TERNARY + t] = _mm256_or_si256(q, r);
                    let both = _mm256_and_si256(
                        _mm256_and_si256(diff2(u), diff2(v)),
                        _mm256_set1_epi32(0x11111111),
                    );
                    let dst = &mut masks[2 * TERNARY + t / 4];
                    *dst = _mm256_or_si256(
                        *dst,
                        _mm256_sllv_epi32(both, _mm256_set1_epi32((t % 4) as i32)),
                    );
                }
            }
        }

        masks
    }
}

/// Invert chi_masks packing. The high ternary digits come in three
/// classes: binary, one infinity, or two infinities.
fn index<const C: usize>(slot: usize, phase: usize) -> usize {
    match (C, slot / TERNARY) {
        (_, 0) => slot + TERNARY * [0, 1, 3, 4][phase],
        (5, 1) => 2 * TERNARY + 2 * (slot - TERNARY) + phase,
        (6, 1) => slot - TERNARY + TERNARY * [2, 6, 5, 7][phase],
        (6, 2) => 8 * TERNARY + 4 * (slot - 2 * TERNARY) + phase,
        _ => unreachable!(),
    }
}

/// Bucket the chi masks by bytes of the 1600 wire weights. The transpose
/// turns these into 3^C x (512 >> C) field elements per cache block.
/// Only those elements need carry-less products with the instance weights.
fn svo<const C: usize>(cache: &Cache, depth: usize, claim: &Claim) -> Vec<F128> {
    let groups = Groups::new(&claim.weights);
    let eq = eq_table(&claim.point[C..]);
    let n = 1 << (9 - C);
    let count = 3usize.pow(C as u32);
    let slots = (count * n).div_ceil(32);
    const SLOTS: usize = PART_WORDS * 2; // 48 u32 masks per Part
    parallel::map_reduce_with_state(
        cache.written(),
        || {
            (
                vec![Part::ZERO; slots.div_ceil(SLOTS) * BITS],
                Box::new([Part::ZERO; 128]),
            )
        },
        || vec![F128::ZERO; count],
        |(payload, rows), acc, block| {
            let raw = cache.state(depth + 1, block).as_chunks::<8>().0;
            for base in (0..BITS).step_by(320) {
                for z in (0..64).step_by(8) {
                    let expanded: [_; 5] = std::array::from_fn(|x| {
                        let j = base + 64 * x + z;
                        extend(&raw[j..j + 8])
                    });
                    for x in 0..5 {
                        let masks = chi_masks::<C>(&expanded, x);
                        for start in (0..slots).step_by(8) {
                            let m = simd::transpose(masks[start..].first_chunk().copied().unwrap());
                            let j = (start / SLOTS) * BITS + base + x * 64 + z;
                            for (part, v) in payload[j..j + 8].iter_mut().zip(m) {
                                // SAFETY: each store covers four words and the
                                // offset is a multiple of four below PART_WORDS.
                                unsafe {
                                    _mm256_storeu_si256(
                                        part.0.as_mut_ptr().add(start % SLOTS / 2).cast(),
                                        v,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            for (chunk, data) in payload.as_chunks::<BITS>().0.iter().enumerate() {
                groups.add_rows(data, rows);
                for p in (0..SLOTS).step_by(2) {
                    let t = chunk * SLOTS + p;
                    if t >= slots {
                        break;
                    }
                    let mut cols: [[u64; 64]; 2] =
                        std::array::from_fn(|h| std::array::from_fn(|i| rows[64 * h + i].0[p / 2]));
                    for col in &mut cols {
                        transpose64(col);
                    }
                    for k in 0..2.min(slots - t) {
                        let slot = t + k;
                        for phase in 0..32 / n {
                            let index = index::<C>(slot, phase);
                            if index >= count {
                                continue;
                            }
                            let mut dot = Sum::ZERO;
                            for i in (0..n).step_by(4) {
                                let v = V::load(&std::array::from_fn(|j| {
                                    let a = 32 * k + (i + j) * (32 / n) + phase;
                                    F128::new(cols[0][a], cols[1][a])
                                }));
                                dot ^=
                                    v.mul_sum(V::load(eq[n * block + i..].first_chunk().unwrap()));
                            }
                            acc[index] += dot.reduce();
                        }
                    }
                }
            }
        },
        |mut a, b| {
            for (x, y) in a.iter_mut().zip(b) {
                *x += y;
            }
            a
        },
    )
}
fn merge<const N: usize>(mut a: [F128Unreduced; N], b: [F128Unreduced; N]) -> [F128Unreduced; N] {
    for (x, y) in a.iter_mut().zip(b) {
        *x ^= y;
    }
    a
}

/// w[j]*chi(j) summed over the wires equals
/// (w[j]+w[j+2]+w[j]*B[j])*C[j] summed over the wires.
/// Four rows give both round messages without spilling a field table between them.
struct Weights {
    w: Row,
    wc: Row,
}
impl Weights {
    fn new(claim: &Claim) -> Self {
        let w: Row =
            std::array::from_fn(|v| V::load(claim.weights[4 * v..].first_chunk().unwrap()));
        Self {
            wc: std::array::from_fn(|v| w[v] + w[along(4 * v, 2) / 4]),
            w,
        }
    }
    #[inline(never)]
    fn quad(&self, rows: &[Row], pair: bool) -> [F128; 8] {
        let mut a = [Sum::ZERO; 8];
        for i in (0..WIDTH).step_by(16) {
            let (b, c) = (along(4 * i, 1) / 4, along(4 * i, 2) / 4);
            for z in 0..16 {
                let w = self.w[i + z];
                let wc = self.wc[i + z];
                let u = |j: usize| w * rows[j][b + z];
                let v = |j: usize| rows[j][c + z];
                let (u0, u1, v0, v1) = (u(0), u(1), v(0), v(1));
                a[0] ^= (wc + u0).mul_sum(v0);
                a[1] ^= (u0 + u1).mul_sum(v0 + v1);
                if !pair {
                    let (u2, u3, v2, v3) = (u(2), u(3), v(2), v(3));
                    a[2] ^= (wc + u2).mul_sum(v2);
                    a[3] ^= (u2 + u3).mul_sum(v2 + v3);
                    a[4] ^= (wc + u1).mul_sum(v1);
                    a[5] ^= (u0 + u2).mul_sum(v0 + v2);
                    a[6] ^= (u1 + u3).mul_sum(v1 + v3);
                    a[7] ^= (u0 + u1 + u2 + u3).mul_sum(v0 + v1 + v2 + v3);
                }
            }
        }
        a.map(Sum::reduce)
    }

    fn pass(
        &self,
        n: usize,
        tail: &[F128],
        write: impl Fn(usize, &mut [Row]) + Sync,
        dst: Option<&mut [Row]>,
    ) -> ((F128, F128), Option<Quad>) {
        assert!(n >= 2 && n.is_power_of_two());
        let group = n.min(4);
        let eq = eq_table(tail.get(1..).unwrap_or_default());
        let ptr = dst.map(|rows| {
            assert_eq!(rows.len(), n);
            parallel::SendPtr(rows.as_mut_ptr())
        });
        let sums = parallel::map_reduce_with_state(
            n / group,
            || vec![[V::splat(F128::ZERO); WIDTH]; group],
            || [F128Unreduced::ZERO; 8],
            |buf, acc, q| {
                write(q * group, buf);
                let terms = self.quad(buf, group == 2);
                for (s, t) in acc.iter_mut().zip(terms) {
                    *s ^= eq[q].mul_unreduced(t);
                }
                if let Some(ref p) = ptr {
                    // SAFETY: task q owns [group*q, group*(q+1)) in the n-row destination.
                    unsafe { p.slice(group * q, group) }.copy_from_slice(buf);
                }
            },
            merge,
        );
        let [f0, q01, f2, q23, f1, q02, q13, q0123] = sums.map(F128Unreduced::reduce);
        if group == 2 {
            return ((f0, q01), None);
        }
        (
            (interp(f0, f2, tail[0]), interp(q01, q23, tail[0])),
            Some(Quad([f0, f1, q01, q02, q13, q0123])),
        )
    }
}

fn fill<const N: usize>(cache: &Cache, depth: usize, lut: &Lut<N>, first: usize, rows: &mut [Row]) {
    let word = first * N / 8;
    let block = cache.state(depth + 1, word / 8);
    for (v, wires) in block.as_chunks::<32>().0.iter().enumerate() {
        let input: [_; 4] = std::array::from_fn(|i| wires[i * 8 + word % 8].to_le_bytes());
        for (j, row) in rows.iter_mut().enumerate() {
            row[v] = lut.eval(input.map(|b| b[N * j..][..N].try_into().unwrap()));
        }
    }
}

pub(super) struct Tables {
    src: Vec<Row>,
    dst: Vec<Row>,
}
impl Tables {
    pub fn new(blocks: usize, c: usize) -> Self {
        let n = if c == 5 { 16 * blocks } else { 8 * blocks };
        let zero = [V::splat(F128::ZERO); WIDTH];
        Self {
            src: vec![zero; n],
            dst: vec![zero; n / 4],
        }
    }
}

pub(super) fn layer(
    c: usize,
    ps: &mut ProverState,
    cache: &Cache,
    tables: &mut Tables,
    depth: usize,
    claim: &Claim,
) -> Claim {
    let w = Weights::new(claim);
    let mut point = Vec::with_capacity(claim.point.len());
    let mut value = claim.value;
    let mut sums = match c {
        4 => svo::<4>(cache, depth, claim),
        5 => svo::<5>(cache, depth, claim),
        6 => svo::<6>(cache, depth, claim),
        _ => unreachable!(),
    };
    let mut len = sums.len();
    for i in 0..c {
        let mut h = [F128::ZERO; 3];
        for (b, eq) in eq_table(&claim.point[i + 1..c]).into_iter().enumerate() {
            for d in 0..3 {
                h[d] += eq * sums[3 * (ternary(b % GROUP) + TERNARY * (b / GROUP)) + d];
            }
        }
        let coeffs = [h[0], h[0] + h[1] + h[2], h[2]];
        let r = challenge(ps, LayerAxis::Pack(i), &coeffs, true);
        value = poly_eval(&coeffs, r);
        point.push(r);
        len /= 3;
        let rr = r.square() + r;
        for j in 0..len {
            let v = &sums[3 * j..];
            sums[j] = v[0] + r * (v[0] + v[1]) + rr * v[2];
        }
    }
    let mut bind = |ps: &mut ProverState, point: &mut Vec<F128>, (a, b): (F128, F128)| {
        let i = point.len();
        let coeffs = [a, (value + a) * claim.point[i].inv() + b, b];
        let r = challenge(ps, LayerAxis::Pack(i), &coeffs, true);
        value = poly_eval(&coeffs, r);
        point.push(r);
        r
    };
    if c == 4 {
        let lut = Lut::<2>::new(&eq_table(&point));
        let (vals, q) = w.pass(
            32 * cache.written(),
            &claim.point[5..],
            |first, rows| fill(cache, depth, &lut, first, rows),
            None,
        );
        let r = bind(ps, &mut point, vals);
        bind(ps, &mut point, q.unwrap().at(r));
    }
    let (mut src, mut dst) = (&mut tables.src, &mut tables.dst);
    let mut n = src.len();
    let (mut vals, mut quad) = if c == 5 {
        let lut = Lut::<4>::new(&eq_table(&point));
        w.pass(
            n,
            &claim.point[6..],
            |first, rows| {
                for (i, pair) in rows.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    fill(cache, depth, &lut, first + 2 * i, pair);
                }
            },
            Some(src),
        )
    } else {
        let lut = Lut::<8>::new(&eq_table(&point));
        w.pass(
            n,
            &claim.point[7..],
            |first, rows| {
                for (j, row) in rows.iter_mut().enumerate() {
                    fill(cache, depth, &lut, first + j, std::slice::from_mut(row));
                }
            },
            Some(src),
        )
    };
    loop {
        let r = bind(ps, &mut point, vals);
        let m = if let Some(q) = quad {
            bind(ps, &mut point, q.at(r));
            4
        } else {
            2
        };
        n /= m;
        let eq = eq_table(&point[point.len() - m.ilog2() as usize..]);
        let e: Vec<_> = eq.into_iter().map(V::splat).collect();
        let fold = |first: usize, rows: &mut [Row]| {
            for (j, out) in rows.iter_mut().enumerate() {
                let base = m * (first + j);
                for v in 0..WIDTH {
                    let a = src[base][v];
                    let mut sum = e[1].mul_unreduced(a + src[base + 1][v]);
                    if m == 4 {
                        sum ^= e[2].mul_unreduced(a + src[base + 2][v]);
                        sum ^= e[3].mul_unreduced(a + src[base + 3][v]);
                    }
                    out[v] = a + sum.reduce();
                }
            }
        };
        if n == 1 {
            fold(0, &mut dst[..1]);
            break;
        }
        (vals, quad) = w.pass(
            n,
            &claim.point[point.len() + 1..],
            fold,
            Some(&mut dst[..n]),
        );
        std::mem::swap(&mut src, &mut dst);
    }
    let row = dst[0].map(V::to_array);
    finish_layer(
        ps,
        claim,
        point,
        row.as_flattened(),
        F128::ONE,
        [F128::ONE; 16],
        challenge,
    )
}
