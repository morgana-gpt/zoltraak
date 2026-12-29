//! Prover kernels for the Reed-Solomon packing of 64 adjacent component rows.
use super::*;
use crate::verifier::rs64::{INNER, LOW, MESSAGE, bytes, inner};
use std::sync::OnceLock;

#[cfg(all(feature = "rs64-gfni", target_arch = "x86_64"))]
mod gfni;

// Each lookup touches all eight planes. Keep them on one cache line.
#[derive(Debug)]
#[repr(align(64))]
struct Planes([u64; 8]);

// Offset successive rows by one cache line so that sparse byte
// values don't repeatedly hit the same cache set 4 KiB apart.
#[derive(Debug)]
#[repr(C, align(64))]
struct LiftRow {
    values: [F128; 256],
    _pad: [u8; 64],
}

struct Tables {
    /// Byte products in GF(2^8).
    #[cfg(test)]
    mul: Vec<u8>,
    /// GFNI only needs the 256 extensions for byte zero. The reference
    /// implementation keeps all eight positions.
    #[cfg(any(test, all(feature = "rs64-gfni", target_arch = "x86_64")))]
    extend: Vec<[u8; 64]>,
    /// The same values sliced: bit `x` of plane `b` is bit `b` of the value at point `x`.
    planes: Box<[Planes; 8 << 8]>,
    /// `unit[i][x]`: the value at point `x` of L of the basis polynomial of instance `i`.
    unit: Vec<F128>,
    /// Reduction of the high seven bits of a 15-bit polynomial in `u`.
    #[cfg(test)]
    reduce: [u8; 128],
    /// Row j maps byte v to the field element y^j times v.
    convert: Box<[LiftRow; 16]>,
}

impl Tables {
    #[inline]
    fn lift(&self, j: usize) -> &[F128; 256] {
        &self.convert[j].values
    }
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let field = bytes();
        let byte = |x: u64| field.iter().position(|&v| v == x).unwrap() as u8;
        let product = |a: u64, b: u64| (crate::K(a) * crate::K(b)).0;
        let mut mul = vec![0u8; 1 << 16];
        for a in 0..256 {
            for b in a..256 {
                let v = byte(product(field[a], field[b]));
                mul[a << 8 | b] = v;
                mul[b << 8 | a] = v;
            }
        }
        let inverse = |a: u8| {
            (1..=255u8)
                .find(|&b| mul[(a as usize) << 8 | b as usize] == 1)
                .unwrap()
        };
        // L_i(x) = V(x) / (c (x + s_i)) with V the vanishing polynomial of S and c its derivative.
        let m = |a: u8, b: u8| mul[(a as usize) << 8 | b as usize];
        let c = (1..64u8).fold(1, &m);
        let mut unit = [[0u8; 64]; 64];
        for j in 0..64u8 {
            let x = 64 + j;
            let v = (0..64u8).fold(1, |v, s| m(v, x ^ s));
            for i in 0..64u8 {
                unit[i as usize][j as usize] = m(v, inverse(m(c, x ^ i)));
            }
        }
        let mut extend = vec![[0u8; 64]; 8 << 8];
        for k in 0..8 {
            for v in 1..256usize {
                let bit = v.trailing_zeros() as usize;
                let mut row = extend[k << 8 | (v & (v - 1))];
                for (d, s) in row.iter_mut().zip(&unit[8 * k + bit]) {
                    *d ^= s;
                }
                extend[k << 8 | v] = row;
            }
        }
        let planes: Vec<_> = extend
            .iter()
            .map(|row| {
                Planes(std::array::from_fn(|b| {
                    row.iter()
                        .enumerate()
                        .fold(0, |p, (x, v)| p | u64::from(v >> b & 1) << x)
                }))
            })
            .collect();
        let unit = unit
            .iter()
            .flatten()
            .map(|&v| F128::new(field[v as usize], 0))
            .collect();
        #[cfg(test)]
        let reduce = std::array::from_fn(|hi| {
            // u^8 = u^4 + u^3 + u + 1, applied from the top bit down.
            let mut v = (hi as u32) << 8;
            for bit in (8..15).rev() {
                if v >> bit & 1 == 1 {
                    v ^= 0x11b << (bit - 8);
                }
            }
            v as u8
        });
        let weights = inner();
        let mut convert = Vec::with_capacity(16);
        for j in 0..16 {
            let mut values = [F128::ZERO; 256];
            for v in 1..256usize {
                let bit = v.trailing_zeros() as usize;
                values[v] = values[v & (v - 1)] + native(weights[bit + 8 * j]);
            }
            convert.push(LiftRow {
                values,
                _pad: [0; 64],
            });
        }
        Tables {
            #[cfg(test)]
            mul,
            #[cfg(test)]
            extend,
            #[cfg(all(not(test), feature = "rs64-gfni", target_arch = "x86_64"))]
            extend: extend[..256].to_vec(),
            planes: planes.try_into().unwrap(),
            unit,
            #[cfg(test)]
            reduce,
            convert: convert.try_into().unwrap(),
        }
    })
}

