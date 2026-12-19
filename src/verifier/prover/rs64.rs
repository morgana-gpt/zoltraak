//! Prover kernels for the Reed-Solomon packing of 64 instances.
use super::*;
use crate::verifier::rs64::{INNER, LOW, MESSAGE, bytes, inner};
use std::sync::OnceLock;

struct Tables {
    /// Byte products in GF(2^8).
    #[cfg_attr(not(test), allow(dead_code))]
    mul: Vec<u8>,
    /// `extend[k][v]`: the values on L of the pack whose byte `k` is `v`.
    #[cfg_attr(not(test), allow(dead_code))]
    extend: Vec<[u8; 64]>,
    /// The same values sliced: bit `x` of plane `b` is bit `b` of the value at point `x`.
    planes: Vec<[u64; 8]>,
    /// `unit[i][x]`: the value at point `x` of L of the basis polynomial of instance `i`.
    unit: Vec<F128>,
    /// Reduction of the high seven bits of a 15-bit polynomial in `u`.
    #[cfg_attr(not(test), allow(dead_code))]
    reduce: [u8; 128],
    /// `convert[j][v]`: the field element `y^j` times the byte `v`.
    convert: Vec<F128>,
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
        let planes = extend
            .iter()
            .map(|row| {
                std::array::from_fn(|b| {
                    row.iter()
                        .enumerate()
                        .fold(0, |p, (x, v)| p | u64::from(v >> b & 1) << x)
                })
            })
            .collect();
        let unit = unit
            .iter()
            .flatten()
            .map(|&v| F128::new(field[v as usize], 0))
            .collect();
        let mut reduce = [0u8; 128];
        for (hi, out) in reduce.iter_mut().enumerate() {
            // u^8 = u^4 + u^3 + u + 1, applied from the top bit down.
            let mut v = (hi as u32) << 8;
            for bit in (8..15).rev() {
                if v >> bit & 1 == 1 {
                    v ^= 0x11b << (bit - 8);
                }
            }
            *out = v as u8;
        }
        let weights = inner();
        let mut convert = vec![F128::ZERO; 16 << 8];
        for j in 0..16 {
            for v in 1..256usize {
                let bit = v.trailing_zeros() as usize;
                convert[j << 8 | v] =
                    convert[j << 8 | (v & (v - 1))] + native(weights[bit + 8 * j]);
            }
        }
        Tables {
            mul,
            extend,
            planes,
            unit,
            reduce,
            convert,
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

/// One constraint row of one component: its three operands, 64 instances a word.
pub(crate) struct Operands<'a> {
    pub component: usize,
    pub row: usize,
    pub words: [&'a [u64]; 3],
}

impl Operands<'_> {
    fn packs(&self) -> usize {
        self.words.iter().map(|w| w.len()).max().unwrap()
    }
    #[inline]
    fn word(&self, j: usize, pack: usize) -> u64 {
        self.words[j].get(pack).copied().unwrap_or(0)
    }
}

/// The pack weights: fixed on the low `INNER` pack coordinates, `eq` above.
pub(crate) fn pack_weights(q_high: &[F128]) -> (Vec<F128>, Vec<F128>) {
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
                        sum[x] += t.convert[j << 8 | v as usize];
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
        let row = &t.planes[k << 8 | (word >> (8 * k)) as usize & 255];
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
            out += t.convert[(8 * h + k) << 8 | (word >> (8 * k)) as usize & 255];
        }
    }
    out
}

