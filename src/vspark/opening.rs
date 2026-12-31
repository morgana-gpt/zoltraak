//! Multilinear evaluation of a dictionary DAG. A placement fixes the high
//! coordinates of each axis. Evaluate a child on its varying low coordinates
//! once, and multiply by the fixed equality factors at each incoming edge.
//! No division by an equality weight, including at Boolean challenges.
use super::{Dictionary, Matrix, MatrixId, Term};
use crate::{E, Error, Result, transcript::eq_kernel};
use std::{collections::HashMap, ops::Range};

pub(crate) type Wire = usize;
const ZERO: Wire = 0;
const ONE: Wire = 1;

#[cfg_attr(
    feature = "generated-vspark",
    derive(serde::Serialize, serde::Deserialize)
)]
enum Step {
    Table(Range<usize>),
    Constant(#[cfg_attr(feature = "generated-vspark", serde(with = "EncodedE"))] E),
    Input(usize),
    Product(Wire, Wire),
    Sum(Range<usize>),
}

#[cfg(feature = "generated-vspark")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "E")]
struct EncodedE {
    c0: u64,
    c1: u64,
}

/// Logical cost of one evaluation, excluding program preparation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct OpeningStats {
    /// Space for tables, constants and intermediate results in field elements.
    pub arena_elements: usize,
    /// Products in equality tables (2^k - 1 per table of k coordinates).
    pub table_products: usize,
    /// Remaining products in the shared expression.
    pub products: usize,
    /// Total operands of all sums in the shared expression.
    pub sum_terms: usize,
}

/// A reusable straight-line evaluation of a fixed matrix. All challenge
/// dependent data, including the equality tables, is built on each call.
#[cfg_attr(
    feature = "generated-vspark",
    derive(serde::Serialize, serde::Deserialize)
)]
pub struct MatrixOpening {
    dimensions: usize,
    steps: Vec<Step>,
    terms: Vec<Wire>,
    slots: usize,
    result: Wire,
}

impl MatrixOpening {
    /// Coordinates are the row point followed by the column point, each
    /// least significant bit first. Rectangles are zero-padded on both axes.
    pub fn evaluate(&self, point: &[E]) -> Result<E> {
        if point.len() != self.dimensions {
            return Err(Error::Statement("V-SPARK opening point length"));
        }
        let mut values = Vec::with_capacity(self.slots);
        values.extend([E::ZERO, E::ONE]);
        for step in &self.steps {
            let v = match step {
                Step::Table(r) => {
                    values.extend(eq_kernel(&point[r.clone()]));
                    continue;
                }
                Step::Constant(c) => *c,
                Step::Input(i) => point[*i],
                Step::Product(a, b) => values[*a] * values[*b],
                Step::Sum(r) => self.terms[r.clone()]
                    .iter()
                    .fold(E::ZERO, |v, &i| v + values[i]),
            };
            values.push(v);
        }
        Ok(values[self.result])
    }

    pub fn stats(&self) -> OpeningStats {
        let mut stats = OpeningStats {
            arena_elements: self.slots,
            sum_terms: self.terms.len(),
            ..Default::default()
        };
        for step in &self.steps {
            match step {
                Step::Table(r) => stats.table_products += (1 << r.len()) - 1,
                Step::Product(..) => stats.products += 1,
                _ => {}
            }
        }
        stats
    }
}

// A clipped row interval of a placement. Source always spans the full width.
// Clipping is needed when one bit-packed output straddles two verifier slots.
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub(crate) struct Block {
    pub matrix: MatrixId,
    pub source: usize,
    pub target: usize,
    pub skip: usize,
    pub rows: usize,
    pub basis: usize,
}

impl Block {
    pub(crate) fn new(matrix: MatrixId, window: Range<usize>, target: usize, basis: usize) -> Self {
        Self {
            matrix,
            source: 0,
            target,
            skip: window.start,
            rows: window.len(),
            basis,
        }
    }

    /// Clip a placement to the physical output window before translating
    /// it into logical row coordinates.
    pub(crate) fn child(self, d: &Dictionary, t: &Term) -> Option<Self> {
        let h = d.get(t.matrix).dimensions().0;
        let first = self.skip.max(t.target);
        let last = (self.skip + self.rows).min(t.target + h);
        (first < last).then(|| Self {
            matrix: t.matrix,
            source: self.source + t.source,
            target: self.target + (first - self.skip),
            skip: first - t.target,
            rows: last - first,
            basis: self.basis,
        })
    }
}

/// A contiguous interval may cross a carry boundary. Only the bits above
/// the highest difference between its endpoints are fixed.
pub(crate) fn varying(start: usize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    (usize::BITS - (start ^ (start + (len - 1))).leading_zeros()) as usize
}

pub(crate) fn mask(bits: usize) -> usize {
    if bits == usize::BITS as usize {
        usize::MAX
    } else {
        (1 << bits) - 1
    }
}

