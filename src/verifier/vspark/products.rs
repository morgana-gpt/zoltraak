//! Compile projected products from the dictionary, once at key construction.
//! A copied sequence of input bits in a packed port is one dot product.
//! The transpose reuses the same sequence and scatters the weighted row.
use super::{BLOCK, Block, Dictionary, F128, Program, Window};
use crate::K;
use primitives::field::{F64, F128Unreduced};
use std::ops::Range;

// A transpose job owns one contiguous range of the live column vector.
// Both directions share these local indices and the same packed row lists.
#[cfg_attr(
    feature = "generated-vspark",
    derive(serde::Serialize, serde::Deserialize)
)]
struct Pack {
    rows: Range<usize>,
    columns: Range<usize>,
    first: usize,
}

#[cfg_attr(
    feature = "generated-vspark",
    derive(serde::Serialize, serde::Deserialize)
)]
pub(super) struct Products {
    pub(super) rows: Vec<u128>,
    pub(super) columns: Vec<u128>,
    blocks: Vec<ColumnBlock>,
    outputs: Vec<usize>,
}

#[derive(Default)]
#[cfg_attr(
    feature = "generated-vspark",
    derive(serde::Serialize, serde::Deserialize)
)]
struct ColumnBlock {
    copies: Vec<(usize, usize)>,
    packs: Vec<Pack>,
    #[cfg_attr(
        feature = "generated-vspark",
        serde(with = "super::prepared::weighted")
    )]
    weighted: Vec<(usize, usize, F128)>,
}

impl super::VsparkMatrix {
    // Count the compiled plan on demand, even when a WG2-only key has
    // released the original tensor. No need to expand the dictionary.
    pub(super) fn product_stats(&self) -> crate::verifier::LinearLayerStats {
        let p = &self.products;
        let mut s = crate::verifier::LinearLayerStats {
            component_bits: self.program.z(),
            input_bits: self.program.input_bits,
            output_bits: self.program.output_bits,
            support_rows: p.rows.len(),
            support_columns: p.columns.len(),
            nonzeros: 0,
            copies: 0,
            weighted: 0,
            packed_columns: 0,
            packed_rows: 0,
            point: self.point.stats(),
            fresh: self.fresh.stats(),
        };
        for block in &p.blocks {
            s.copies += block.copies.len();
            s.weighted += block.weighted.len();
            for pack in &block.packs {
                s.packed_columns += pack.columns.len();
                s.packed_rows += pack.rows.len();
                s.nonzeros += pack.columns.len() * pack.rows.len();
            }
        }
        s.nonzeros += s.copies + s.weighted;
        s
    }
}

fn basis(bit: usize) -> F128 {
    if bit < 64 {
        F128::new(1 << bit, 0)
    } else {
        F128::new(0, 1 << (bit - 64))
    }
}

// A consecutive range of basis bits in one logical output row. Keep
// identity leaves packed, even when they cross a physical tuple boundary.
#[derive(Clone, Copy)]
struct Span {
    row: u128,
    column: u128,
    weight: u128,
    len: usize,
}

