//! The initial tiling sumcheck in the compact source coordinates.
use super::*;
use crate::verifier::shape::offset;
use pcs::stack_open::{RingSwitchClaim, RingSwitchOpen};
use primitives::bit_fold::{BLOCK, BitFold};

mod product;
mod slices;
use product::word_product;
use slices::{Projection, projections};

struct Piece {
    base: usize,
    point: Vec<F128>,
    scale: F128,
}
fn pieces(
    s: &Shape,
    queries: &[(&LocalPoint, F128)],
    #[cfg(feature = "bitz")] products: Option<(Vec<E>, F128)>,
) -> Vec<Piece> {
    use crate::verifier::prover::eq_index;
    let mut out = vec![];
    for &(r, w) in queries {
        let (x, y, z) = (native_point(&r.a), native_point(&r.y), native_point(&r.z));
        for t in &s.header.tiles {
            let c = t.component as usize;
            let a = usize::from(t.local.free_bits);
            let b = usize::from(t.instance_bits);
            let weight = w
                * eq_index(&z, c)
                * eq_index(&x[a..], t.local.offset as usize >> a)
                * eq_index(
                    &y[b..],
                    offset(u64::from(s.statement.counts[c]), b) as usize >> b,
                );
            if weight != F128::ZERO {
                out.push(Piece {
                    base: t.source_offset as usize,
                    point: if s.program.whole_word(t) {
                        [&x[..6], &y[..b], &x[6..a]].concat()
                    } else {
                        [&y[..b], &x[..a]].concat()
                    },
                    scale: weight,
                });
            }
        }
    }
    #[cfg(feature = "bitz")]
    if let Some((point, mix)) = products {
        out.extend(
            bitz::pieces(s, &point)
                .into_iter()
                .map(|(base, point, scale)| Piece {
                    base,
                    point: native_point(&point),
                    scale: mix * native(scale),
                }),
        );
    }
    out
}
/// Integrate the high coordinates of each tile first. The first rounds can
/// then run on small tables in cache. Once their challenges are known, the
/// donor bit-fold kernel binds a whole group of source words in one pass.
fn bits<const LANES: usize, const BYTES: usize>(
    ps: &mut ProverState,
    stack: &[F64],
    width: usize,
    mut pieces: Vec<Piece>,
) -> RingSwitchClaim {
    debug_assert_eq!(BYTES, 8 * LANES);
    let extra = LANES.ilog2() as usize;
    let low_bits = 6 + extra;
    let size = 1 << low_bits;
    let mut low = Vec::new();
    let mut jobs = Vec::with_capacity(pieces.len());
    let mut selectors = std::collections::HashMap::new();
    for pc in &pieces {
        let h = pc.point.len().min(low_bits);
        let address = pc.base % size;
        // Patches with the same low selector share one quadratic product:
        // sum_s (scale_s * eq_low * witness_s) = eq_low * sum_s (scale_s * witness_s).
        let id = *selectors
            .entry((address, &pc.point[..h]))
            .or_insert_with(|| {
                let mut lo = vec![F128::ZERO; size];
                lo[address..address + (1 << h)].copy_from_slice(&eq_table(&pc.point[..h]));
                low.push(lo);
                low.len() - 1
            });
        // Fixed low address bits also need the witness at their siblings.
        jobs.push(Projection {
            base: (pc.base >> low_bits) * LANES,
            point: &pc.point[h..],
            group: id,
            scale: pc.scale,
        });
    }
    let sums = projections::<LANES>(stack, &jobs, low.len());
    let mut low: Vec<_> = low.into_iter().zip(sums).collect();
    let ids: Vec<_> = jobs.into_iter().map(|job| job.group).collect();
    if low.is_empty() {
        low.push((vec![F128::ZERO; size], vec![F128::ZERO; size]));
    }
    let point = poly::many_products(ps, &mut low);
    for (pc, id) in pieces.iter_mut().zip(ids) {
        pc.scale *= low[id].0[0];
        pc.base >>= low_bits;
        pc.point.drain(..pc.point.len().min(low_bits));
    }
    let values = bind_words::<BYTES>(stack, &point);
    let (high, v) = word_product(ps, width - extra, pieces, values);
    ps.add_scalar(v);
    let suffix = [&point[6..], &high].concat();
    let all = Projection {
        base: 0,
        point: &suffix,
        group: 0,
        scale: F128::ONE,
    };
    let slices = projections::<1>(stack, &[all], 1).pop().unwrap();
    ps.add_scalars(&slices);
    RingSwitchClaim {
        suffix_point: suffix,
        s_hat_v: Some(slices),
    }
}