impl Dictionary {
    /// Prepare M(row, column). The chunk size limits each equality table to
    /// 2^chunk_bits field elements, with 1..=16 bits allowed. Reuse depends
    /// on the placement residues. Many distinct unaligned offsets can require
    /// preparing several expressions for a single definition.
    pub fn opening(&self, id: MatrixId, chunk_bits: usize) -> Result<MatrixOpening> {
        let (rows, cols) = self.get(id).dimensions();
        let (a, x) = (varying(0, rows), varying(0, cols));
        let mut b = Builder::new(self, 0..a, a..a + x, chunk_bits)?;
        let result = b.matrix(id, 0..rows, 0, 0);
        Ok(b.finish(a + x, result))
    }
}

// A fresh opening has separate row points for the three output types.
// Tuple word coefficients are independent challenge inputs, not an eq table.
#[derive(Clone, Copy)]
pub(crate) struct RowInputs {
    pub boolean: usize,
    pub tuple: usize,
    pub word_bits: usize,
    pub gamma: usize,
}

pub(crate) struct Builder<'a> {
    pub(crate) fresh: Option<RowInputs>,
    inputs: HashMap<usize, Wire>,
    dict: &'a Dictionary,
    rows: Range<usize>,
    cols: Range<usize>,
    chunk: usize,
    plan: MatrixOpening,
    tables: HashMap<(usize, usize), Wire>,
    products: HashMap<(Wire, Wire), Wire>,
    blocks: HashMap<Block, Wire>,
    basis: [Option<Wire>; 128],
}

impl<'a> Builder<'a> {
    pub(crate) fn new(
        dict: &'a Dictionary,
        rows: Range<usize>,
        cols: Range<usize>,
        chunk: usize,
    ) -> Result<Self> {
        if !(1..=16).contains(&chunk) {
            return Err(Error::Statement("V-SPARK equality chunk must be in 1..=16"));
        }
        Ok(Self {
            fresh: None,
            inputs: HashMap::new(),
            dict,
            rows,
            cols,
            chunk,
            plan: MatrixOpening {
                dimensions: 0,
                steps: vec![],
                terms: vec![],
                slots: 2,
                result: ZERO,
            },
            tables: HashMap::new(),
            products: HashMap::new(),
            blocks: HashMap::new(),
            basis: [None; 128],
        })
    }
    pub(crate) fn finish(mut self, dimensions: usize, result: Wire) -> MatrixOpening {
        self.plan.dimensions = dimensions;
        self.plan.result = result;
        self.plan
    }
    fn push(&mut self, step: Step) -> Wire {
        let id = self.plan.slots;
        self.plan.slots += 1;
        self.plan.steps.push(step);
        id
    }
    pub(crate) fn input(&mut self, index: usize) -> Wire {
        if let Some(&v) = self.inputs.get(&index) {
            return v;
        }
        let v = self.push(Step::Input(index));
        self.inputs.insert(index, v);
        v
    }
    fn constant(&mut self, x: E) -> Wire {
        if x == E::ZERO {
            ZERO
        } else if x == E::ONE {
            ONE
        } else {
            self.push(Step::Constant(x))
        }
    }
    pub(crate) fn mul(&mut self, a: Wire, b: Wire) -> Wire {
        let key = (a.min(b), a.max(b));
        match key {
            (ZERO, _) => ZERO,
            (ONE, b) => b,
            _ => {
                if let Some(&v) = self.products.get(&key) {
                    return v;
                }
                let v = self.push(Step::Product(a, b));
                self.products.insert(key, v);
                v
            }
        }
    }
    pub(crate) fn sum(&mut self, mut terms: Vec<Wire>) -> Wire {
        terms.retain(|&v| v != ZERO);
        match terms.as_slice() {
            [] => ZERO,
            [v] => *v,
            _ => {
                let start = self.plan.terms.len();
                self.plan.terms.extend(terms);
                self.push(Step::Sum(start..self.plan.terms.len()))
            }
        }
    }
    pub(crate) fn eq(&mut self, range: Range<usize>, index: usize) -> Wire {
        self.eq_slice(range.start, 0..range.len(), index)
    }