fn spans(p: &Program, d: &Dictionary, windows: &[Window<'_>]) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for image in windows.chunk_by(|a, b| a.component == b.component && a.channel == b.channel) {
        let map = image[0].map;
        let component = (image[0].component as u128) << (1 + p.input_bits);
        let mut emit = |w: &Window<'_>, target: usize, column: u128, len: usize| {
            let mut pos = target.max(w.range.start);
            let end = (target + len).min(w.range.end);
            let width = 1 << w.basis;
            while pos < end {
                let bit = w.target + (pos - w.range.start);
                let first = bit & (width - 1);
                let n = (width - first).min(end - pos);
                let row = (((bit >> w.basis) << 3) | w.channel) as u128;
                let column = component | (column + 2 * (pos - target) as u128);
                let weight = 1u128 << first;
                // A field scale can map one source bit to dozens of bits
                // in the same packed row. Fold its adjacent contributions
                // before the global sort. Identity spans stay packed.
                if n == 1
                    && let Some(prev) = out.last_mut()
                    && prev.len == 1
                    && prev.row == row
                    && prev.column == column
                {
                    prev.weight ^= weight;
                } else {
                    out.push(Span {
                        row,
                        column,
                        weight,
                        len: n,
                    });
                }
                pos += n;
            }
        };
        for w in image {
            for pos in w.constant_bits() {
                emit(w, pos, 1, 1);
            }
        }
        // Walk the graph once per image. Windows are ordered, disjoint
        // physical intervals. Only a leaf spanning a boundary is split.
        // A general base-field scale is represented by the sum of the
        // powers in its multiplier, all at the same placement. Combine
        // these powers before expanding the 64 source columns.
        let mut project =
            |source: usize, target: usize, height: usize, scale: u64, binary: &[u16]| {
                let end = target + height;
                let start = image.partition_point(|w| w.range.end <= target);
                for w in image[start..].iter().take_while(|w| w.range.start < end) {
                    if scale == 1 {
                        emit(w, target, 2 * source as u128, 64);
                        continue;
                    }
                    let mut entry = |column, row| {
                        emit(w, target + row, 2 * (source + column) as u128, 1);
                    };
                    for &e in binary {
                        entry((e >> 6) as usize, (e & 63) as usize);
                    }
                    if scale != 0 {
                        for j in 0..64 {
                            bits((K(scale) * K(1 << j)).0, |i| entry(j, i));
                        }
                    }
                }
            };
        let mut pending: Option<(usize, usize, u64)> = None;
        d.leaves(map.matrix(), |source, target, leaf| {
            if let Some((s, t, k)) = pending.as_mut() {
                if (*s, *t) == (source, target)
                    && let Block::MulPower(bit) = leaf
                {
                    *k ^= 1 << bit;
                    return;
                }
                project(*s, *t, 64, *k, &[]);
                pending = None;
            }
            match leaf {
                Block::Binary { entries, rows, .. } => project(source, target, *rows, 0, entries),
                Block::MulPower(bit) => pending = Some((source, target, 1 << bit)),
                Block::Sum { .. } => unreachable!(),
            }
        });
        if let Some((s, t, k)) = pending {
            project(s, t, 64, k, &[]);
        }
    }
    out
}