/// The weighted product polynomial on L: for each of its 64 points, the sum
/// over rows and packs of `weight * (a b + c)`.
///
/// The 64 points are sliced across one word, so a product of two extended
/// packs is 64 word ANDs. Eight packs weighted by powers of `u` add as shifted
/// polynomials and reduce once. The `c` term is linear, so its weighted bits
/// are summed on S and extended once at the end.
pub(crate) fn message(
    rows: &[Operands],
    rest: &[F128],
    scale: impl Fn(&Operands) -> F128 + Sync,
) -> Vec<F128> {
    use donor::__generic::transpose64;
    let t = tables();
    let sums = parallel::map_reduce_with_state(
        rows.len(),
        || (),
        || vec![F128::ZERO; 2 * MESSAGE],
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
                for j in 0..live.div_ceil(8) {
                    let mut shifted = [0u64; 22];
                    for i in 0..8.min(live - 8 * j) {
                        let pack = first + 8 * j + i;
                        let a = sliced(t, row.word(0, pack));
                        let b = sliced(t, row.word(1, pack));
                        let mut product = [0u64; 15];
                        for x in 0..8 {
                            for y in 0..8 {
                                product[x + y] ^= a[x] & b[y];
                            }
                        }
                        for (d, s) in shifted[i..i + 15].iter_mut().zip(product) {
                            *d ^= s;
                        }
                        linear[j / 8][8 * (j % 8) + i] = row.word(2, pack);
                    }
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
                for half in products.iter_mut().chain(&mut linear) {
                    transpose64(half);
                }
                let weight = weight * scale;
                for x in 0..MESSAGE {
                    out[x] += weight * convert(t, [products[0][x], products[1][x]]);
                    out[MESSAGE + x] += weight * convert(t, [linear[0][x], linear[1][x]]);
                }
            }
        },
        |mut a, b| {
            for (v, w) in a.iter_mut().zip(b) {
                *v += w;
            }
            a
        },
    );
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

/// Each pack's three operands at the instance weights `mu`.
pub(crate) fn fold(rows: &[Operands], mu: &[F128]) -> Vec<Vec<[F128; 3]>> {
    assert_eq!(mu.len(), 1 << LOW);
    let broadcast = mu.iter().copied().sum::<F128>().to_limbs();
    let mut table = vec![F128::ZERO; 8 << 8];
    for k in 0..8 {
        for v in 1..256usize {
            let bit = v.trailing_zeros() as usize;
            table[k << 8 | v] = table[k << 8 | (v & (v - 1))] + mu[8 * k + bit];
        }
    }
    let at = |word: u64| {
        (0..8).fold(F128::ZERO, |v, k| {
            v + table[k << 8 | (word >> (8 * k)) as usize & 255]
        })
    };
    parallel::map_collect(rows.len(), |i| {
        let row = &rows[i];
        // A selector broadcast across the 64 lanes is either zero or all
        // ones. Its linear image is a mask of sum(mu), without byte lookups.
        // Classify each operand once; this applies to either packing format
        // and does not assume that mu sums to one or the witness is valid.
        let splat = row.words.map(|words| words.iter().all(|&word| word == 0 || word == u64::MAX));
        (0..row.packs())
            .map(|p| std::array::from_fn(|j| {
                let word = row.word(j, p);
                if splat[j] { F128::new(broadcast[0] & word, broadcast[1] & word) }
                else { at(word) }
            }))
            .collect()
    })
}

