//! Project packed bit columns at each tile's word point. A single tile
//! can fold up to 1,024 groups of LANES adjacent words at a time.
use super::*;
use crate::kernels::packed::{BitColumnWeights, eq_prefix};
use primitives::field::{F128x8, xor_into8};
use std::collections::HashMap;

/// A weighted tile contributing to a shared low-coordinate selector.
pub(super) struct Projection<'a> {
    pub base: usize,
    pub point: &'a [F128],
    pub group: usize,
    pub scale: F128,
}

fn add_scaled(dst: &mut [F128], src: &[F128], scale: F128) {
    debug_assert_eq!(dst.len(), src.len());
    debug_assert!(dst.len().is_multiple_of(8));
    let pairs = dst
        .as_chunks_mut::<8>()
        .0
        .iter_mut()
        .zip(src.as_chunks::<8>().0);
    if scale == F128::ONE {
        for (out, v) in pairs {
            xor_into8(out, v);
        }
    } else {
        let weight = F128x8::splat(scale);
        for (out, v) in pairs {
            xor_into8(out, &(F128x8::from_array(v) * weight).to_array());
        }
    }
}

/// For each aligned tile, integrate its high coordinates and retain every
/// bit in a group of adjacent words. Later sumcheck challenges bind that group.
pub(super) fn projections<const LANES: usize>(
    stack: &[F64],
    tiles: &[Projection<'_>],
    groups: usize,
) -> Vec<Vec<F128>> {
    let words: &[u64] = primitives::cast_slice(stack);
    let mut indices = HashMap::new();
    let mut map_points = Vec::new();
    let mut jobs = Vec::new();
    let mut highs = Vec::with_capacity(tiles.len());
    for (tile, &Projection { base, point, .. }) in tiles.iter().enumerate() {
        // With multiple tiles, keep each interleaved fold within 1,024
        // words so both window widths can skip short repeated blocks.
        let chunk_bits = if tiles.len() == 1 {
            10
        } else if LANES == 8 {
            7
        } else {
            8
        };
        let (low, high) = point.split_at(point.len().min(chunk_bits));
        let size = 1 << low.len();
        let live = words
            .len()
            .saturating_sub(base)
            .div_ceil(LANES)
            .min(1 << point.len());
        let blocks = live.div_ceil(size);
        highs.push(eq_prefix(high, blocks));
        if live == 0 {
            continue;
        }
        let map = *indices.entry(low).or_insert_with(|| {
            map_points.push(low);
            map_points.len() - 1
        });
        // Bound each worker job to eight consecutive blocks.
        for first in (0..blocks).step_by(8) {
            let start = first * size;
            let len = (live - start).min(8 * size);
            let src = &words[base + LANES * start..];
            jobs.push((tile, map, first, &src[..src.len().min(LANES * len)]));
        }
    }
    let maps = parallel::map_collect(map_points.len(), |i| {
        let mut weights = primitives::multilinear::eq_table_serial(map_points[i]);
        weights.resize(weights.len().max(64), F128::ZERO);
        BitColumnWeights::new(&weights)
    });
    // A piece's scale is common to all of its rows. Apply it to each
    // high weight so workers can accumulate straight into selector sums.
    // Allocate only the groups a worker touches, even with fragmented tiles.
    let mut totals = parallel::fold_reduce(
        jobs.len(),
        || vec![Vec::new(); groups],
        |totals, i| {
            let (tile, map, first, words) = jobs[i];
            let Projection { group, scale, .. } = tiles[tile];
            let low = map_points[map];
            let fold = &maps[map];
            let out = &mut totals[group];
            out.resize(LANES * 64, F128::ZERO);
            let mut blocks = words.chunks(LANES << low.len()).enumerate().peekable();
            while let Some((offset, block)) = blocks.next() {
                if block.iter().all(|&word| word == 0) {
                    continue;
                }
                // Equal input blocks share the same column fold.
                let mut mass = highs[tile][first + offset];
                while let Some((j, _)) = blocks.next_if(|&(_, next)| block == next) {
                    mass += highs[tile][first + j];
                }
                let mass = mass * scale;
                for (lane, sums) in out.chunks_exact_mut(64).enumerate() {
                    let v = match low.len() {
                        0..=6 => fold.fold_interleaved::<8, LANES>(block, lane),
                        7 => fold.fold_interleaved::<16, LANES>(block, lane),
                        8 => fold.fold_interleaved::<32, LANES>(block, lane),
                        9 => fold.fold_interleaved::<64, LANES>(block, lane),
                        10 => fold.fold_interleaved::<128, LANES>(block, lane),
                        _ => unreachable!(),
                    };
                    add_scaled(sums, &v, mass);
                }
            }
        },
        |mut a, b| {
            for (dst, src) in a.iter_mut().zip(b) {
                if dst.is_empty() {
                    *dst = src;
                } else if !src.is_empty() {
                    add_scaled(dst, &src, F128::ONE);
                }
            }
            a
        },
    );
    for row in &mut totals {
        row.resize(LANES * 64, F128::ZERO);
    }
    totals
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn column_projections_match_the_pcs_reference_on_partial_and_absent_tiles() {
        let stack: Vec<_> = (0..2659u64)
            .map(|i| F64((71 + i).wrapping_mul(0x9e3779b97f4a7c15)))
            .collect();
        let p: Vec<_> = (0..12).map(|i| F128::new(11 * i, 3 + i)).collect();
        let sizes = [0, 3, 6, 7, 8, 9, 10, 12, 10, 10];
        let points = sizes.map(|h| &p[..h]);
        let bases = [0, 8, 64, 128, 256, 512, 1024, 0, 2048, 3072];
        let specs: Vec<_> = bases
            .iter()
            .zip(&points)
            .enumerate()
            .map(|(group, (&base, &point))| Projection {
                base,
                point,
                group,
                scale: F128::ONE,
            })
            .collect();
        for ((slices, base), q) in projections::<1>(&stack, &specs, specs.len())
            .into_iter()
            .zip(bases)
            .zip(points)
        {
            let eq = eq_table(q);
            let words = stack.get(base..).unwrap_or_default();
            let n = eq.len().min(words.len());
            assert_eq!(
                slices,
                pcs::ring_switch::fold_1b_rows(&words[..n], &eq[..n])
            );
        }
    }

    #[test]
    fn shared_selectors_match_dense_projections_with_repeated_blocks() {
        const LANES: usize = 4;
        const BLOCK: usize = LANES * 256;
        // Include equal nonzero blocks, zero blocks, a worker boundary
        // and a partial block ending in an incomplete lane group.
        let stack: Vec<_> = (0..11 * BLOCK + 7)
            .map(|i| {
                if (3..5).contains(&(i / BLOCK)) {
                    F64::ZERO
                } else {
                    F64((i % BLOCK) as u64 * 41 + 3)
                }
            })
            .collect();
        let p: Vec<_> = (0..12).map(|i| F128::new(17 + i, 3 * i)).collect();
        let tiles = [
            Projection {
                base: 0,
                point: &p,
                group: 0,
                scale: F128::new(3, 7),
            },
            Projection {
                base: 8 * BLOCK,
                point: &p[..10],
                group: 0,
                scale: F128::new(5, 2),
            },
            Projection {
                base: 16 * BLOCK,
                point: &p[..8],
                group: 1,
                scale: F128::ONE,
            },
        ];
        let got = projections::<LANES>(&stack, &tiles, 2);
        let mut expected = vec![vec![F128::ZERO; LANES * 64]; 2];
        for tile in tiles {
            let eq = eq_table(tile.point);
            for lane in 0..LANES {
                let words: Vec<_> = stack
                    .iter()
                    .skip(tile.base + lane)
                    .step_by(LANES)
                    .take(eq.len())
                    .copied()
                    .collect();
                let column = pcs::ring_switch::fold_1b_rows(&words, &eq[..words.len()]);
                for (bit, value) in column.into_iter().enumerate() {
                    expected[tile.group][64 * lane + bit] += tile.scale * value;
                }
            }
        }
        assert_eq!(got, expected);
    }
}
