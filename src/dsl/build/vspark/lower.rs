use super::{ComponentMatrices, IMAGES, Image, hierarchy};
use crate::dsl::build::{AffineDefinition, BuiltComponent, Source, layout, wiring};
use crate::vspark::{AffineMap, Dictionary, Matrix, MatrixId, Term};
use crate::{E, K};
use std::collections::BTreeMap;

// Each occupied (output word, witness word) stores 64 packed columns.
// Keeping the output word first makes a slice a range query.
type Columns = [u64; 64];
pub(in crate::dsl::build) struct Transform {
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
                // Check only the modified blocks, even for a long XOR fold.
                if out.iter().all(|&v| v == 0) {
                    self.blocks.remove(&(d / 64, col));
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
        out.blocks.retain(|_, block| block.iter().any(|&v| v != 0));
        out
    }

    /// Last live bit within one target or tuple, after XOR cancellation.
    /// Inspect the affine constant as well as the columns of each output word.
    pub(in crate::dsl::build) fn live_bits(&self, start: usize, bits: usize) -> usize {
        let end = start + bits;
        for row in (start / 64..end.div_ceil(64)).rev() {
            let mut mask = self.constant[row];
            for (_, columns) in self.blocks.range((row, 0)..=(row, usize::MAX)) {
                mask |= columns.iter().fold(0, |acc, &v| acc | v);
            }
            mask &= u64::MAX >> (64 - (end - row * 64).min(64));
            if mask != 0 {
                return (64 * (row + 1) - mask.leading_zeros() as usize).saturating_sub(start);
            }
        }
        0
    }

    /// Read a bit range as little-endian words. Contributions to the same
    /// word and source bit XOR together when a range starts mid-word.
    pub(in crate::dsl::build) fn visit_words(
        &self,
        start: usize,
        bits: usize,
        mut emit: impl FnMut(usize, Option<usize>, u64),
    ) {
        wiring::chunks(start, 0, bits, |s, d, mask| {
            let mut visit = |column, word: u64| {
                let value = ((word >> (s % 64)) & mask) << (d % 64);
                if value != 0 {
                    emit(d / 64, column, value);
                }
            };
            let r = s / 64;
            visit(None, self.constant[r]);
            for (&(_, col), columns) in self.blocks.range((r, 0)..=(r, usize::MAX)) {
                for (i, &value) in columns.iter().enumerate() {
                    visit(Some(64 * col + i), value);
                }
            }
        });
    }