/// The same fold, with instance blocks scheduled independently when packing
/// local rows leaves only a few long rows. No partially folded table is copied.
pub(crate) fn fold_blocked(rows: &[Operands], mu: &[F128], block: usize) -> Vec<Vec<[F128; 3]>> {
    assert_eq!(mu.len(), 1 << LOW);
    assert!(block > 0);
    // Keep row-local allocation and the established inner loop when rows can
    // already occupy every worker. Splitting balanced rows adds allocation and
    // dispatch overhead. A few heavy rows among many short rows still need
    // independent instance blocks to avoid one guided claim taking all work.
    let workers = parallel::num_threads().max(1);
    let total: u128 = rows.iter().map(|row| row.packs() as u128).sum();
    let largest = rows.iter().map(Operands::packs).max().unwrap_or(0) as u128;
    let average = total.div_ceil(rows.len().max(1) as u128);
    if workers == 1 || rows.len() >= workers && largest <= 4 * average {
        return fold(rows, mu);
    }
    let mut table = vec![F128::ZERO; 8 << 8];
    for k in 0..8 {
        for value in 1..256usize {
            let bit = value.trailing_zeros() as usize;
            table[k << 8 | value] = table[k << 8 | (value & (value - 1))] + mu[8 * k + bit];
        }
    }
    let at = |word: u64| {
        (0..8).fold(F128::ZERO, |sum, k| {
            sum + table[k << 8 | (word >> (8 * k)) as usize & 255]
        })
    };
    let mut out: Vec<Vec<[F128; 3]>> = rows.iter()
        .map(|row| Vec::with_capacity(row.packs())).collect();
    let jobs: Vec<_> = rows.iter().zip(&mut out).flat_map(|(row, destination)| {
        let pointer = parallel::SendPtr(destination.as_mut_ptr());
        (0..row.packs()).step_by(block).map(move |first| {
            (row, pointer, first, (row.packs() - first).min(block))
        })
    }).collect();
    parallel::for_each(jobs.len(), |i| {
        let (row, pointer, first, live) = jobs[i];
        for pack in first..first + live {
            let value = std::array::from_fn(|operand| at(row.word(operand, pack)));
            // SAFETY: the jobs partition every owned output row. Each slot is
            // initialized once and dispatch joins before any length is set.
            unsafe { pointer.add(pack).write(value) };
        }
    });
    for (destination, row) in out.iter_mut().zip(rows) {
        // SAFETY: all slots were initialized above. Worker panic unwinds
        // before this point, leaving the destination lengths at zero.
        unsafe { destination.set_len(row.packs()) };
    }
    out
}

/// The same Boolean-pack field fold into one owned triple buffer. Only the
/// word-chiplet local path uses fixed-size rows; old RCS row storage is intact.
pub(crate) fn fold_flat(
    rows: &[Operands],
    mu: &[F128],
    chunk: usize,
    count: usize,
) -> Vec<[F128; 3]> {
    assert_eq!(mu.len(), 1 << LOW);
    assert!(chunk.is_power_of_two());
    assert_eq!(rows.len(), count.div_ceil(chunk));
    let mut table = vec![F128::ZERO; 8 << 8];
    for k in 0..8 {
        for value in 1..256usize {
            let bit = value.trailing_zeros() as usize;
            table[k << 8 | value] = table[k << 8 | (value & (value - 1))] + mu[8 * k + bit];
        }
    }
    let at = |word: u64| {
        (0..8).fold(F128::ZERO, |sum, k| {
            sum + table[k << 8 | (word >> (8 * k)) as usize & 255]
        })
    };
    // Match the nested fold's row-local inner loop without a second output
    // allocation/copy. Each task owns one disjoint, possibly short last row.
    let mut out: Vec<[F128; 3]> = Vec::with_capacity(count);
    let destination = parallel::SendPtr(out.as_mut_ptr());
    parallel::for_each(rows.len(), |i| {
        let row = &rows[i];
        let start = i * chunk;
        let live = (count - start).min(chunk);
        for pack in 0..live {
            let value = std::array::from_fn(|operand| at(row.word(operand, pack)));
            // SAFETY: rows partition 0..count; this task initializes each slot
            // in its row once. Dispatch joins before out's length is set.
            unsafe { destination.add(start + pack).write(value) };
        }
    });
    // SAFETY: every output slot was initialized exactly once above. On a task
    // panic the parallel dispatcher resumes unwinding before this is reached.
    unsafe { out.set_len(count) };
    out
}