/// The values on L of the polynomial with the bits of `word` on S.
#[cfg(test)]
fn extend(t: &Tables, word: u64) -> [u8; 64] {
    let mut out = [0u8; 64];
    for k in 0..8 {
        let row = &t.extend[k << 8 | (word >> (8 * k)) as usize & 255];
        for (d, s) in out.iter_mut().zip(row) {
            *d ^= s;
        }
    }
    out
}

/// A group of 64 constraint rows, with one word per instance per operand.
pub(super) struct Operands<'a> {
    pub component: usize,
    pub row: usize,
    pub words: [&'a [u64]; 3],
}

impl Operands<'_> {
    pub(super) fn packs(&self) -> usize {
        self.words.iter().map(|w| w.len()).max().unwrap()
    }
    #[inline]
    fn word(&self, j: usize, pack: usize) -> u64 {
        self.words[j].get(pack).copied().unwrap_or(0)
    }

    /// Specialize the pair loop once per block. Each operand is a prefix,
    /// so a column absent at `start` stays zero throughout. A shorter live
    /// column and an odd final pair still use the usual zero extension.
    pub(super) fn project_pairs<const N: usize>(
        &self,
        start: usize,
        end: usize,
        project: impl Fn(u64, u64) -> [F128; N],
        mut emit: impl FnMut(usize, [[F128; N]; 3]),
    ) {
        macro_rules! run {
            ($a:literal, $b:literal, $c:literal) => {{
                for p in (start..end).step_by(2) {
                    let pair = std::array::from_fn(|j| {
                        if [$a, $b, $c][j] {
                            project(self.word(j, p), self.word(j, p + 1))
                        } else {
                            [F128::ZERO; N]
                        }
                    });
                    emit(p, pair);
                }
            }};
        }
        match self.words.map(|w| w.len() > start) {
            [true, true, true] => run!(true, true, true),
            [true, true, false] => run!(true, true, false),
            [true, false, true] => run!(true, false, true),
            [false, true, true] => run!(false, true, true),
            [true, false, false] => run!(true, false, false),
            [false, true, false] => run!(false, true, false),
            [false, false, true] => run!(false, false, true),
            [false, false, false] => unreachable!(),
        }
    }
}

/// The pack weights: fixed on the low `INNER` pack coordinates, `eq` above.
pub(super) fn pack_weights(q_high: &[F128]) -> (Vec<F128>, Vec<F128>) {
    let m = INNER.min(q_high.len());
    let rest = eq_table(&q_high[m..]);
    let low: Vec<F128> = inner()[..1 << m].iter().map(|&w| native(w)).collect();
    let mut all = Vec::with_capacity(rest.len() << m);
    for &r in &rest {
        all.extend(low.iter().map(|&w| w * r));
    }
    (all, rest)
}

