//! Universal contraction over the affine selector and local column axis.
//! For each component the two input vectors have the form
//! [M₀, constant, M₁, 0, …] and [W₀, support, W₁, 0, …].
//! M is the transpose product, W the witness projected over instances.
//! Keep only M and W dense. The odd entries affect just the first pair
//! after any number of low coordinates have been bound.
use super::{F128, ProverState, poly};
use crate::kernels::sumcheck::{fold_adjacent, product_round};
use primitives::field::F128Unreduced;

const ZERO: F128 = F128::ZERO;
const ONE: F128 = F128::ONE;
const BLOCK: usize = 4096;

#[derive(Default)]
pub(super) struct Term {
    matrix: Vec<F128>,
    witness: Vec<F128>,
    scratch: [Vec<F128>; 2],
    // Scale the product once per block instead of every matrix entry.
    weight: F128,
    constant: F128,
    support: F128,
}

impl Term {
    pub(super) fn new(witness: Vec<F128>) -> Self {
        Self {
            witness,
            ..Self::default()
        }
    }

    pub(super) fn prepare(
        &mut self,
        entries: impl DoubleEndedIterator<Item = (usize, F128)> + Clone,
        weight: F128,
        support: F128,
    ) {
        let width = entries.clone().next_back().map_or(0, |(i, _)| i / 2 + 1);
        self.weight = weight;
        self.support = support;
        // Without instances the witness and its support both vanish. Only
        // the matrix survives to the component rounds, with no pair padding.
        if self.deferred() {
            self.matrix.resize(width.max(1), ZERO);
        } else {
            let len = width.max(self.witness.len()).max(1).next_multiple_of(2);
            self.matrix.resize(len, ZERO);
            self.witness.resize(len, ZERO);
            self.scratch = std::array::from_fn(|_| vec![ZERO; (len / 2).next_multiple_of(2)]);
        }
        for (i, value) in entries {
            if i == 1 {
                self.constant = value;
            } else {
                debug_assert_eq!(i % 2, 0);
                self.matrix[i / 2] = value;
            }
        }
    }

    fn deferred(&self) -> bool {
        self.witness.is_empty() && self.support == ZERO
    }

    pub(super) fn witness(&self) -> F128 {
        self.witness.first().copied().unwrap_or(ZERO)
    }

    // The extra product terms from (a·m + b·constant)(a·w + b·support).
    fn correction(&self, a: F128, b: F128, m: F128, w: F128) -> F128 {
        self.weight
            * b
            * (a * (m * self.support + w * self.constant) + b * self.constant * self.support)
    }
}

// The selector needs the ordinary dot. Accumulate the first column
// polynomial at the same time while both input blocks are in cache.
fn initial(terms: &[Term]) -> (F128, [F128; 3]) {
    let jobs = terms
        .iter()
        .flat_map(|t| {
            t.matrix
                .chunks(BLOCK)
                .zip(t.witness.chunks(BLOCK))
                .map(|(m, w)| (m, w, t.weight))
        })
        .collect::<Vec<_>>();
    let [dot, zero, infinity] = parallel::map_reduce(
        jobs.len(),
        || [ZERO; 3],
        |i| {
            let (m, w, weight) = jobs[i];
            let [zero, _, infinity] = product_round(m, w);
            // The constant coefficient already contains the even dot.
            let odd = m
                .as_chunks::<2>()
                .0
                .iter()
                .zip(w.as_chunks::<2>().0)
                .fold(F128Unreduced::ZERO, |sum, (a, b)| {
                    sum ^ a[1].mul_unreduced(b[1])
                })
                .reduce();
            [weight * (zero + odd), weight * zero, weight * infinity]
        },
        |a, b| std::array::from_fn(|j| a[j] + b[j]),
    );
    (dot, [zero, ZERO, infinity])
}

// Alternate the original buffer and a half-size scratch buffer. An
// odd last block needs one zero sibling for the next adjacent product.
fn blocks<'a>(
    values: &'a mut Vec<F128>,
    scratch: &'a mut Vec<F128>,
) -> impl Iterator<Item = (&'a [F128], &'a mut [F128])> {
    std::mem::swap(values, scratch);
    let n = scratch.len() / 2;
    values.truncate(n.next_multiple_of(2));
    if n % 2 != 0 {
        values[n] = ZERO;
    }
    scratch.chunks(BLOCK).zip(values.chunks_mut(BLOCK / 2))
}

// A worker folds both sides and computes the next polynomial before
// releasing its block. The last round only needs the folded scalars.
fn fold(terms: &mut [Term], r: F128) -> [F128; 3] {
    let mut jobs = Vec::new();
    for t in terms.iter_mut().filter(|t| !t.deferred()) {
        let [left, right] = &mut t.scratch;
        let weight = t.weight;
        let m = blocks(&mut t.matrix, left);
        let w = blocks(&mut t.witness, right);
        jobs.extend(m.zip(w).map(|(m, w)| (weight, m, w)));
    }
    parallel::map_reduce_chunks_mut(
        [&mut jobs],
        [1],
        || (),
        || [ZERO; 3],
        |_, acc, _, [job]| {
            let (weight, (left, m), (right, w)) = &mut job[0];
            fold_adjacent(&mut m[..left.len() / 2], left, r);
            fold_adjacent(&mut w[..right.len() / 2], right, r);
            let [zero, _, infinity] = product_round(m, w);
            acc[0] += *weight * zero;
            acc[2] += *weight * infinity;
        },
        |a, b| [a[0] + b[0], ZERO, a[2] + b[2]],
    )
}