// On AVX2 without GFNI, the donor's row fold looks up 64 byte tables.
// Transpose a 64-by-64 block so its column fold can use vector shuffles.
#[cfg(all(
    target_arch = "x86_64",
    target_feature = "avx2",
    not(target_feature = "gfni")
))]
#[target_feature(enable = "avx2")]
fn fold_wide(rows: &[[u8; 64]], fold: &BitFold, out: &mut [F128; BLOCK]) {
    use core::arch::x86_64::_mm256_set_m128i;

    let mut columns = [[0u8; BLOCK]; 64];
    for (k, group) in columns.as_chunks_mut::<16>().0.iter_mut().enumerate() {
        for first in [0, 32] {
            // Each 128-bit lane carries one 16-row square.
            let mut block = std::array::from_fn(|i| {
                _mm256_set_m128i(
                    primitives::load_at(&rows[first + 16 + i], 16 * k),
                    primitives::load_at(&rows[first + i], 16 * k),
                )
            });
            primitives::bits::transpose_bytes16x16_per_lane256(&mut block);
            for (column, bytes) in group.iter_mut().zip(block) {
                primitives::store_at(column, first, bytes);
            }
        }
    }
    fold.fold_columns(&columns, out);
}

fn bind_words<const BYTES: usize>(stack: &[F64], point: &[F128]) -> Vec<F128> {
    let lanes = BYTES / 8;
    let n = stack.len().div_ceil(lanes);
    let fold = BitFold::new(&eq_table(point));
    // The first word round pairs an odd tail with a zero sibling.
    let mut values = vec![F128::ZERO; n.next_multiple_of(2)];
    values.truncate(n);
    parallel::chunks_mut(&mut values, BLOCK, |i, out| {
        let start = BLOCK * i * lanes;
        let words = &stack[start..stack.len().min(start + BLOCK * lanes)];
        if words.iter().all(|&w| w == F64::ZERO) {
            return;
        }
        #[cfg(target_endian = "little")]
        if words.len() == BLOCK * lanes {
            let rows: &[[u8; BYTES]] = primitives::cast_slice(words);
            if rows[1..] == rows[..BLOCK - 1] {
                let mut first = [F128::ZERO; BLOCK];
                fold.fold_block(&rows[..1], &mut first);
                out.fill(first[0]);
                return;
            }
            #[cfg(all(
                target_arch = "x86_64",
                target_feature = "avx2",
                not(target_feature = "gfni")
            ))]
            if BYTES == 64 {
                // SAFETY: AVX2 is enabled at compile time.
                unsafe {
                    fold_wide(
                        primitives::cast_slice(words),
                        &fold,
                        out.try_into().unwrap(),
                    )
                };
                return;
            }
            fold.fold_block(rows, out.try_into().unwrap());
            return;
        }
        let mut rows = [[0; BYTES]; BLOCK];
        for (row, words) in rows.iter_mut().zip(words.chunks(lanes)) {
            for (dst, w) in row.as_chunks_mut::<8>().0.iter_mut().zip(words) {
                *dst = w.0.to_le_bytes();
            }
        }
        let mut result = [F128::ZERO; BLOCK];
        fold.fold_block(&rows[..out.len()], &mut result);
        out.copy_from_slice(&result[..out.len()]);
    });
    values
}
pub(super) fn claims(
    ps: &mut ProverState,
    s: &Shape,
    stack: &[F64],
    r: &LocalPoint,
    endpoints: Option<&[keccak::Opening; 2]>,
    #[cfg(feature = "bitz")] products: Option<Vec<E>>,
) -> RingSwitchOpen {
    let width = usize::from(s.header.word_bits);
    let mut q = vec![(r, F128::ONE)];
    q.extend(
        endpoints
            .into_iter()
            .flatten()
            .map(|(r, _)| (r, ps.sample())),
    );
    let tiles = pieces(
        s,
        &q,
        #[cfg(feature = "bitz")]
        products.map(|point| (point, ps.sample())),
    );
    // Group eight words when the smaller word-fold buffer offsets the
    // larger 512-entry selectors. Keep the narrower windows on short or
    // heavily fragmented commitments.
    let claim = if width >= 3 && stack.len() / 2048 >= tiles.len().max(512) {
        bits::<8, 64>(ps, stack, width, tiles)
    } else if width >= 2 && stack.len() / 256 >= tiles.len().max(1) {
        bits::<4, 32>(ps, stack, width, tiles)
    } else {
        bits::<1, 8>(ps, stack, width, tiles)
    };
    RingSwitchOpen {
        offset: 0,
        claims: vec![claim],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The full bit-domain product is an independent reference for every
    // message, including fixed addresses whose siblings lie outside the tile.
    #[test]
    fn grouped_bit_rounds_match_the_dense_transcript() {
        let width = 7;
        let piece = |base, bits, seed| Piece {
            base,
            point: (0..bits)
                .map(|i| F128::new(13 * i + seed, 3 * seed + i))
                .collect(),
            scale: F128::new(seed, 29),
        };
        for len in [0, 1, 7, 17, 93, 128] {
            let stack: Vec<F64> = (0..len)
                .map(|i| F64((i as u64 + 17).wrapping_mul(0x9379ab7de4752fc1)))
                .collect();
            let pieces = || {
                vec![
                    piece(0, width + 6, 17),
                    piece(0, width + 6, 17),
                    piece(0, 8, 5),
                    piece(512, 5, 4),
                    piece(521, 0, 88),
                    piece(2048, 10, 23),
                    piece(4096, 9, 12),
                    piece(8191, 0, 3),
                ]
            };
            let mut selector = vec![F128::ZERO; 64 << width];
            for pc in pieces() {
                for (dst, weight) in selector[pc.base..].iter_mut().zip(eq_table(&pc.point)) {
                    *dst += pc.scale * weight;
                }
            }
            let mut witness = vec![F128::ZERO; selector.len()];
            for (bits, word) in witness.chunks_exact_mut(64).zip(&stack) {
                for (j, bit) in bits.iter_mut().enumerate() {
                    *bit = F128::from(F64(word.0 >> j & 1));
                }
            }
            let state = || ProverState::from_label(b"tiled low-coordinate projection");
            let mut reference = state();
            let (point, _, value) = poly::product(&mut reference, selector, witness);
            reference.add_scalar(value);
            let eq = eq_table(&point[6..]);
            let expected = pcs::ring_switch::fold_1b_rows(&stack, &eq[..stack.len()]);
            reference.add_scalars(&expected);
            let mut actual = state();
            let opening = bits::<4, 32>(&mut actual, &stack, width as usize, pieces());
            assert_eq!(opening.suffix_point, point[6..]);
            assert_eq!(opening.s_hat_v.as_deref(), Some(expected.as_slice()));
            assert_eq!(actual.into_proof(), reference.into_proof());
        }
    }

    #[test]
    fn wide_window_matches_four_words_on_full_partial_and_repeated_rows() {
        const WIDTH: usize = 14;
        let stack: Vec<_> = (0..1 << WIDTH)
            .map(|i| {
                let x = match i / 512 {
                    1 => 0,
                    2 => i % 8,
                    _ => i,
                };
                F64((x as u64).wrapping_mul(0x9379ab7de4752fc1))
            })
            .collect();
        for (n, single) in [
            (511, false),
            (512, false),
            (513, false),
            (1536, false),
            (1543, false),
            (8191, true),
            (8192, true),
            (8193, true),
            (stack.len(), false),
            (stack.len(), true),
        ] {
            let pieces = || {
                [(0, WIDTH + 6), (0, WIDTH + 2), (256, 8)]
                    .into_iter()
                    .take(if single { 1 } else { 3 })
                    .map(|(base, bits)| Piece {
                        base,
                        point: (0..bits)
                            .map(|i| F128::new(11 * i as u64 + bits as u64, 31 + i as u64))
                            .collect(),
                        scale: F128::new(3, bits as u64),
                    })
                    .collect()
            };
            let state = || ProverState::from_label(b"tiled wide window");
            let mut old = state();
            let mut new = state();
            let before = bits::<4, 32>(&mut old, &stack[..n], WIDTH, pieces());
            let after = bits::<8, 64>(&mut new, &stack[..n], WIDTH, pieces());
            assert_eq!(before.suffix_point, after.suffix_point);
            assert_eq!(before.s_hat_v, after.s_hat_v);
            assert_eq!(old.into_proof(), new.into_proof(), "words={n}");
        }
    }
}