    /// Cancel the final graph against the sparse columns used for naive
    /// lowering. Work on one image at a time, including unaligned submatrices.
    pub(super) fn matches(
        mut self,
        dict: &Dictionary,
        map: &AffineMap,
        size: (usize, usize),
    ) -> bool {
        if self.constant != map.constant() || dict.get(map.matrix()).dimensions() != size {
            return false;
        }
        dict.column_blocks(map.matrix(), |col, row, columns| {
            wiring::chunks(0, col, columns.len(), |src, dst, mask| {
                let columns = &columns[src..src + mask.count_ones() as usize];
                let shift = row % 64;
                let block = self.block(row / 64, dst / 64);
                for (v, &bits) in block[dst % 64..].iter_mut().zip(columns) {
                    *v ^= bits << shift;
                }
                if shift != 0 && columns.iter().any(|bits| bits >> (64 - shift) != 0) {
                    let next = self.block(row / 64 + 1, dst / 64);
                    for (v, &bits) in next[dst % 64..].iter_mut().zip(columns) {
                        *v ^= bits >> (64 - shift);
                    }
                }
            });
        });
        self.blocks.values().all(|b| b.iter().all(|&v| v == 0))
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

#[derive(Default)]
struct Operand {
    reads: usize,
    value: Option<Transform>,
}

impl Operand {
    fn consume<T>(&mut self, f: impl FnOnce(&mut Transform, bool) -> T) -> T {
        self.reads -= 1;
        let last = self.reads == 0;
        let result = f(self.value.as_mut().expect("missing affine input"), last);
        if last {
            self.value = None;
        }
        result
    }
}

fn count_reads(c: &BuiltComponent) -> Vec<Operand> {
    // Walk backwards from the images. Count individual runs since a single
    // helper may read one argument many times or ignore it in an output lane.
    let mut memo: Vec<_> = c.ir.exprs.iter().map(|_| Operand::default()).collect();
    for t in c.targets() {
        memo[t.expression.id].reads += 1;
    }
    for (i, expr) in c.ir.exprs.iter().enumerate().rev() {
        if memo[i].reads == 0 {
            continue;
        }
        for t in &expr.as_ref().unwrap().terms {
            if let Source::Application(id, lane) = t.source {
                let app = &c.applications()[id];
                let mut count = |j: usize| memo[app.arguments[j].id].reads += 1;
                match c.definitions()[app.definition].as_ref() {
                    AffineDefinition::FieldScale(_) => count(0),
                    AffineDefinition::Binary(b) => {
                        for run in &b.outputs()[lane].terms {
                            count(run.source);
                        }
                    }
                }
            }
        }
    }
    memo
}

fn apply(c: &BuiltComponent, id: usize, lane: usize, memo: &mut [Operand]) -> (usize, Transform) {
    let app = &c.applications()[id];
    match c.definitions()[app.definition].as_ref() {
        AffineDefinition::FieldScale(k) => {
            let y = memo[app.arguments[0].id].consume(|x, _| Transform::scale(x, *k));
            (128, y)
        }
        AffineDefinition::Binary(b) => {
            let f = &b.outputs()[lane];
            let mut y = Transform::zero(f.bits);
            y.constant.copy_from_slice(&f.constant);
            for run in &f.terms {
                let arg = app.arguments[run.source];
                memo[arg.id].consume(|x, last| {
                    // Whole-width XOR is commutative. Reuse the larger block map
                    // on its last read, leaving the two constants in place.
                    if last
                        && run.length == arg.bits()
                        && run.length == f.bits
                        && x.blocks.len() > y.blocks.len()
                    {
                        std::mem::swap(&mut x.blocks, &mut y.blocks);
                    }
                    y.add(x, run.src_offset, run.dst_offset, run.length);
                });
            }
            (f.bits, y)
        }
    }
}

fn transforms(c: &BuiltComponent) -> Vec<Operand> {
    let mut memo = count_reads(c);
    for (i, expr) in c.ir.exprs.iter().enumerate() {
        if memo[i].reads == 0 {
            continue;
        }
        let expr = expr.as_ref().unwrap();
        let mut out = Transform::zero(expr.bits);
        out.constant[..expr.constant.len()].copy_from_slice(&expr.constant);
        for t in &expr.terms {
            match t.source {
                Source::Witness(w) => {
                    let parts = c.witness.parts(w.location);
                    for p in layout::slice(parts, t.src_offset, t.length) {
                        out.witness(p.offset, t.dst_offset + p.logical, p.bits);
                    }
                }
                Source::Application(id, lane) => {
                    let (width, applied) = apply(c, id, lane, &mut memo);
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
        memo[i].value = Some(out);
    }
    memo
}

/// Compose the affine DAG once and consume one finalized image at a time.
pub(in crate::dsl::build) fn map_images<T>(
    c: &BuiltComponent,
    mut finish: impl FnMut(Image, Transform) -> T,
) -> [T; 8] {
    let mut memo = transforms(c);
    let maps = IMAGES.map(|image| {
        let layout = c.image_layout(image);
        let mut out = Transform::zero(layout.bits);
        for t in c.targets().filter(|t| t.location.image == image) {
            memo[t.expression.id].consume(|x, _| {
                for p in layout.parts(t.location) {
                    out.add(x, p.logical, p.offset, p.bits);
                }
            });
        }
        finish(image, out)
    });
    debug_assert!(memo.iter().all(|x| x.reads == 0 && x.value.is_none()));
    maps
}

pub(super) fn component(
    c: &BuiltComponent,
    dict: &mut Dictionary,
    mode: &mut super::Mode,
) -> ComponentMatrices {
    let source = (!matches!(mode, super::Mode::Flat) && !c.scopes().is_empty())
        .then(|| hierarchy::Axis::new(&c.witness));
    let maps = map_images(c, |image, out| {
        let layout = c.image_layout(image);
        if let Some(x) = &source {
            hierarchy::finish(out, x, &hierarchy::Axis::new(layout), dict, mode)
        } else {
            out.finish(layout.bits, c.witness.bits, dict, mode)
        }
    });
    ComponentMatrices::new(c.custom, c.witness.bits, maps)
}

#[test]
fn xor_fold_releases_prefixes_and_preserves_shared_targets() {
    use crate::dsl::build::{Builder, primitives::xor};

    const N: usize = 1024;
    let mut b = Builder::new(&(), &[64; N]);
    let first = b.to_wtns(b.unconstr_input(0));
    let mut sum = first;
    for i in 1..N {
        let x = b.to_wtns(b.unconstr_input(i));
        sum = b.apply(xor, if i % 2 == 0 { (sum, x) } else { (x, sum) });
    }
    let tail = b.apply(xor, (sum, first));
    b.left(&[sum, tail]);
    b.right(&[sum]);
    let c = b.finish();
    let AffineDefinition::Binary(xor_def) = c.definitions()[0].as_ref() else {
        unreachable!()
    };
    xor_def.extract(|v| vec![vec![v[0][0] ^ v[1][0]]]).unwrap();

    let memo = transforms(&c);
    assert_eq!(memo.iter().filter(|x| x.value.is_some()).count(), 2);
    assert_eq!(memo[sum.id].reads, 2);
    assert_eq!(memo[sum.id].value.as_ref().unwrap().blocks.len(), N);
    assert_eq!(memo[tail.id].value.as_ref().unwrap().blocks.len(), N - 1);
}
