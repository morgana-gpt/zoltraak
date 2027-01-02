//! Compile equality-weighted images at key construction. An aligned copy
//! of a child changes only a high equality factor and an output offset.
//! A misaligned copy reuses the image with the same low address residue.
use super::{BLOCK, Block, Dictionary, F128, Program, Window};
use crate::vspark::opening::{Block as View, mask, varying};
use std::collections::HashMap;

mod prefix;
use prefix::{Plan, Prefix};

/// Add `scale[factor]` times a contiguous child image to a parent or
/// output block. All indices are resolved before any challenge is known.
#[derive(Clone, Copy)]
#[cfg_attr(
    feature = "generated-vspark",
    derive(serde::Serialize, serde::Deserialize)
)]
struct Run {
    dst: usize,
    src: usize,
    len: usize,
    factor: usize,
}

impl Run {
    fn add(self, input: &[F128], output: &mut [F128], scale: &[F128]) {
        let c = scale[self.factor];
        let src = &input[self.src..self.src + self.len];
        let dst = &mut output[self.dst..self.dst + self.len];
        for (y, &x) in dst.iter_mut().zip(src) {
            *y += c * x;
        }
    }
}

#[cfg_attr(
    feature = "generated-vspark",
    derive(serde::Serialize, serde::Deserialize)
)]
pub(super) struct Images {
    point_bits: usize,
    axis: usize,
    transpose: bool,
    plan: Plan,
    #[cfg_attr(feature = "generated-vspark", serde(with = "super::prepared::arena"))]
    arena: Vec<F128>,
    steps: Vec<Run>,
    blocks: Vec<Vec<Run>>,
    len: usize,
}

impl Images {
    pub(super) fn build(
        p: &Program,
        d: &Dictionary,
        windows: &[Window<'_>],
        output: &[u128],
        transpose: bool,
    ) -> Self {
        let x = p.input_bits as usize;
        let a = p.output_bits as usize;
        // Put the channel / affine selector above the variable coordinates.
        let point_bits = if transpose { a + 3 } else { x + 1 + p.z() };
        let mut compiler = Compiler::new(d, transpose);
        let mut blocks = vec![vec![]; output.len().div_ceil(BLOCK)];
        let mut terms = Vec::new();
        for w in windows {
            let component = (w.component as u128) << (x + 1);
            let tag = if transpose {
                (w.channel as u128) << a
            } else {
                component
            };
            let view = View::new(w.map.matrix(), w.range.clone(), w.target, w.basis);
            compiler.place(view, tag, point_bits, &mut terms);
            let row = |r: usize| ((r as u128) << 3) | w.channel as u128;
            for term in terms.drain(..) {
                let first = if transpose {
                    component | ((term.dst as u128) << 1)
                } else {
                    row(term.dst)
                };
                let stride = if transpose { 2 } else { 8 };
                scatter(&mut blocks, output, term, first, stride);
            }
            // The affine column is selector one at source zero.
            let mut bits = w
                .constant_bits()
                .map(|bit| w.target + (bit - w.range.start))
                .peekable();
            while let Some(pos) = bits.next() {
                let r = pos >> w.basis;
                let mut weight = 1u128 << (pos - (r << w.basis));
                while let Some(bit) = bits.next_if(|bit| *bit >> w.basis == r) {
                    weight |= 1u128 << (bit - (r << w.basis));
                }
                let (idx, dst) = if transpose {
                    (tag | r as u128, component | 1)
                } else {
                    (tag | (1 << x), row(r))
                };
                let src = compiler.constant(weight);
                let factor = compiler.prefix(0, point_bits, idx);
                scatter(
                    &mut blocks,
                    output,
                    Run {
                        src,
                        dst: 0,
                        len: 1,
                        factor,
                    },
                    dst,
                    1,
                );
            }
        }
        let (plan, slots) = Plan::best(&compiler.prefixes);
        for term in compiler.steps.iter_mut().chain(blocks.iter_mut().flatten()) {
            term.factor = slots[term.factor] as usize;
        }
        Self {
            point_bits,
            axis: if transpose { a + 3 } else { x + 1 },
            transpose,
            plan,
            arena: compiler.arena,
            steps: compiler.steps,
            blocks,
            len: output.len(),
        }
    }

    pub(super) fn chunk_bits(&self) -> usize {
        self.plan.width
    }

    pub(super) fn eval(&self, point: &[F128], suffix: &[F128]) -> Vec<F128> {
        assert_eq!(point.len(), self.point_bits);
        assert!(suffix.len() <= point.len() - self.axis);
        // Move the group selector above the low varying coordinates,
        // leaving the component suffix in place.
        let mut point = point.to_vec();
        point[..self.axis].rotate_left(if self.transpose { 3 } else { 1 });
        let scale = self.plan.evaluate(&point, suffix);
        let mut arena = self.arena.clone();
        for &step in &self.steps {
            // Postorder guarantees that every source lies before the
            // first slot of its parent. Only the parent can be modified.
            let (input, out) = arena.split_at_mut(step.dst);
            Run { dst: 0, ..step }.add(input, out, &scale);
        }
        let write = |i: usize, out: &mut [F128]| {
            for &step in &self.blocks[i] {
                step.add(&arena, out, &scale);
            }
        };
        // Forward jobs already run in parallel across claims. There is
        // only one transpose at the common row point.
        if self.transpose {
            let mut output = parallel::map_collect(self.len, |_| F128::ZERO);
            parallel::chunks_mut(&mut output, BLOCK, write);
            output
        } else {
            let mut output = vec![F128::ZERO; self.len];
            for (i, chunk) in output.chunks_mut(BLOCK).enumerate() {
                write(i, chunk);
            }
            output
        }
    }
}

// Translate a physical range once to the compact support, splitting at
// holes, at the affine column and at parallel output ownership boundaries.
fn scatter(blocks: &mut [Vec<Run>], output: &[u128], term: Run, first: u128, stride: u128) {
    let mut pos = output.binary_search(&first).unwrap();
    let mut j = 0;
    while j < term.len {
        let index = first + j as u128 * stride;
        if output[pos] != index {
            pos = output.binary_search(&index).unwrap();
        }
        let dst = pos % BLOCK;
        let mut len = (term.len - j).min(BLOCK - dst);
        if output.get(pos + len - 1) != Some(&(index + stride * (len - 1) as u128)) {
            len = 1;
            while len < term.len - j
                && len < BLOCK - dst
                && output.get(pos + len) == Some(&(index + stride * len as u128))
            {
                len += 1;
            }
        }
        blocks[pos / BLOCK].push(Run {
            src: term.src + j,
            dst,
            len,
            factor: term.factor,
        });
        j += len;
        pos += len;
    }
}

#[derive(Clone, Copy)]
struct Segment {
    start: usize,
    slot: usize,
    len: usize,
}

#[derive(Default, Clone, Copy)]
struct Reuse {
    references: usize,
    overlap: bool,
}

struct Compiler<'a> {
    d: &'a Dictionary,
    transpose: bool,
    reuse: Vec<Reuse>,
    nodes: HashMap<View, Vec<Segment>>,
    prefix_ids: HashMap<Prefix, usize>,
    prefixes: Vec<Prefix>,
    constants: HashMap<u128, usize>,
    arena: Vec<F128>,
    steps: Vec<Run>,
}

