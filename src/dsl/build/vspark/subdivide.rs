//! Build a dictionary bottom-up from the occupied placements of one region.
//! Explicit child groups have already been interned and must stay intact.
use super::lower::sum;
use crate::vspark::{Dictionary, Matrix, MatrixId, Term};
use std::collections::{HashMap, HashSet};

impl super::Mode {
    /// Share partial sums of basis powers across different field constants.
    /// A six-bit window has only 63 nonzero patterns at a given offset.
    /// Single-use partial sums are inlined with the other generated nodes.
    pub(super) fn multiplier(&mut self, dict: &mut Dictionary, mut mask: u64) -> MatrixId {
        if mask.is_power_of_two() {
            return dict.intern(Matrix::MulPower(mask.trailing_zeros()));
        }
        let width = if matches!(self, Self::Recursive(_)) {
            6
        } else {
            64
        };
        let place = |matrix| Term {
            source: 0,
            target: 0,
            matrix,
        };
        let mut parts = Vec::new();
        while mask != 0 {
            let end = (mask.trailing_zeros() / width + 1) * width;
            let mut powers = Vec::new();
            while mask != 0 && mask.trailing_zeros() < end {
                powers.push(place(dict.intern(Matrix::MulPower(mask.trailing_zeros()))));
                mask &= mask - 1;
            }
            parts.push(place(sum(dict, 64, 64, powers)));
        }
        let id = sum(dict, 64, 64, parts);
        if let Self::Recursive(keep) = self {
            keep.insert(id);
        }
        id
    }

    pub(super) fn intern(
        &mut self,
        dict: &mut Dictionary,
        rows: usize,
        cols: usize,
        terms: Vec<Term>,
    ) -> MatrixId {
        let Self::Recursive(boundaries) = self else {
            return sum(dict, rows, cols, terms);
        };
        let id = if terms.len() < 2 {
            sum(dict, rows, cols, terms)
        } else {
            // The root retains its declared dimensions even with empty margins.
            let root = group(dict, rows, cols, terms);
            sum(dict, rows, cols, vec![root])
        };
        boundaries.insert(id);
        id
    }
}

/// Return one placement relative to this region. Empty halves disappear and
/// a lone child carries its offset upward without an intermediate matrix.
fn group(dict: &mut Dictionary, rows: usize, cols: usize, mut terms: Vec<Term>) -> Term {
    if terms.len() == 1 {
        return terms[0];
    }
    for horizontal in [cols >= rows, cols < rows] {
        let span = if horizontal { cols } else { rows };
        if span <= 64 {
            continue;
        }
        // For a power of two halve it. Otherwise peel off its largest
        // aligned power-of-two prefix, leaving the exact tail dimensions.
        let cut = 1usize << (span - 1).ilog2();
        let position = |t: &Term| if horizontal { t.source } else { t.target };
        if terms.iter().any(|t| {
            let (h, w) = dict.get(t.matrix).dimensions();
            let start = position(t);
            start < cut && start + (if horizontal { w } else { h }) > cut
        }) {
            continue;
        }
        let (low, mut high): (Vec<_>, Vec<_>) = terms.into_iter().partition(|t| position(t) < cut);
        let dims = |n| if horizontal { (rows, n) } else { (n, cols) };
        let (h, w) = dims(cut);
        if high.is_empty() {
            return group(dict, h, w, low);
        }
        let shift = |t: &mut Term| {
            if horizontal {
                t.source -= cut;
            } else {
                t.target -= cut;
            }
        };
        high.iter_mut().for_each(shift);
        let (hh, ww) = dims(span - cut);
        let mut right = group(dict, hh, ww, high);
        if horizontal {
            right.source += cut;
        } else {
            right.target += cut;
        }
        if low.is_empty() {
            return right;
        }
        let left = group(dict, h, w, low);
        terms = vec![left, right];
        break;
    }
    // Structural equality is independent of traversal and absolute offsets.
    terms.sort_unstable_by_key(|t| (t.source, t.target));
    Term {
        source: 0,
        target: 0,
        matrix: sum(dict, rows, cols, terms),
    }
}

impl super::ProgramMatrices {
    /// Interning has already discovered all repetitions. A generated sum
    /// referenced by just one parent costs an extra descriptor and placement.
    /// Keep explicit group boundaries, image roots and field multipliers.
    pub(super) fn inline_single_use(mut self, mut keep: HashSet<MatrixId>) -> Self {
        let mut seen = HashSet::new();
        for (_, matrix) in self.dictionary.entries() {
            if let Matrix::Sum { terms, .. } = matrix {
                for term in terms {
                    if !seen.insert(term.matrix) {
                        keep.insert(term.matrix);
                    }
                }
            }
        }
        let mut dict = Dictionary::default();
        let mut ids = HashMap::new();
        for (id, matrix) in self.dictionary.entries() {
            let def = match matrix {
                Matrix::Sum { rows, cols, terms } => {
                    if !keep.contains(&id) {
                        continue;
                    }
                    let mut pending: Vec<_> = terms.iter().rev().copied().collect();
                    let mut placed = Vec::new();
                    while let Some(t) = pending.pop() {
                        if let Some(&matrix) = ids.get(&t.matrix) {
                            placed.push(Term { matrix, ..t });
                        } else {
                            let Matrix::Sum { terms, .. } = self.dictionary.get(t.matrix) else {
                                unreachable!()
                            };
                            pending.extend(terms.iter().rev().map(|child| Term {
                                source: t.source + child.source,
                                target: t.target + child.target,
                                matrix: child.matrix,
                            }));
                        }
                    }
                    placed.sort_by_key(|t| (t.source, t.target));
                    Matrix::Sum {
                        rows: *rows,
                        cols: *cols,
                        terms: placed,
                    }
                }
                leaf => leaf.clone(),
            };
            ids.insert(id, dict.intern(def));
        }
        for c in &mut self.components {
            for map in c
                .boolean
                .iter_mut()
                .chain(&mut c.field)
                .chain([&mut c.left, &mut c.right])
            {
                *map = dict.affine(ids[&map.matrix()], map.constant().to_vec());
            }
        }
        self.dictionary = dict;
        self
    }
}
