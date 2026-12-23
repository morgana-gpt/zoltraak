//! Partition occupied blocks at allocation-group boundaries, including those
//! inside a word. Intern submatrices using only relative placements.
use super::lower::{Transform, leaf};
use crate::dsl::build::{Bag, Layout};
use crate::vspark::{AffineMap, Dictionary, MatrixId, Term};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Region {
    start: usize,
    bits: usize,
}

struct Slice {
    parents: Vec<Region>,
    part: Region,
}

/// A word may contain several groups. Adjacent leaves with the same parents
/// share one slice, so ordinary subword allocations stay packed together.
pub(super) struct Axis {
    bits: usize,
    words: Vec<Vec<Slice>>,
}

impl Axis {
    pub(super) fn new<K>(layout: &Layout<K>) -> Self {
        let mut axis = Self {
            bits: layout.bits,
            words: (0..layout.stride_words).map(|_| Vec::new()).collect(),
        };
        axis.walk(layout.bags(), 0, &mut Vec::new());
        axis
    }

    fn walk(&mut self, bags: &[Bag], mut start: usize, parents: &mut Vec<Region>) {
        for bag in bags {
            let end = start + bag.bits();
            match bag {
                Bag::Group { id, bits, children } => {
                    let region = Region { start, bits: *bits };
                    let push = *id != 0 && parents.last() != Some(&region);
                    if push {
                        parents.push(region);
                    }
                    self.walk(children, start, parents);
                    if push {
                        parents.pop();
                    }
                }
                Bag::Leaf { .. } => {
                    while start < end {
                        let bits = (end - start).min(64 - start % 64);
                        let word = &mut self.words[start / 64];
                        if let Some(last) = word.last_mut()
                            && last.parents == *parents
                        {
                            last.part.bits += bits;
                        } else {
                            word.push(Slice {
                                parents: parents.clone(),
                                part: Region { start, bits },
                            });
                        }
                        start += bits;
                    }
                }
            }
            start = end;
        }
    }
}

/// Each node represents a pair of regions, one on each axis. If one side
/// reaches its final slice first, keep it fixed while descending the other.
#[derive(Default)]
struct Node {
    children: BTreeMap<(Region, Region), Node>,
    leaves: Vec<Term>,
}

impl Node {
    fn insert(&mut self, x: &Slice, y: &Slice, matrix: MatrixId) {
        let mut node = self;
        let (mut col, mut row) = (0, 0);
        for i in 0..x.parents.len().max(y.parents.len()) {
            let source = x.parents.get(i).copied().unwrap_or(x.part);
            let target = y.parents.get(i).copied().unwrap_or(y.part);
            node = node.children.entry((source, target)).or_default();
            (col, row) = (source.start, target.start);
        }
        node.leaves.push(Term {
            source: x.part.start - col,
            target: y.part.start - row,
            matrix,
        });
    }

    fn intern(
        self,
        x: Region,
        y: Region,
        dict: &mut Dictionary,
        mode: &mut super::Mode,
    ) -> MatrixId {
        let mut terms = self.leaves;
        for ((source, target), node) in self.children {
            terms.push(Term {
                source: source.start - x.start,
                target: target.start - y.start,
                matrix: node.intern(source, target, dict, mode),
            });
        }
        mode.intern(dict, y.bits, x.bits, terms)
    }
}

pub(super) fn finish(
    transform: Transform,
    source: &Axis,
    target: &Axis,
    dict: &mut Dictionary,
    mode: &mut super::Mode,
) -> AffineMap {
    let mut root = Node::default();
    for ((r, c), block) in transform.blocks {
        for x in &source.words[c] {
            let from = x.part.start % 64;
            let columns = &block[from..from + x.part.bits];
            for y in &target.words[r] {
                let mut data = [0u64; 64];
                let mask = u64::MAX >> (64 - y.part.bits);
                for (v, col) in data.iter_mut().zip(columns) {
                    *v = (col >> (y.part.start % 64)) & mask;
                }
                let data = &data[..columns.len()];
                if data.iter().any(|&v| v != 0) {
                    root.insert(x, y, leaf(dict, mode, y.part.bits, data));
                }
            }
        }
    }
    let matrix = root.intern(
        Region {
            start: 0,
            bits: source.bits,
        },
        Region {
            start: 0,
            bits: target.bits,
        },
        dict,
        mode,
    );
    dict.affine(matrix, transform.constant)
}