impl<'a> Compiler<'a> {
    fn new(d: &'a Dictionary, transpose: bool) -> Self {
        let mut reuse = vec![Reuse::default(); d.entries().len()];
        for (id, m) in d.entries() {
            if let Block::Sum { terms, cols, .. } = m {
                let mut reads = 0;
                for t in terms {
                    reuse[d.index(t.matrix)].references += 1;
                    reads += d.get(t.matrix).dimensions().1;
                }
                // For two uses, materialization saves scaled writes when
                // reading all children twice costs more than reading them
                // once and copying the parent twice. Column spans estimate
                // this overlap for the transpose before clipping.
                reuse[d.index(id)].overlap = reads > 2 * cols;
            }
        }
        Self {
            d,
            transpose,
            reuse,
            nodes: HashMap::new(),
            prefix_ids: HashMap::new(),
            prefixes: vec![],
            constants: HashMap::new(),
            arena: vec![],
            steps: vec![],
        }
    }

    fn constant(&mut self, value: u128) -> usize {
        *self.constants.entry(value).or_insert_with(|| {
            self.arena.push(F128::from(value));
            self.arena.len() - 1
        })
    }

    fn prefix(&mut self, start: usize, end: usize, index: u128) -> usize {
        let p = Prefix {
            start,
            end,
            index: index >> start,
        };
        debug_assert!(start <= end && (index >> end) == 0);
        *self.prefix_ids.entry(p).or_insert_with(|| {
            self.prefixes.push(p);
            self.prefixes.len() - 1
        })
    }