/// [`message`] one byte at a time.
#[cfg(test)]
fn message_reference(
    rows: &[Operands],
    rest: &[F128],
    scale: impl Fn(&Operands) -> F128 + Sync,
) -> Vec<F128> {
    let t = tables();
    parallel::map_reduce_with_state(
        rows.len(),
        || (),
        || vec![F128::ZERO; MESSAGE],
        |(), out, i| {
            let row = &rows[i];
            let scale = scale(row);
            if scale == F128::ZERO {
                return;
            }
            let packs = row.packs();
            for (block, &weight) in rest.iter().enumerate().take(packs.div_ceil(128)) {
                let mut sum = [F128::ZERO; MESSAGE];
                for j in 0..16 {
                    let first = 128 * block + 8 * j;
                    if first >= packs {
                        break;
                    }
                    // Eight packs weighted by powers of u: shifts, then one reduction.
                    let mut shifted = [0u16; MESSAGE];
                    for i in 0..8.min(packs - first) {
                        let [a, b, c] = std::array::from_fn(|o| extend(t, row.word(o, first + i)));
                        for x in 0..MESSAGE {
                            let v = t.mul[(a[x] as usize) << 8 | b[x] as usize] ^ c[x];
                            shifted[x] ^= (v as u16) << i;
                        }
                    }
                    for x in 0..MESSAGE {
                        let v = shifted[x] as u8 ^ t.reduce[(shifted[x] >> 8) as usize];
                        sum[x] += t.lift(j)[v as usize];
                    }
                }
                let weight = weight * scale;
                for (o, v) in out.iter_mut().zip(sum) {
                    *o += weight * v;
                }
            }
        },
        |mut a, b| {
            for (v, w) in a.iter_mut().zip(b) {
                *v += w;
            }
            a
        },
    )
}

/// The sliced values on L of the polynomial with the bits of `word` on S.
#[inline(always)]
fn sliced(t: &Tables, word: u64) -> [u64; 8] {
    let mut out = [0u64; 8];
    for k in 0..8 {
        let row = &t.planes[k << 8 | (word >> (8 * k)) as usize & 255].0;
        for (d, s) in out.iter_mut().zip(row) {
            *d ^= s;
        }
    }
    out
}

/// The field element whose coordinates in the basis of the pack weights are
/// the 128 bits of `halves`.
#[inline(always)]
fn convert(t: &Tables, halves: [u64; 2]) -> F128 {
    let mut out = F128::ZERO;
    for (h, word) in halves.into_iter().enumerate() {
        for k in 0..8 {
            out += t.lift(8 * h + k)[(word >> (8 * k)) as usize & 255];
        }
    }
    out
}

/// The weighted product polynomial on L: for each of its 64 points, the sum
/// over rows and packs of `weight * (a b + c)`.
pub(super) fn message(
    rows: &[Operands],
    rest: &[F128],
    scale: impl Fn(&Operands) -> F128 + Sync,
) -> Vec<F128> {
    #[cfg(all(feature = "rs64-gfni", target_arch = "x86_64"))]
    if gfni::available() {
        let _span = tracing::info_span!("RS64 GFNI").entered();
        // SAFETY: both features are checked once per proof, before dispatch.
        return unsafe { gfni::message(rows, rest, scale) };
    }
    portable_message(rows, rest, scale)
}