/// Values on L for arbitrary row and pack weights, as required by a local
/// GKR layer's nonzero incoming claim. There is no fixed-basis combination of
/// 128 packs here: incoming pack weights are arbitrary extension-field values.
/// The existing extension tables and bit-sliced products are reused.
pub(crate) fn message_weighted(
    rows: &[Operands],
    row_weights: &[F128],
    pack_weights: &[F128],
) -> Vec<F128> {
    assert_eq!(rows.len(), row_weights.len());
    let t = tables();
    let mut product = parallel::map_reduce_with_state(
        rows.len(),
        || (),
        || vec![F128::ZERO; MESSAGE],
        |(), out, i| {
            let row = &rows[i];
            if row_weights[i] == F128::ZERO {
                return;
            }
            assert!(pack_weights.len() >= row.packs());
            for (pack, &pack_weight) in pack_weights.iter().enumerate().take(row.packs()) {
                let (a, b) = (row.word(0, pack), row.word(1, pack));
                if a == 0 || b == 0 || pack_weight == F128::ZERO {
                    continue;
                }
                let (a, b) = (sliced(t, a), sliced(t, b));
                let mut planes = [0u64; 15];
                for x in 0..8 {
                    for y in 0..8 {
                        planes[x + y] ^= a[x] & b[y];
                    }
                }
                // Reduce the AES polynomial, simultaneously at all 64 L nodes.
                for k in (8..15).rev() {
                    let high = planes[k];
                    for offset in [0, 1, 3, 4] {
                        planes[k - 8 + offset] ^= high;
                    }
                }
                let scale = row_weights[i] * pack_weight;
                for (bit, &plane) in planes[..8].iter().enumerate() {
                    let value = scale.mul_base(F64(bytes()[1 << bit]));
                    let mut active = plane;
                    while active != 0 {
                        out[active.trailing_zeros() as usize] += value;
                        active &= active - 1;
                    }
                }
            }
        },
        |mut a, b| {
            for (a, b) in a.iter_mut().zip(b) {
                *a += b;
            }
            a
        },
    );
    // The linear operand is summed on S and extended once, rather than once
    // per row and pack. This remains valid for arbitrary extension weights.
    let linear: Vec<_> = rows
        .iter()
        .zip(row_weights)
        .map(|(r, &w)| (w, r.words[2]))
        .collect();
    let on_s = normalize(&linear, pack_weights);
    for (x, value) in product.iter_mut().enumerate() {
        for (i, &coefficient) in on_s.iter().enumerate() {
            *value += coefficient * t.unit[i * MESSAGE + x];
        }
    }
    product
}

/// For each instance of a pack, the weighted sum of its operand bits over
/// rows and packs: `scale(row) * packs[pack]` times the bit.
///
/// A word adds its weight to one bucket per byte, and the buckets are split
/// into the 64 sums at the end, so no bit is visited.
pub(crate) fn normalize(rows: &[(F128, &[u64])], packs: &[F128]) -> Vec<F128> {
    let buckets = parallel::map_reduce_with_state(
        rows.len(),
        || (),
        || vec![F128::ZERO; 8 << 8],
        |(), buckets, i| {
            let (scale, words) = rows[i];
            if scale == F128::ZERO {
                return;
            }
            for (&word, &pack) in words.iter().zip(packs) {
                if word == 0 {
                    continue;
                }
                let weight = scale * pack;
                for k in 0..8 {
                    buckets[k << 8 | (word >> (8 * k)) as usize & 255] += weight;
                }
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
    fn blocked_fold_matches_ragged_fold() {
        let mut seed = 11;
        let storage: Vec<[Vec<u64>; 3]> = [0usize, 1, 65, 4095, 4096, 4101]
            .into_iter()
            .map(|length| std::array::from_fn(|operand| {
                (0..length.saturating_sub(operand)).map(|_| next(&mut seed)).collect()
            })).collect();
        let rows: Vec<_> = storage.iter().enumerate().map(|(row, words)| Operands {
            component: 0,
            row,
            words: words.each_ref().map(Vec::as_slice),
        }).collect();
        let mu: Vec<_> = (0..64).map(|_| F128::new(next(&mut seed), next(&mut seed))).collect();
        let expected = fold(&rows, &mu);
        for block in [1, 64, 4096] {
            assert_eq!(fold_blocked(&rows, &mu, block), expected);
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
        let folded = &fold(&rows, &mu)[0];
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
        let folded = &fold(&rows, &mu)[0];
        let expected = folded
            .iter()
            .zip(&weights)
            .fold(F128::ZERO, |v, ([a, b, c], &w)| v + w * (*a * *b + *c));
        assert_ne!(native(rs64::evaluate(&scalars(&sent), z)), expected);
    }
}