impl Products {
    pub(super) fn new(p: &Program, d: &Dictionary, windows: &[Window<'_>]) -> Self {
        let mut spans = spans(p, d, windows);
        spans.sort_unstable_by_key(|s| (s.row, s.column));
        let mut columns: Vec<_> = spans
            .iter()
            .flat_map(|s| (0..s.len).map(move |i| s.column + 2 * i as u128))
            .collect();
        columns.sort_unstable();
        columns.dedup();
        let mut packed = Vec::new();
        let mut result = Self {
            rows: Vec::new(),
            outputs: Vec::new(),
            blocks: (0..columns.len().div_ceil(BLOCK))
                .map(|_| ColumnBlock::default())
                .collect(),
            columns,
        };
        // Combine overlaps one row at a time. This also handles selector 1
        // landing between the first two physical columns of a packed word.
        let mut terms = Vec::new();
        let mut entries = Vec::new();
        for row_spans in spans.chunk_by(|a, b| a.row == b.row) {
            let row = result.rows.len();
            result.rows.push(row_spans[0].row);
            terms.clear();
            for span in row_spans {
                let mut col = result.columns.binary_search(&span.column).unwrap();
                for i in 0..span.len {
                    if result.columns[col] != span.column + 2 * i as u128 {
                        col += 1;
                    }
                    terms.push((col, span.weight << i));
                    col += 1;
                }
            }
            terms.sort_unstable();
            entries.clear();
            for group in terms.chunk_by(|a, b| a.0 == b.0) {
                let weight = F128::from(group.iter().fold(0u128, |v, x| v ^ x.1));
                if weight != F128::ZERO {
                    entries.push((group[0].0, weight));
                }
            }
            let mut i = 0;
            while i < entries.len() {
                let (col, weight) = entries[i];
                let first = u128::from(weight).trailing_zeros() as usize;
                let mut n = 0;
                while i + n < entries.len()
                    && first + n < 128
                    && entries[i + n] == (col + n, basis(first + n))
                {
                    n += 1;
                }
                if n >= 2 {
                    packed.push((col, n, first, row));
                } else if weight == F128::ONE {
                    result.blocks[col / BLOCK].copies.push((row, col % BLOCK));
                } else {
                    result.blocks[col / BLOCK]
                        .weighted
                        .push((row, col % BLOCK, weight));
                }
                i += n.max(1);
            }
        }
        // Identical word placements can feed many destinations. A forward
        // product computes that word once. Its transpose first sums the
        // destination weights, then spreads one weight across the same bits.
        packed.sort_unstable();
        for group in packed.chunk_by(|x, y| (x.0, x.1, x.2) == (y.0, y.1, y.2)) {
            let (col, n, first, _) = group[0];
            let start = result.outputs.len();
            result.outputs.extend(group.iter().map(|entry| entry.3));
            // A pack can straddle a block boundary. Both pieces contribute
            // to the same rows, with the second continuing the basis powers.
            let mut offset = 0;
            while offset < n {
                let index = col + offset;
                let local = index % BLOCK;
                let len = (n - offset).min(BLOCK - local);
                result.blocks[index / BLOCK].packs.push(Pack {
                    rows: start..result.outputs.len(),
                    columns: local..local + len,
                    first: first + offset,
                });
                offset += len;
            }
        }
        result
    }

    pub(super) fn forward(&self, columns: &[F128]) -> Vec<F128> {
        assert_eq!(columns.len(), self.columns.len());
        let mut out = vec![F128::ZERO; self.rows.len()];
        for (block, input) in self.blocks.iter().zip(columns.chunks(BLOCK)) {
            block.forward(input, &self.outputs, &mut out);
        }
        out
    }

    pub(super) fn backward(&self, rows: &[F128]) -> Vec<F128> {
        assert_eq!(rows.len(), self.rows.len());
        // The live support can span millions of columns. Initialize it in
        // parallel as well so the first pass over the output scales with it.
        let mut out = parallel::map_collect(self.columns.len(), |_| F128::ZERO);
        parallel::chunks_mut(&mut out, BLOCK, |i, columns| {
            self.blocks[i].backward(rows, &self.outputs, columns);
        });
        out
    }
}

impl ColumnBlock {
    fn forward(&self, columns: &[F128], outputs: &[usize], out: &mut [F128]) {
        for &(row, col) in &self.copies {
            out[row] += columns[col];
        }
        for pack in &self.packs {
            let mut sum = F128Unreduced::ZERO;
            let input = &columns[pack.columns.clone()];
            if pack.first + input.len() <= 64 {
                for (i, &v) in input.iter().enumerate() {
                    sum ^= v.mul_base_unreduced(F64(1 << (pack.first + i)));
                }
            } else {
                for (i, &v) in input.iter().enumerate() {
                    sum ^= v.mul_unreduced(basis(pack.first + i));
                }
            }
            let value = sum.reduce();
            for &row in &outputs[pack.rows.clone()] {
                out[row] += value;
            }
        }
        for &(row, col, weight) in &self.weighted {
            out[row] += columns[col] * weight;
        }
    }

    fn backward(&self, rows: &[F128], outputs: &[usize], out: &mut [F128]) {
        for &(row, col) in &self.copies {
            out[col] += rows[row];
        }
        for pack in &self.packs {
            let v = outputs[pack.rows.clone()]
                .iter()
                .map(|&row| rows[row])
                .sum::<F128>();
            for (i, dst) in out[pack.columns.clone()].iter_mut().enumerate() {
                *dst += scale(v, pack.first + i);
            }
        }
        for &(row, col, weight) in &self.weighted {
            out[col] += rows[row] * weight;
        }
    }
}

fn scale(v: F128, bit: usize) -> F128 {
    if bit < 64 {
        v.mul_base(F64(1 << bit))
    } else {
        v * basis(bit)
    }
}

fn bits(mut bits: u64, mut visit: impl FnMut(usize)) {
    while bits != 0 {
        visit(bits.trailing_zeros() as usize);
        bits &= bits - 1;
    }
}
