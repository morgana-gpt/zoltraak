//! Compile projected products from the dictionary, once at key construction.
//! A copied sequence of input bits in a packed port is one dot product.
//! The transpose reuses the same sequence and scatters the weighted row.
use super::{Block, Dictionary, F128, Program, Window};
use crate::K;
use primitives::field::{F64, F128Unreduced};
use std::ops::Range;

struct Pack {
    rows: Range<usize>,
    columns: Range<usize>,
    first: usize,
}

pub(super) struct Products {
    pub(super) rows: Vec<u128>,
    pub(super) columns: Vec<u128>,
    copies: Vec<(usize, usize)>,
    packs: Vec<Pack>,
    outputs: Vec<usize>,
    weighted: Vec<(usize, usize, F128)>,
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
    first: usize,
    len: usize,
}

fn spans(p: &Program, d: &Dictionary, windows: &[Window<'_>]) -> Vec<Span> {
    let mut out = Vec::new();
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
                out.push(Span {
                    row: (((bit >> w.basis) << 3) | w.channel) as u128,
                    column: component | (column + 2 * (pos - target) as u128),
                    first,
                    len: n,
                });
                pos += n;
            }
        };
        for w in image {
            for i in w.range.start / 64..w.range.end.div_ceil(64) {
                bits(map.constant()[i], |bit| emit(w, i * 64 + bit, 1, 1));
            }
        }
        // Walk the graph once per image. Windows are ordered, disjoint
        // physical intervals. Only a leaf spanning a boundary is split.
        d.leaves(map.matrix(), |source, target, leaf| {
            let end = target + leaf.dimensions().0;
            let start = image.partition_point(|w| w.range.end <= target);
            for w in image[start..].iter().take_while(|w| w.range.start < end) {
                let mut entry = |column, row| {
                    emit(w, target + row, 2 * (source + column) as u128, 1);
                };
                match leaf {
                    Block::Binary { entries, .. } => {
                        for &e in entries {
                            entry((e >> 6) as usize, (e & 63) as usize);
                        }
                    }
                    Block::MulPower(0) => emit(w, target, 2 * source as u128, 64),
                    Block::MulPower(k) => {
                        for j in 0..64 {
                            bits((K(1 << k) * K(1 << j)).0, |i| entry(j, i));
                        }
                    }
                    Block::Sum { .. } => unreachable!(),
                }
            }
        });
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
            columns,
            copies: Vec::new(),
            packs: Vec::new(),
            weighted: Vec::new(),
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
                    terms.push((col, span.first + i));
                    col += 1;
                }
            }
            terms.sort_unstable();
            entries.clear();
            for group in terms.chunk_by(|a, b| a.0 == b.0) {
                let weight = group.iter().map(|x| basis(x.1)).sum::<F128>();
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
                    result.copies.push((row, col));
                } else {
                    result.weighted.push((row, col, weight));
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
            result.packs.push(Pack {
                rows: start..result.outputs.len(),
                columns: col..col + n,
                first,
            });
        }
        result
    }

    pub(super) fn forward(&self, columns: &[F128]) -> Vec<F128> {
        assert_eq!(columns.len(), self.columns.len());
        let mut out = vec![F128::ZERO; self.rows.len()];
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
            for &row in &self.outputs[pack.rows.clone()] {
                out[row] += value;
            }
        }
        for &(row, col, weight) in &self.weighted {
            out[row] += columns[col] * weight;
        }
        out
    }

    pub(super) fn backward(&self, rows: &[F128]) -> Vec<F128> {
        assert_eq!(rows.len(), self.rows.len());
        let mut out = vec![F128::ZERO; self.columns.len()];
        for &(row, col) in &self.copies {
            out[col] += rows[row];
        }
        for pack in &self.packs {
            let v = self.outputs[pack.rows.clone()]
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
        out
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