/// The 64 points are sliced across one word, so a product of two extended
/// packs is 64 word ANDs. Eight packs weighted by powers of `u` add as shifted
/// polynomials and reduce once. The `c` term is linear, so its weighted bits
/// are summed on S and extended once at the end.
fn portable_message(
    rows: &[Operands],
    rest: &[F128],
    scale: impl Fn(&Operands) -> F128 + Sync,
) -> Vec<F128> {
    use donor::__generic::transpose64;
    use primitives::field::F128Unreduced;
    let t = tables();
    // Each output is a sum of weighted values. XOR the unreduced
    // products across blocks and workers before reducing once per point.
    let sums = parallel::map_reduce_with_state(
        rows.len(),
        || (),
        || vec![F128Unreduced::ZERO; 2 * MESSAGE],
        |(), out, i| {
            let row = &rows[i];
            let scale = scale(row);
            if scale == F128::ZERO {
                return;
            }
            let packs = row.packs();
            for (block, &weight) in rest.iter().enumerate().take(packs.div_ceil(128)) {
                let first = 128 * block;
                let live = 128.min(packs - first);
                let mut products = [[0u64; 64]; 2];
                let mut linear = [[0u64; 64]; 2];
                let mut has_product = false;
                let mut has_linear = false;
                for j in 0..live.div_ceil(8) {
                    let mut shifted = [0u64; 22];
                    let mut group_has_product = false;
                    for i in 0..8.min(live - 8 * j) {
                        let pack = first + 8 * j + i;
                        let [a, b, c] = std::array::from_fn(|k| row.word(k, pack));
                        // A constant operand stays constant on L. The product then
                        // has degree below 64 and can be extended along with C,
                        // even for an invalid assignment with C != A & B.
                        let constant = matches!(a, 0 | u64::MAX) || matches!(b, 0 | u64::MAX);
                        let residual = if constant { c ^ (a & b) } else { c };
                        linear[j / 8][8 * (j % 8) + i] = residual;
                        has_linear |= residual != 0;
                        if constant {
                            continue;
                        }
                        group_has_product = true;
                        let a = sliced(t, a);
                        let b = sliced(t, b);
                        for (x, ax) in a.into_iter().enumerate() {
                            for (d, by) in shifted[i + x..i + x + 8].iter_mut().zip(b) {
                                *d ^= ax & by;
                            }
                        }
                    }
                    // Products with a constant factor were already counted
                    // in the linear term, including any nonzero residual.
                    if !group_has_product {
                        continue;
                    }
                    has_product = true;
                    // u^8 = u^4 + u^3 + u + 1, from the top plane down.
                    for p in (8..22).rev() {
                        let h = shifted[p];
                        shifted[p - 8] ^= h;
                        shifted[p - 7] ^= h;
                        shifted[p - 5] ^= h;
                        shifted[p - 4] ^= h;
                    }
                    products[j / 8][8 * (j % 8)..][..8].copy_from_slice(&shifted[..8]);
                }
                let weight = weight * scale;
                let accumulate = |data: &mut [[u64; 64]; 2], dst: &mut [F128Unreduced]| {
                    for half in data.iter_mut() {
                        transpose64(half);
                    }
                    for x in 0..MESSAGE {
                        dst[x] ^= weight.mul_unreduced(convert(t, [data[0][x], data[1][x]]));
                    }
                };
                if has_product {
                    accumulate(&mut products, &mut out[..MESSAGE]);
                }
                if has_linear {
                    accumulate(&mut linear, &mut out[MESSAGE..]);
                }
            }
        },
        |mut a, b| {
            for (v, w) in a.iter_mut().zip(b) {
                *v ^= w;
            }
            a
        },
    );
    let sums: [F128; 2 * MESSAGE] = std::array::from_fn(|i| sums[i].reduce());
    let (products, linear) = sums.split_at(MESSAGE);
    (0..MESSAGE)
        .map(|x| {
            linear
                .iter()
                .enumerate()
                .fold(products[x], |v, (i, &c)| v + c * t.unit[MESSAGE * i + x])
        })
        .collect()
}

/// The projection of a packed operand is the sum of the weights of its set bits.
pub(super) struct Fold {
    table: Box<[LiftRow; 8]>,
}

impl Fold {
    pub(super) fn new(mu: &[F128]) -> Self {
        assert_eq!(mu.len(), 1 << LOW);
        let rows: Vec<_> = mu
            .chunks_exact(8)
            .map(|bits| {
                let mut values = [F128::ZERO; 256];
                for v in 1..256usize {
                    let bit = v.trailing_zeros() as usize;
                    values[v] = values[v & (v - 1)] + bits[bit];
                }
                LiftRow {
                    values,
                    _pad: [0; 64],
                }
            })
            .collect();
        Self {
            table: rows.into_boxed_slice().try_into().unwrap(),
        }
    }

