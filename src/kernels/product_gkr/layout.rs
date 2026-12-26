//! Keep aligned occupied blocks consecutive while folding inside each block.
//! At a block boundary restore only its position inside the next occupied
//! block. The original logical index always determines the equality weight.
use super::{F128, Ones, SplitEq, coarsen, eq_table, next_level};

type Segments = Vec<(usize, usize)>;

/// Both product trees in packed coordinates. Build their layout first so
/// callers can write the products directly to their final leaf positions.
pub(crate) struct Products {
    pub(super) mu: usize,
    pub(super) layout: Layout,
    pub(super) leaves: [Vec<F128>; 2],
    segments: [Segments; 2],
}

impl Products {
    /// Each segment is a logical start and a live length.
    pub(crate) fn new(mu: usize, mut segments: [Segments; 2]) -> Self {
        let layout = Layout::new(&mut segments, mu);
        let grid = &layout.grids[0];
        let leaves = segments.each_ref().map(|side| {
            let len = side.last().map_or(1, |&(start, n)| grid.index(start) + n);
            // Identity-fill in parallel, including all holes. Keep the spare
            // capacity needed by the last radix-four tuple.
            const BLOCK: usize = 512;
            let mut values =
                parallel::map_collect(len.div_ceil(BLOCK), |_| [F128::ONE; BLOCK]).into_flattened();
            values.truncate(len);
            values
        });
        Self {
            mu,
            layout,
            leaves,
            segments,
        }
    }

    /// The first grid preserves every block touched by a segment, so
    /// each column stays contiguous. Return its original logical address.
    pub(crate) fn columns_mut(&mut self) -> [Vec<(usize, &mut [F128])>; 2] {
        let grid = &self.layout.grids[0];
        let mut sides = self.leaves.iter_mut().zip(&self.segments);
        std::array::from_fn(|_| {
            let (leaves, side) = sides.next().unwrap();
            let mut columns = Vec::with_capacity(side.len());
            let mut tail = leaves.as_mut_slice();
            let mut end = 0;
            for &(start, n) in side {
                let offset = grid.index(start);
                let (column, rest) = tail[offset - end..].split_at_mut(n);
                columns.push((start, column));
                end = offset + n;
                tail = rest;
            }
            columns
        })
    }
}

struct Grid {
    // Heights above the leaves. Both boundaries of a packed grid are even.
    start: usize,
    end: usize,
    // Logical block addresses; the final dense grid needs no translation.
    ids: Vec<usize>,
    // Where each block goes once its low coordinates have been folded.
    destinations: Vec<usize>,
    // Identity gaps in this grid's coordinates at its starting height.
    ones: [Ones; 2],
}

impl Grid {
    fn index(&self, i: usize) -> usize {
        if self.ids.is_empty() {
            return i;
        }
        let bits = self.end - self.start;
        let rank = self.ids.binary_search(&(i >> bits)).unwrap();
        (rank << bits) | (i & ((1 << bits) - 1))
    }

    fn expand(&self, v: &[F128], width: usize) -> Vec<F128> {
        let count = self.destinations.len().min(v.len().div_ceil(width));
        let mut out = vec![F128::ONE; width * (self.destinations[count - 1] + 1)];
        for (&i, values) in self.destinations.iter().zip(v.chunks(width)) {
            out[i * width..][..values.len()].copy_from_slice(values);
        }
        out
    }
}

pub(super) struct Layout {
    grids: Vec<Grid>,
}

impl Layout {
    fn new(segments: &mut [Segments; 2], mu: usize) -> Self {
        for side in segments.iter_mut() {
            side.retain(|&(_, n)| n != 0);
            side.sort_unstable_by_key(|&(i, _)| i);
            let mut end = 0;
            for &(i, n) in side.iter() {
                assert!(
                    end <= i && i <= (1usize << mu) && n <= (1usize << mu) - i,
                    "invalid product segment"
                );
                end = i + n;
            }
        }
        let extent = segments
            .iter()
            .flatten()
            .map(|&(i, n)| i + n)
            .max()
            .unwrap_or(1);
        let mut grids = Vec::new();
        let mut start = 0;
        loop {
            // Leaves use the 4 KiB blocks consumed by the existing kernels.
            // Beyond them, sixteen block roots suffice for two radix-four levels.
            let bits = (mu - start).min(if start == 0 { 8 } else { 4 }) & !1;
            let size = 1 << bits;
            let remaining = extent.div_ceil(1 << start);
            let mut ids = Vec::new();
            if bits != 0 && size <= remaining / 2 {
                for &(i, n) in segments.iter().flatten() {
                    ids.extend((i >> (start + bits))..=(i + n - 1) >> (start + bits));
                }
                ids.sort_unstable();
                ids.dedup();
                if ids.len() > remaining / (2 * size) {
                    ids.clear();
                }
            }
            let packed = !ids.is_empty();
            let mut grid = Grid {
                start,
                end: if packed { start + bits } else { mu },
                ids,
                destinations: vec![],
                ones: Default::default(),
            };
            grid.ones = segments.each_ref().map(|side| {
                let mut gaps = Vec::new();
                let mut end = 0;
                for &(i, n) in side.iter() {
                    let a = grid.index(i >> start);
                    let b = grid.index((i + n - 1) >> start) + 1;
                    if end < a {
                        gaps.push(end..a);
                    }
                    end = end.max(b);
                }
                gaps
            });
            grids.push(grid);
            if !packed {
                break;
            }
            start += bits;
        }
        for i in 1..grids.len() {
            let (before, after) = grids.split_at_mut(i);
            let g = before.last_mut().unwrap();
            g.destinations = g.ids.iter().map(|&id| after[0].index(id)).collect();
        }
        Self { grids }
    }