    // Align each chunk to its axis, so edges starting at different bits
    // can reuse the same interior tables. At the ends only use fixed bits.
    fn eq_slice(&mut self, axis: usize, range: Range<usize>, mut index: usize) -> Wire {
        let mut value = ONE;
        let mut pos = range.start;
        while pos < range.end {
            let start = axis + pos;
            let width = (range.end - pos).min(self.chunk - pos % self.chunk);
            let first = *self.tables.entry((start, width)).or_insert_with(|| {
                let first = self.plan.slots;
                self.plan.steps.push(Step::Table(start..start + width));
                self.plan.slots += 1 << width;
                first
            });
            value = self.mul(value, first + (index & mask(width)));
            index >>= width;
            pos += width;
        }
        debug_assert_eq!(index, 0);
        value
    }
    // A field or port image packs 128 or 64 output bits into one coefficient.
    // Its low output coordinates select a polynomial basis element instead
    // of a row equality factor. A Boolean image uses basis = 0.
    fn row(&mut self, basis: usize, lo: usize, hi: usize, index: usize) -> Wire {
        if lo == hi {
            return ONE;
        }
        let low = index & mask(basis.min(hi)) & !mask(lo);
        let mut scalar = if let Some(v) = self.basis[low] {
            v
        } else {
            let v = self.constant(if low < 64 {
                E::new(1 << low, 0)
            } else {
                E::new(0, 1 << (low - 64))
            });
            self.basis[low] = Some(v);
            v
        };
        let mut start = lo.max(basis);
        let mut axis = self.rows.start;
        if let Some(f) = self.fresh {
            if basis == 0 {
                axis = f.boolean;
            } else if basis == 6 {
                axis = f.tuple;
                if lo == 0 {
                    let word = (index >> basis) & mask(f.word_bits);
                    let gamma = self.input(f.gamma + word);
                    scalar = self.mul(scalar, gamma);
                    start += f.word_bits;
                }
            }
        }
        if start >= hi {
            return scalar;
        }
        let v = self.eq_slice(axis, start - basis..hi - basis, index >> start);
        self.mul(scalar, v)
    }

    pub(crate) fn matrix(
        &mut self,
        id: MatrixId,
        window: Range<usize>,
        target: usize,
        basis: usize,
    ) -> Wire {
        let block = Block::new(id, window, target, basis);
        self.place(block, self.rows.len() + basis, self.cols.len())
    }
    pub(crate) fn bias(&mut self, basis: usize, row: usize) -> Wire {
        self.row(basis, 0, self.rows.len() + basis, row)
    }

    // Postorder traversal. Keep the stack explicit, since a dictionary may
    // contain an arbitrarily deep chain of placements.
    fn place(&mut self, root: Block, rows: usize, cols: usize) -> Wire {
        enum Work {
            Visit(Block, usize, usize),
            Finish {
                block: Block,
                start: usize,
                scale: Wire,
            },
        }
        let mut stack = vec![Work::Visit(root, rows, cols)];
        let mut values = Vec::new();
        while let Some(work) = stack.pop() {
            let (mut b, parent_y, parent_x) = match work {
                Work::Visit(b, y, x) => (b, y, x),
                Work::Finish {
                    block,
                    start,
                    scale,
                } => {
                    let inner = self.sum(values.split_off(start));
                    self.blocks.insert(block, inner);
                    values.push(self.mul(scale, inner));
                    continue;
                }
            };
            let m = self.dict.get(b.matrix);
            let width = m.dimensions().1;
            if b.rows == 0 || width == 0 {
                values.push(ZERO);
                continue;
            }

            let x = varying(b.source, width);
            let mut y = varying(b.target, b.rows);
            if let Some(f) = self.fresh
                && b.basis == 6
            {
                // An arbitrary gamma cannot be factored across two edges.
                // Keep the whole word index until reaching a leaf.
                y = y.max(6 + f.word_bits);
            }
            let row = self.row(b.basis, y, parent_y, b.target);
            let col = if x == parent_x {
                ONE
            } else {
                self.eq_slice(self.cols.start, x..parent_x, b.source >> x)
            };
            let scale = self.mul(row, col);
            // Equal low residues imply equal internal carries. Only the
            // fixed prefix and hence the scale can differ between uses.
            b.source &= mask(x);
            b.target &= mask(y);
            if let Some(&v) = self.blocks.get(&b) {
                values.push(self.mul(scale, v));
            } else if let Matrix::Sum { terms, .. } = m {
                stack.push(Work::Finish {
                    block: b,
                    start: values.len(),
                    scale,
                });
                for t in terms.iter().rev() {
                    if let Some(child) = b.child(self.dict, t) {
                        stack.push(Work::Visit(child, y, x));
                    }
                }
            } else {
                let inner = self.leaf(m, b, y, x);
                self.blocks.insert(b, inner);
                values.push(self.mul(scale, inner));
            }
        }
        debug_assert_eq!(values.len(), 1);
        values[0]
    }

    fn leaf(&mut self, m: &Matrix, b: Block, y: usize, x: usize) -> Wire {
        let mut terms = Vec::new();
        let end = b.skip + b.rows;
        // Combine the selected output bits of a column before the
        // multiplication by its input equality coefficient.
        let mut column = |j: usize, mut rows: u64| {
            let mut weights = Vec::new();
            while rows != 0 {
                let bit = rows.trailing_zeros() as usize;
                rows &= rows - 1;
                if (b.skip..end).contains(&bit) {
                    weights.push(self.row(b.basis, 0, y, b.target + (bit - b.skip)));
                }
            }
            if !weights.is_empty() {
                let out = self.sum(weights);
                let input = self.eq(self.cols.start..self.cols.start + x, b.source + j);
                terms.push(self.mul(out, input));
            }
        };
        m.with_columns(|cols| {
            for (j, &bits) in cols.iter().enumerate() {
                if bits != 0 {
                    column(j, bits);
                }
            }
        });
        self.sum(terms)
    }
}