    #[inline]
    pub(super) fn lookup(&self, word: u64) -> F128 {
        (0..8).fold(F128::ZERO, |v, k| {
            v + self.table[k].values[(word >> (8 * k)) as usize & 255]
        })
    }
    #[inline]
    pub(super) fn at(&self, row: &Operands, pack: usize) -> [F128; 3] {
        std::array::from_fn(|j| self.lookup(row.word(j, pack)))
    }

    fn scaled(&self, factor: F128) -> Self {
        // A single-bit lookup recovers that bit's original weight.
        let scaled: [F128; 1 << LOW] =
            std::array::from_fn(|i| factor * self.table[i / 8].values[1 << (i % 8)]);
        Self::new(&scaled)
    }

    /// An optional first instance challenge lets the output start at half
    /// width. Missing words, including an odd tail's sibling, contribute zero.
    pub(super) fn rows(&self, rows: &[Operands], bind: Option<F128>) -> Vec<Vec<[F128; 3]>> {
        const BLOCK: usize = 4096;
        let step = if bind.is_some() { 2 } else { 1 };
        let size = |row: &Operands| row.packs().div_ceil(step);
        // Projection is linear in the source bits. A table weighted by r
        // projects the XOR of adjacent words directly to r * (a + b).
        let delta = bind.map(|r| self.scaled(r));
        if bind.is_none() && (parallel::num_threads() == 1 || rows.iter().all(|r| size(r) <= BLOCK))
        {
            return parallel::map_collect(rows.len(), |i| {
                let row = &rows[i];
                (0..size(row)).map(|p| self.at(row, p)).collect()
            });
        }
        // Let the workers first-touch the large output rows as they fill them.
        let mut out: Vec<_> = rows
            .iter()
            .map(|row| primitives::uninit_vec(size(row)))
            .collect();
        let mut jobs: Vec<_> = rows
            .iter()
            .zip(&mut out)
            .flat_map(|(row, dst)| {
                dst.chunks_mut(BLOCK)
                    .enumerate()
                    .map(move |(i, chunk)| (row, i * BLOCK, chunk))
            })
            .collect();
        // The pool claims fewer jobs per batch near the end. Put the
        // full blocks there so a single worker cannot take a run of long
        // columns while others are processing many short tails.
        jobs.sort_unstable_by_key(|(_, _, chunk)| chunk.len());
        parallel::chunks_mut(&mut jobs, 1, |_, job| {
            let (row, start, chunk) = &mut job[0];
            if let Some(delta) = &delta {
                for (i, block) in chunk.chunks_mut(1024).enumerate() {
                    let first = 2 * (*start + 1024 * i);
                    let end = row.packs().min(first + 2 * block.len());
                    let mut dst = block.iter_mut();
                    row.project_pairs(
                        first,
                        end,
                        |a, b| [self.lookup(a) + delta.lookup(a ^ b)],
                        |_, [[a], [b], [c]]| {
                            dst.next().unwrap().write([a, b, c]);
                        },
                    );
                    assert_eq!(dst.len(), 0);
                }
            } else {
                for (i, v) in chunk.iter_mut().enumerate() {
                    v.write(self.at(row, *start + i));
                }
            }
        });
        // SAFETY: every output row was split into disjoint chunks, each filled
        // completely before the parallel dispatch returned.
        out.into_iter()
            .map(|v| unsafe { primitives::assume_init_vec(v) })
            .collect()
    }
}

fn add_column(buckets: &mut [F128; 8 << 8], scale: F128, words: &[u64], packs: &[F128]) {
    if scale == F128::ZERO {
        return;
    }
    let mut add = |word: u64, pack: F128| {
        let weight = scale * pack;
        for k in 0..8 {
            buckets[k << 8 | (word >> (8 * k)) as usize & 255] += weight;
        }
    };
    // A constant column sends every weight to the same eight buckets.
    // Sum the live prefix first, including any partial final block.
    // Short columns skip the extra scan.
    let n = words.len().min(packs.len());
    if n >= 16 && words[1..n].iter().all(|&w| w == words[0]) {
        if words[0] != 0 {
            add(words[0], packs[..n].iter().copied().sum());
        }
        return;
    }
    for (&word, &pack) in words.iter().zip(packs) {
        if word != 0 {
            add(word, pack);
        }
    }
}