    pub(super) fn layers(&self, leaves: [Vec<F128>; 2], mu: usize) -> [Vec<Vec<F128>>; 2] {
        let mut leaves = leaves.into_iter().enumerate();
        std::array::from_fn(|_| {
            let (side, mut values) = leaves.next().unwrap();
            let mut layers: Vec<_> = (0..=mu).map(|_| Vec::new()).collect();
            let mut grid = 0;
            for level in (0..=mu).step_by(2) {
                if grid + 1 < self.grids.len() && level == self.grids[grid].end {
                    values = self.grids[grid].expand(&values, 1);
                    grid += 1;
                }
                if level + 2 <= mu {
                    let ones = self.ones(side, level + 2);
                    let parents = next_level(&values, &ones);
                    layers[level] = std::mem::replace(&mut values, parents);
                } else {
                    if level < mu {
                        layers[mu] = vec![values[0] * values.get(1).copied().unwrap_or(F128::ONE)];
                    }
                    layers[level] = values;
                    break;
                }
            }
            layers
        })
    }

    pub(super) fn ones(&self, side: usize, layer: usize) -> Ones {
        let grid = &self.grids[self.grids.partition_point(|g| g.end < layer)];
        coarsen(&grid.ones[side], layer - grid.start)
    }

    pub(super) fn block_rounds(&self, layer: usize, point: &[F128]) -> Vec<BlockRounds<'_>> {
        self.grids
            .windows(2)
            .filter(|grids| grids[0].end >= layer)
            .map(|grids| {
                let grid = &grids[0];
                let low = grid.end - layer;
                let high = block_weights(&grid.ids, &point[low..]);
                BlockRounds {
                    low,
                    high,
                    grid,
                    gaps: &grids[1].ones,
                }
            })
            .collect()
    }
}

// Each occupied block still uses its original logical index. Chunk the
// high coordinates so neighboring blocks can reuse the same factors.
fn block_weights(ids: &[usize], point: &[F128]) -> Vec<F128> {
    if ids.len() < 32 {
        return ids
            .iter()
            .map(|&id| crate::verifier::prover::eq_index(point, id))
            .collect();
    }
    let bits = (ids.len().ilog2() as usize - 1).min(10);
    let tables: Vec<_> = point
        .chunks(bits)
        .map(primitives::multilinear::eq_table_serial)
        .collect();
    ids.iter()
        .map(|&i| {
            let mut id = i;
            let mut weight = F128::ONE;
            for table in &tables {
                weight *= table[id & (table.len() - 1)];
                id >>= bits;
            }
            weight
        })
        .collect()
}

pub(super) struct BlockRounds<'a> {
    pub low: usize,
    high: Vec<F128>,
    grid: &'a Grid,
    gaps: &'a [Ones; 2],
}

impl BlockRounds<'_> {
    pub(super) fn equality(&self, low: &[F128]) -> SplitEq {
        let lo = eq_table(low);
        if lo.len() >= 8 {
            return SplitEq::from_tables(lo, self.high.clone(), vec![]);
        }
        // A vertical lane straddles blocks here. Supply its eight actual
        // weights, including the original high-coordinate factor of each block.
        let mut table: Vec<_> = self
            .high
            .iter()
            .flat_map(|&h| lo.iter().map(move |&l| h * l))
            .collect();
        table.resize(table.len().next_power_of_two().max(8), F128::ZERO);
        SplitEq::from_tables(table, vec![F128::ONE], vec![])
    }

    pub(super) fn expand(&self, trees: &mut [super::QuaternaryLayerState; 2]) {
        for (tree, gaps) in trees.iter_mut().zip(self.gaps) {
            tree.values = self.grid.expand(&tree.values, 4);
            tree.ones.clone_from(gaps);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projected_columns_preserve_offsets_and_identity_gaps() {
        let mut data = Products::new(
            20,
            [
                vec![(904_203, 67), (2, 0), (3, 4_103), (4_127, 5)],
                vec![(3_804, 401)],
            ],
        );
        let grid = &data.layout.grids[0];
        assert!(!grid.ids.is_empty());
        let mut expected = data.leaves.each_ref().map(|x| vec![F128::ONE; x.len()]);
        for (side, runs) in data.segments.iter().enumerate() {
            for &(start, n) in runs {
                for i in start..start + n {
                    expected[side][grid.index(i)] = F128::new(i as u64, side as u64 + 9);
                }
            }
        }
        for (side, columns) in data.columns_mut().into_iter().enumerate() {
            for (start, column) in columns {
                for (i, slot) in column.iter_mut().enumerate() {
                    *slot = F128::new((start + i) as u64, side as u64 + 9);
                }
            }
        }
        assert_eq!(data.leaves, expected);
        let empty = Products::new(0, [vec![], vec![(0, 0)]]);
        assert_eq!(empty.leaves, [vec![F128::ONE], vec![F128::ONE]]);
    }

    #[test]
    fn sparse_block_weights_keep_high_bits() {
        let point: Vec<_> = (0..31).map(|i| F128::new(i * 17 + 11, i * 3 + 5)).collect();
        for len in [0, 1, 31, 32, 65, 2049] {
            let ids: Vec<_> = (0..len).map(|i| (i << 19) ^ (i * 73)).collect();
            let expected: Vec<_> = ids
                .iter()
                .map(|&i| crate::verifier::prover::eq_index(&point, i))
                .collect();
            assert_eq!(block_weights(&ids, &point), expected);
        }
    }
}