    // Compile in postorder on an explicit stack. The pending children
    // of a shared image occupy a suffix of out until the Finish visit.
    fn place(&mut self, root: View, tag: u128, parent: usize, out: &mut Vec<Run>) {
        enum Work {
            Visit(View, u128, usize),
            Finish {
                view: View,
                base: usize,
                low: usize,
                offset: usize,
                factor: usize,
            },
        }
        let dict = self.d;
        let children =
            |stack: &mut Vec<Work>, v: View, terms: &[crate::vspark::Term], tag, parent| {
                stack.extend(
                    terms
                        .iter()
                        .rev()
                        .filter_map(|t| v.child(dict, t))
                        .map(|child| Work::Visit(child, tag, parent)),
                );
            };
        let mut stack = vec![Work::Visit(root, tag, parent)];
        while let Some(work) = stack.pop() {
            let (mut v, tag, parent) = match work {
                Work::Visit(v, tag, parent) => (v, tag, parent),
                Work::Finish {
                    view: v,
                    base,
                    low,
                    offset,
                    factor,
                } => {
                    let image = self.materialize(low, &mut out[base..]);
                    out.truncate(base);
                    Self::emit(&image, offset, factor, out);
                    self.nodes.insert(v, image);
                    continue;
                }
            };
            let matrix = self.d.get(v.matrix);
            let cols = matrix.dimensions().1;
            if v.rows == 0 || cols == 0 {
                continue;
            }
            let row = v.target >> v.basis;
            let (start, low, offset) = if self.transpose {
                (
                    row,
                    varying(v.target, v.rows).saturating_sub(v.basis),
                    v.source,
                )
            } else {
                (v.source, varying(v.source, cols), row)
            };
            if let Block::Sum { terms, .. } = matrix {
                let reuse = self.reuse[self.d.index(v.matrix)];
                // Stream wide transpose images into parallel output blocks
                // unless the placements overlap substantially. A single
                // packed input row has a constant image at key time.
                if reuse.references <= 1 || (self.transpose && low != 0 && !reuse.overlap) {
                    children(&mut stack, v, terms, tag, parent);
                    continue;
                }
            }
            // Extract the fixed high factor. Keep precisely the source
            // residue and packing alignment that affect the local image.
            let factor = self.prefix(low, parent, tag | start as u128);
            if self.transpose {
                v.source = 0;
                v.target &= mask(low + v.basis);
            } else {
                v.source &= mask(low);
                v.target &= mask(v.basis);
            }
            if let Some(image) = self.nodes.get(&v) {
                Self::emit(image, offset, factor, out);
                continue;
            }
            stack.push(Work::Finish {
                view: v,
                base: out.len(),
                low,
                offset,
                factor,
            });
            if let Block::Sum { terms, .. } = matrix {
                children(&mut stack, v, terms, 0, low);
            } else {
                matrix.with_columns(|cols| {
                    for (j, &bits) in cols.iter().enumerate() {
                        self.column(v, low, j, bits, out);
                    }
                });
            }
        }
    }

    fn emit(image: &[Segment], offset: usize, factor: usize, out: &mut Vec<Run>) {
        for &Segment { start, slot, len } in image {
            out.push(Run {
                dst: offset + start,
                src: slot,
                len,
                factor,
            });
        }
    }

    fn column(&mut self, v: View, low: usize, j: usize, mut bits: u64, out: &mut Vec<Run>) {
        let mask = (1 << v.basis) - 1;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            if !(v.skip..v.skip + v.rows).contains(&i) {
                continue;
            }
            let r = v.target + (i - v.skip);
            let row = r >> v.basis;
            let (addr, dst) = if self.transpose {
                (row, j)
            } else {
                (v.source + j, row)
            };
            let src = self.constant(1u128 << (r & mask));
            let factor = self.prefix(0, low, addr as u128);
            out.push(Run {
                src,
                dst,
                len: 1,
                factor,
            });
        }
    }

    // Adjacent live outputs of a child form a single scaled range in
    // its parents. Empty regions never need a slot.
    fn materialize(&mut self, low: usize, terms: &mut [Run]) -> Vec<Segment> {
        terms.sort_unstable_by_key(|t| t.dst);
        let mut slots: Vec<Segment> = vec![];
        for &t in terms.iter() {
            if slots.last().is_none_or(|s| t.dst > s.start + s.len) {
                slots.push(Segment {
                    start: t.dst,
                    slot: self.arena.len(),
                    len: 0,
                });
            }
            let segment = slots.last_mut().unwrap();
            let offset = t.dst - segment.start;
            segment.len = segment.len.max(offset + t.len);
            self.arena.resize(segment.slot + segment.len, F128::ZERO);
            let dst = segment.slot + offset;
            if low == 0 {
                for j in 0..t.len {
                    let x = self.arena[t.src + j];
                    self.arena[dst + j] += x;
                }
            } else {
                self.steps.push(Run { dst, ..t });
            }
        }
        slots
    }
}
