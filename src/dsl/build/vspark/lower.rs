use super::{ComponentMatrices, IMAGES, hierarchy};
use crate::dsl::build::{AffineDefinition, BuiltComponent, Source, wiring};
use crate::vspark::{AffineMap, Dictionary, Matrix, MatrixId, Term};
use crate::{E, K};
use std::collections::BTreeMap;

// Each occupied (output word, witness word) stores 64 packed columns.
// Keeping the output word first makes a slice a range query.
type Columns = [u64; 64];
pub(super) struct Transform {
    pub(super) constant: Vec<u64>,
    pub(super) blocks: BTreeMap<(usize, usize), Box<Columns>>,
}

impl Transform {
    fn zero(bits: usize) -> Self {
        Self {
            constant: vec![0; bits.div_ceil(64)],
            blocks: BTreeMap::new(),
        }
    }

    fn block(&mut self, row: usize, col: usize) -> &mut Columns {
        self.blocks
            .entry((row, col))
            .or_insert_with(|| Box::new([0; 64]))
    }

    fn witness(&mut self, src: usize, dst: usize, len: usize) {
        wiring::chunks(src, dst, len, |s, d, mask| {
            let block = self.block(d / 64, s / 64);
            for i in 0..mask.count_ones() as usize {
                block[s % 64 + i] ^= 1 << (d % 64 + i);
            }
        });
    }

    /// Compose one extracted run with its argument, including the affine bias.
    fn add(&mut self, arg: &Self, src: usize, dst: usize, len: usize) {
        wiring::chunks(src, dst, len, |s, d, mask| {
            let slice = |v: u64| ((v >> (s % 64)) & mask) << (d % 64);
            self.constant[d / 64] ^= slice(arg.constant[s / 64]);
            let r = s / 64;
            for (&(_, col), columns) in arg.blocks.range((r, 0)..=(r, usize::MAX)) {
                let out = self.block(d / 64, col);
                for (y, &x) in out.iter_mut().zip(columns.iter()) {
                    *y ^= slice(x);
                }
            }
        });
    }

    // Apply the four K-linear blocks of multiplication in E to each input
    // column. This also handles operands produced by arbitrary affine helpers.
    fn scale(arg: &Self, k: E) -> Self {
        let mut out = Self::zero(128);
        let c = E::new(arg.constant[0], arg.constant[1]) * k;
        out.constant.copy_from_slice(&[c.c0, c.c1]);
        for (&(r, col), columns) in &arg.blocks {
            let factor = if r == 0 { k } else { E::new(0, 1) * k };
            for (row, coefficient) in [factor.c0, factor.c1].into_iter().enumerate() {
                if coefficient == 0 {
                    continue;
                }
                let dst = out.block(row, col);
                for (y, &x) in dst.iter_mut().zip(columns.iter()) {
                    *y ^= (K(coefficient) * K(x)).0;
                }
            }
        }
        out
    }

    fn finish(
        self,
        rows: usize,
        cols: usize,
        dict: &mut Dictionary,
        mode: &mut super::Mode,
    ) -> AffineMap {
        let mut terms = Vec::new();
        for ((r, c), block) in self.blocks {
            if block.iter().all(|&v| v == 0) {
                continue;
            }
            let (source, target) = (c * 64, r * 64);
            let height = (rows - target).min(64);
            let width = (cols - source).min(64);
            let matrix = leaf(dict, height, &block[..width]);
            terms.push(Term {
                source,
                target,
                matrix,
            });
        }
        let matrix = mode.intern(dict, rows, cols, terms);
        dict.affine(matrix, self.constant)
    }
}

pub(super) fn sum(dict: &mut Dictionary, rows: usize, cols: usize, terms: Vec<Term>) -> MatrixId {
    match terms.as_slice() {
        [t] if dict.get(t.matrix).dimensions() == (rows, cols) => t.matrix,
        _ => dict.intern(Matrix::Sum { rows, cols, terms }),
    }
}