pub(super) fn prove(
    ps: &mut ProverState,
    terms: &mut [Term],
    bits: usize,
) -> (Vec<F128>, Vec<F128>, Vec<F128>) {
    let (dot, mut dense) = initial(terms);
    // The zero coefficient pairs even entries. For the quadratic
    // coefficient add each odd entry to its even sibling before pairing.
    let mut msg = [dot, ZERO, dot];
    for t in terms.iter().filter(|t| !t.deferred()) {
        msg[2] += t.correction(ONE, ONE, t.matrix[0], t.witness[0]);
    }
    ps.add_round_poly(&msg, false);
    // After binding the selector at r and a prefix of the column point x,
    // the dense tables have coefficient a = 1+r. The two constants sit
    // at column zero with coefficient b = r·eq(x,0). No division by a.
    let mut b = ps.sample();
    let a = ONE + b;
    let mut point = Vec::with_capacity(bits);
    for _ in 0..bits {
        let mut msg = dense.map(|v| v * (a * a));
        for t in terms.iter().filter(|t| !t.deferred()) {
            let (m, w) = (&t.matrix, &t.witness);
            msg[0] += t.correction(a, b, m[0], w[0]);
            msg[2] += t.correction(a, b, m[0] + m[1], w[0] + w[1]);
        }
        ps.add_round_poly(&msg, false);
        let r = ps.sample();
        point.push(r);
        b *= ONE + r;
        dense = fold(terms, r);
    }
    // A deferred matrix still mixes with live witnesses when the component
    // axis folds. Evaluate it at the shared point once, before that mix.
    let width = terms
        .iter()
        .filter(|t| t.deferred())
        .map(|t| t.matrix.len())
        .max();
    if let Some(width) = width {
        let eq = crate::kernels::packed::eq_prefix(&point, width);
        parallel::chunks_mut(terms, 1, |_, t| {
            let t = &mut t[0];
            if t.deferred() {
                t.matrix[0] = poly::dot(&t.matrix, &eq);
            }
        });
    }
    let (m, f) = terms
        .iter()
        .map(|t| {
            (
                t.weight * (a * t.matrix[0] + b * t.constant),
                a * t.witness() + b * t.support,
            )
        })
        .unzip();
    (point, m, f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use primitives::multilinear::eq_table;

    // Reference the complete selector × column × component cube, including
    // constant-only components, gaps, odd tails and multiple worker blocks.
    #[test]
    fn contraction_matches_dense_transcript() {
        for bits in [0, 3, 13] {
            let n = 1 << bits;
            let mut m = vec![ZERO; 2 * n * 8];
            let mut w = vec![ZERO; m.len()];
            let mut terms = Vec::new();
            for (c, (mw, fw)) in [
                (0, 0),
                (1, 0),
                (0, 1),
                (5, 3),
                (8, 17),
                (4103, 4095),
                (n, n),
                (n, 0),
            ]
            .into_iter()
            .enumerate()
            {
                let element =
                    |x: usize| F128::new((23 * c + x + 1) as u64, (x * 13 + 2 * c + 3) as u64);
                // Slots 1 and 7 are absent, slot 0 has only its support.
                let weight = element(1);
                let support = if c == 1 || c == 7 { ZERO } else { element(2) };
                let base = 2 * n * c;
                let mut entries = vec![];
                for i in 0..mw.min(n) {
                    if i % 3 == 1 {
                        continue;
                    }
                    let v = element(3 * i + 4);
                    entries.push((2 * i, v));
                    m[base + 2 * i] = weight * v;
                }
                if c % 2 == 0 || c == 7 {
                    entries.push((1, element(3)));
                    entries.sort_by_key(|&(i, _)| i);
                    m[base + 1] = weight * element(3);
                }
                w[base + 1] = support;
                let witness = (0..fw.min(n))
                    .map(|i| {
                        let v = element(3 * i + 5);
                        w[base + 2 * i] = v;
                        v
                    })
                    .collect();
                let mut term = Term::new(witness);
                term.prepare(entries.into_iter(), weight, support);
                assert_eq!(term.deferred(), c == 1 || c == 7);
                terms.push(term);
            }
            let state = || ProverState::from_label(b"affine column product");
            let mut reference = state();
            let (point, left, right) = poly::product(&mut reference, m, w.clone());
            let mut actual = state();
            let (x, mut m, mut f) = prove(&mut actual, &mut terms, bits);
            m.resize(8, ZERO);
            f.resize(8, ZERO);
            let (z, l, r) = poly::product(&mut actual, m, f);
            assert_eq!(point[1..], [x.as_slice(), z.as_slice()].concat());
            assert_eq!((l, r), (left, right));
            assert_eq!(actual.into_proof(), reference.into_proof());
            let expected: F128 = w
                .iter()
                .step_by(2)
                .zip(eq_table(&point[1..]))
                .map(|(&v, e)| v * e)
                .sum();
            let p: F128 = terms
                .iter()
                .zip(eq_table(&z))
                .map(|(t, e)| t.witness() * e)
                .sum();
            assert_eq!(p, expected);
        }
    }
}