/// For each lane of a pack, the weighted sum of its operand bits over
/// rows and packs: `scale(row) * packs[pack]` times the bit.
///
/// A word adds its weight to one bucket per byte, and the buckets are split
/// into the 64 sums at the end, so no bit is visited.
pub(super) fn normalize(rows: &[(F128, &[u64])], packs: &[F128]) -> Vec<F128> {
    // Adjacent columns belong to the same component. A single contiguous
    // batch of columns may contain most of the work. Partition ragged inputs
    // by word count, storing only each block's starting row and offset.
    const BLOCK: usize = 16_384;
    let mut starts = Vec::new();
    let workers = parallel::num_threads();
    if workers > 1
        && packs.len() > BLOCK
        && (rows.len() < workers
            || rows
                .windows(2)
                .any(|pair| pair[0].1.len() != pair[1].1.len()))
    {
        // Distance to the next block boundary, measured from this row's start.
        let mut offset = 0;
        for (i, (_, words)) in rows.iter().enumerate() {
            let n = words.len().min(packs.len());
            while offset < n {
                starts.push((i, offset));
                offset += BLOCK;
            }
            offset -= n;
        }
    }
    let buckets = parallel::map_reduce_with_state(
        if starts.is_empty() {
            rows.len()
        } else {
            starts.len()
        },
        || (),
        || vec![F128::ZERO; 8 << 8],
        |(), buckets, i| {
            let buckets = buckets.as_mut_slice().try_into().unwrap();
            if starts.is_empty() {
                let (scale, words) = rows[i];
                add_column(buckets, scale, words, packs);
                return;
            }
            let (first, mut offset) = starts[i];
            let mut remaining = BLOCK;
            for &(scale, words) in &rows[first..] {
                let end = (offset + remaining).min(words.len()).min(packs.len());
                add_column(buckets, scale, &words[offset..end], &packs[offset..end]);
                remaining -= end - offset;
                if remaining == 0 {
                    break;
                }
                offset = 0;
            }
        },
        |mut a, b| {
            for (v, w) in a.iter_mut().zip(b) {
                *v += w;
            }
            a
        },
    );
    (0..1 << LOW)
        .map(|l| {
            let (k, bit) = (l / 8, l % 8);
            (0..256)
                .filter(|v| v >> bit & 1 == 1)
                .fold(F128::ZERO, |sum, v| sum + buckets[k << 8 | v])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verifier::rs64;

    fn next(x: &mut u64) -> u64 {
        *x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *x
    }

    #[test]
    fn lift_rows_match_all_byte_weights() {
        let t = tables();
        for (j, weights) in inner().chunks_exact(8).enumerate() {
            for v in 0..256 {
                let expected = (0..8)
                    .filter(|bit| v >> bit & 1 != 0)
                    .map(|bit| native(weights[bit]))
                    .sum::<F128>();
                assert_eq!(t.lift(j)[v], expected, "row {j}, byte {v}");
            }
        }
    }

    #[test]
    fn message_kernels_agree_on_partial_blocks_and_missing_columns() {
        let mut seed = 23;
        let [a, b, c] =
            std::array::from_fn(|_| (0..257).map(|_| next(&mut seed)).collect::<Vec<_>>());
        let rest = [F128::new(3, 2), F128::ZERO, F128::new(7, 29)];
        let scale = |row: &Operands<'_>| F128::new(row.component as u64, row.row as u64);
        for n in [0, 1, 7, 8, 9, 63, 64, 65, 127, 128, 129, 257] {
            let rows = [
                Operands {
                    component: 1,
                    row: 9,
                    words: [&a[..n], &b[..n], &c[..n]],
                },
                Operands {
                    component: 3,
                    row: 1,
                    words: [&b[..n], &a[..n / 2], &[]],
                },
                Operands {
                    component: 2,
                    row: 0,
                    words: [&[], &[], &b[..n]],
                },
                Operands {
                    component: 0,
                    row: 0,
                    words: [&c, &b, &a],
                },
            ];
            let expected = message_reference(&rows, &rest, scale);
            assert_eq!(portable_message(&rows, &rest, scale), expected, "{n} packs");
            assert_eq!(message(&rows, &rest, scale), expected, "{n} packs");
        }
    }

    /// The message is the product polynomial of the folded operands, wherever it is evaluated.
    #[test]
    fn message_interpolates_the_weighted_products() {
        let mut seed = 7;
        let packs = 300;
        let a: Vec<u64> = (0..packs).map(|_| next(&mut seed)).collect();
        let b: Vec<u64> = (0..packs).map(|_| next(&mut seed)).collect();
        let c: Vec<u64> = a.iter().zip(&b).map(|(a, b)| a & b).collect();
        let rows = [Operands {
            component: 0,
            row: 0,
            words: [&a, &b, &c],
        }];
        let q: Vec<F128> = (0..9)
            .map(|_| F128::new(next(&mut seed), next(&mut seed)))
            .collect();
        let (weights, rest) = pack_weights(&q);
        let sent = message(&rows, &rest, |_| F128::ONE);
        assert_eq!(sent, message_reference(&rows, &rest, |_| F128::ONE));
        let z = crate::E::new(next(&mut seed), next(&mut seed));
        let mu: Vec<F128> = rs64::weights(z).into_iter().map(native).collect();
        let folded = &Fold::new(&mu).rows(&rows, None)[0];
        let expected = folded
            .iter()
            .zip(&weights)
            .fold(F128::ZERO, |v, ([a, b, c], &w)| v + w * (*a * *b + *c));
        assert_eq!(native(rs64::evaluate(&scalars(&sent), z)), expected);
        // A broken instance makes the polynomial nonzero on S, so the two disagree.
        let mut wrong = c.clone();
        wrong[123] ^= 1 << 40;
        let rows = [Operands {
            component: 0,
            row: 0,
            words: [&a, &b, &wrong],
        }];
        let sent = message(&rows, &rest, |_| F128::ONE);
        let folded = &Fold::new(&mu).rows(&rows, None)[0];
        let expected = folded
            .iter()
            .zip(&weights)
            .fold(F128::ZERO, |v, ([a, b, c], &w)| v + w * (*a * *b + *c));
        assert_ne!(native(rs64::evaluate(&scalars(&sent), z)), expected);
    }

    #[test]
    fn constant_products_retain_nonzero_residuals() {
        let mut seed = 7;
        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut c = Vec::new();
        for i in 0..385 {
            let (x, y) = match i % 4 {
                0 => (0, next(&mut seed)),
                1 => (next(&mut seed), 0),
                2 => (u64::MAX, next(&mut seed)),
                _ => (next(&mut seed), u64::MAX),
            };
            a.push(x);
            b.push(y);
            c.push(if i < 128 { x & y } else { next(&mut seed) });
        }
        // Mix constant and nonconstant products within one block.
        a[256] = 17;
        b[256] = 11;
        let rows = [Operands {
            component: 0,
            row: 0,
            words: [&a, &b, &c],
        }];
        let rest = [
            F128::ONE,
            F128::new(17, 9),
            F128::new(9, 77),
            F128::new(3, 5),
        ];
        let scale = |_: &Operands| F128::new(11, 13);
        assert_eq!(
            portable_message(&rows, &rest, scale),
            message_reference(&rows, &rest, scale)
        );
    }

    #[test]
    fn preweighted_fold_matches_project_then_bind() {
        let mut seed = 23;
        let mu: Vec<_> = (0..64)
            .map(|_| F128::new(next(&mut seed), next(&mut seed)))
            .collect();
        let words: Vec<_> = (0..8193).map(|_| next(&mut seed)).collect();
        let fold = Fold::new(&mu);
        let rows = [1, 2, 8191, 8192, 8193].map(|n| Operands {
            component: 0,
            row: n,
            words: [&words[..n], &words[..n / 2], &[]],
        });
        let full = fold.rows(&rows, None);
        for r in [F128::ZERO, F128::ONE, F128::new(3, 7)] {
            let bound = fold.rows(&rows, Some(r));
            for (src, dst) in full.iter().zip(bound) {
                assert_eq!(dst.len(), src.len().div_ceil(2));
                for (pair, out) in src.chunks(2).zip(dst) {
                    let lo = pair[0];
                    let hi = pair.get(1).copied().unwrap_or([F128::ZERO; 3]);
                    assert_eq!(out, std::array::from_fn(|j| lo[j] + r * (lo[j] + hi[j])));
                }
            }
        }
    }

    #[test]
    fn fold_covers_ragged_chunks_and_short_operands() {
        let mut seed = 43;
        let words: Vec<_> = (0..8193).map(|_| next(&mut seed)).collect();
        let mu: Vec<_> = (0..64)
            .map(|_| F128::new(next(&mut seed), next(&mut seed)))
            .collect();
        let rows = [0, 1, 4096, 4097, 8193].map(|n| Operands {
            component: 0,
            row: n,
            words: [&words[..n], &words[..n / 2], &[]],
        });
        let output = Fold::new(&mu).rows(&rows, None);
        for (row, values) in rows.iter().zip(output) {
            assert_eq!(values.len(), row.packs());
            for (i, v) in values.iter().enumerate() {
                for (j, x) in v.iter().enumerate() {
                    let word = row.word(j, i);
                    let expected = (0..64)
                        .filter(|k| word >> k & 1 == 1)
                        .map(|k| mu[k])
                        .sum::<F128>();
                    assert_eq!(*x, expected);
                }
            }
        }
    }

    #[test]
    fn normalization_matches_direct_weights_on_constant_and_mixed_columns() {
        let mut seed = 73;
        let packs: Vec<_> = (0..257)
            .map(|_| F128::new(next(&mut seed), next(&mut seed)))
            .collect();
        let constant = [0x1234_abcd_9876_5432u64; 259];
        let mut mixed = constant;
        mixed[256] ^= 1;
        for n in [0, 1, 15, 16, 17, 128, 257, 259] {
            let rows = [
                (F128::new(3, 5), &constant[..n]),
                (F128::new(7, 11), &mixed[..n]),
                (F128::ONE, &[0u64; 32][..]),
            ];
            let mut expected = [F128::ZERO; 64];
            for (scale, words) in rows {
                for (&word, &weight) in words.iter().zip(&packs) {
                    for (i, value) in expected.iter_mut().enumerate() {
                        if (word >> i) & 1 != 0 {
                            *value += scale * weight;
                        }
                    }
                }
            }
            assert_eq!(normalize(&rows, &packs), expected, "{n} words");
        }
    }

    #[test]
    fn normalization_keeps_pack_offsets_across_ragged_blocks() {
        let mut seed = 97;
        let packs: Vec<_> = (0..32_771)
            .map(|_| F128::new(next(&mut seed), next(&mut seed)))
            .collect();
        let dense: Vec<_> = (0..32_773).map(|_| next(&mut seed)).collect();
        let constant = vec![0xA59Cu64; 23_457];
        let rows = [
            (F128::ONE, &dense[..17]),
            (F128::new(3, 9), dense.as_slice()),
            (F128::ONE, &dense[..0]),
            (F128::new(7, 17), constant.as_slice()),
            (F128::ZERO, &dense[..1_234]),
            (F128::new(3, 5), &dense[..16_384]),
        ];
        let mut expected = [F128::ZERO; 64];
        for (scale, words) in rows {
            for (&word, &pack) in words.iter().zip(&packs) {
                let weight = scale * pack;
                for (bit, v) in expected.iter_mut().enumerate() {
                    if word >> bit & 1 != 0 {
                        *v += weight;
                    }
                }
            }
        }
        assert_eq!(normalize(&rows, &packs), expected);
    }
}