pub(super) fn leaf(dict: &mut Dictionary, rows: usize, columns: &[u64]) -> MatrixId {
    // The image of 1 fixes the candidate. Verify all basis vectors before
    // representing this block by multiplication in K.
    if rows == 64
        && columns.len() == 64
        && columns[0] != 0
        && columns
            .iter()
            .enumerate()
            .all(|(i, &v)| v == (K(columns[0]) * K(1 << i)).0)
    {
        let mut mask = columns[0];
        let mut terms = Vec::new();
        while mask != 0 {
            let matrix = dict.intern(Matrix::MulPower(mask.trailing_zeros()));
            terms.push(Term {
                source: 0,
                target: 0,
                matrix,
            });
            mask &= mask - 1;
        }
        if terms.len() == 1 {
            return terms[0].matrix;
        }
        return dict.intern(Matrix::Sum {
            rows,
            cols: 64,
            terms,
        });
    }
    // Traverse source columns and enumerate their set bits low to high.
    let mut entries = Vec::new();
    for (col, &column) in columns.iter().enumerate() {
        let mut bits = column;
        while bits != 0 {
            entries.push(((col as u16) << 6) | bits.trailing_zeros() as u16);
            bits &= bits - 1;
        }
    }
    dict.intern(Matrix::Binary {
        rows,
        cols: columns.len(),
        entries: entries.into_boxed_slice(),
    })
}

pub(super) fn component(
    c: &BuiltComponent,
    dict: &mut Dictionary,
    mode: &mut super::Mode,
) -> ComponentMatrices {
    // Expression IDs are topological. Private execution values have no formula.
    let mut memo: Vec<Option<Transform>> = Vec::with_capacity(c.ir.exprs.len());
    for expr in &c.ir.exprs {
        let Some(expr) = expr else {
            memo.push(None);
            continue;
        };
        let mut out = Transform::zero(expr.bits);
        out.constant[..expr.constant.len()].copy_from_slice(&expr.constant);
        for t in &expr.terms {
            match t.source {
                Source::Witness(w) => out.witness(
                    c.witness.offset(w.location) + t.src_offset,
                    t.dst_offset,
                    t.length,
                ),
                Source::Application(id, lane) => {
                    let app = &c.applications()[id];
                    let arg = |i: usize| {
                        memo[app.arguments[i].id]
                            .as_ref()
                            .expect("private affine input")
                    };
                    let (width, applied) = match c.definitions()[app.definition].as_ref() {
                        AffineDefinition::FieldScale(k) => (128, Transform::scale(arg(0), *k)),
                        AffineDefinition::Binary(b) => {
                            let f = &b.outputs()[lane];
                            let mut y = Transform::zero(f.bits);
                            y.constant.copy_from_slice(&f.constant);
                            for run in &f.terms {
                                y.add(arg(run.source), run.src_offset, run.dst_offset, run.length);
                            }
                            (f.bits, y)
                        }
                    };
                    // Helper outputs are usually whole expressions. Move their
                    // block maps straight into the memo in that case.
                    if expr.terms.len() == 1
                        && expr.constant.is_empty()
                        && t.src_offset == 0
                        && t.dst_offset == 0
                        && t.length == expr.bits
                        && t.length == width
                    {
                        out = applied;
                    } else {
                        out.add(&applied, t.src_offset, t.dst_offset, t.length);
                    }
                }
            }
        }
        out.blocks.retain(|_, block| block.iter().any(|&v| v != 0));
        memo.push(Some(out));
    }
    let source = (!matches!(mode, super::Mode::Flat) && !c.scopes().is_empty())
        .then(|| hierarchy::Axis::new(&c.witness));
    let maps = IMAGES.map(|image| {
        let layout = c.image_layout(image);
        let mut out = Transform::zero(layout.bits);
        for t in c.targets().filter(|t| t.location.image == image) {
            let x = memo[t.expression.id]
                .as_ref()
                .expect("private matrix operand");
            out.add(x, 0, layout.offset(t.location), t.location.bits);
        }
        if let Some(x) = &source {
            hierarchy::finish(out, x, &hierarchy::Axis::new(layout), dict, mode)
        } else {
            out.finish(layout.bits, c.witness.bits, dict, mode)
        }
    });
    ComponentMatrices::new(c.witness.bits, maps)
}
