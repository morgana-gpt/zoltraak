//! A common quadratic layer over ragged rows. Only materialize the next
//! axis after the previous one has collapsed, so different component widths
//! and call counts do not multiply one another.
use super::*;
use primitives::field::F128Unreduced;
use std::collections::BTreeMap;
mod boolean;
pub(super) use boolean::Boolean;
pub(super) type Abc = [F128; 3];
const EMPTY: Abc = [F128::ZERO; 3];
pub(super) struct Row<const N: usize = 3> {
    index: usize,
    // Values before start are zero. Keep start even so that adjacent
    // pairs in the buffer are the same pairs as in the full axis.
    start: usize,
    values: Vec<[F128; N]>,
}
impl<const N: usize> Row<N> {
    pub(super) fn new(index: usize, values: Vec<[F128; N]>) -> Self {
        Self {
            index,
            values,
            start: 0,
        }
    }
}
/// Instance, component and local row axes, in sumcheck order.
pub(super) struct Cubic<const N: usize = 3> {
    widths: [usize; 3],
    axis: usize,
    rows: Vec<Row<N>>,
    weights: [Vec<F128>; 3],
    scale: F128,
}
impl<const N: usize> Cubic<N> {
    pub fn new(widths: [usize; 3], mut rows: Vec<Row<N>>, weights: [Vec<F128>; 3]) -> Self {
        // The pool claims large contiguous batches first and smaller ones
        // near the end. Give it short rows first so that a cluster of long
        // rows can be shared by more workers, especially during binding.
        // The original row index still determines every weight.
        if widths[0] >= 10 && parallel::num_threads() > 1 {
            rows.sort_by_key(|row| row.values.len());
        }
        Self {
            widths,
            axis: 0,
            rows,
            weights,
            scale: F128::ONE,
        }
    }
    fn tail(&self, mut index: usize) -> F128 {
        let mut v = self.scale;
        for d in self.axis + 1..self.widths.len() {
            let len = 1 << self.widths[d];
            v *= self.weights[d][index & (len - 1)];
            index >>= self.widths[d];
        }
        v
    }
    /// The constant, quadratic and cubic coefficients sent to the verifier.
    pub fn message(&self) -> [F128; 3] {
        // A busy component may supply just one long row. Split on even
        // boundaries so that each adjacent pair belongs to exactly one job.
        const BLOCK: usize = 2048;
        // Short rows need a single job each. The initial sort keeps
        // them together across instance rounds, and eventually all rows
        // fit a single block. Avoid a fresh job list for that prefix.
        let short = if self.weights[self.axis].len() <= BLOCK {
            self.rows.len()
        } else {
            self.rows
                .iter()
                .take_while(|r| r.values.len() <= BLOCK)
                .count()
        };
        let mut jobs = Vec::new();
        for row in &self.rows[short..] {
            for (i, chunk) in row.values.chunks(BLOCK).enumerate() {
                jobs.push((row.index, row.start + i * BLOCK, chunk));
            }
        }
        parallel::map_reduce_with_state(
            short + jobs.len(),
            || (),
            || [F128::ZERO; 3],
            |(), out, i| {
                let (index, start, values) = if i < short {
                    let row = &self.rows[i];
                    (row.index, row.start, row.values.as_slice())
                } else {
                    jobs[i - short]
                };
                let scale = self.tail(index);
                if scale != F128::ZERO {
                    let msg = weighted_round_part(values, &self.weights[self.axis][start..]);
                    for j in 0..3 {
                        out[j] += scale * msg[j];
                    }
                }
            },
            |a, b| std::array::from_fn(|j| a[j] + b[j]),
        )
    }
    pub fn bind(&mut self, r: F128) {
        let grain = if self.axis == 0 && self.widths[0] >= 10 {
            1
        } else {
            16
        };
        parallel::chunks_mut(&mut self.rows, grain, |_, rows| {
            for row in rows {
                let n = row.values.len().div_ceil(2);
                for i in 0..n {
                    let a = row.values[2 * i];
                    let b = row
                        .values
                        .get(2 * i + 1)
                        .copied()
                        .unwrap_or([F128::ZERO; N]);
                    row.values[i] = std::array::from_fn(|j| a[j] + r * (a[j] + b[j]));
                }
                row.values.truncate(n);
                // An odd first output needs its zero sibling on the left.
                row.start >>= 1;
                if row.start & 1 != 0 {
                    row.values.insert(0, [F128::ZERO; N]);
                    row.start -= 1;
                }
            }
        });
        poly::fold(&mut self.weights[self.axis], r);
    }
    pub fn next(&mut self) {
        self.scale *= self.weights[self.axis][0];
        self.axis += 1;
        let b = self.widths[self.axis];
        // Visit each group's coordinates in ascending order. This also
        // keeps releases of the instance buffers together by component.
        // The next transition already gets sorted rows from the map.
        if self.axis == 1 {
            self.rows.sort_by_key(|row| row.index & ((1 << b) - 1));
        }
        let mut groups = BTreeMap::<usize, Row<N>>::new();
        for row in self.rows.drain(..) {
            let index = row.index >> b;
            let j = row.index & ((1 << b) - 1);
            // A component with many groups can be the only one in a
            // high group. Omit the leading zero pairs up to its index.
            let dest = groups.entry(index).or_insert_with(|| Row {
                index,
                start: j & !1,
                values: Vec::new(),
            });
            let pos = j - dest.start;
            dest.values.resize(pos + 1, [F128::ZERO; N]);
            dest.values[pos] = row.values[0];
        }
        self.rows = groups.into_values().collect();
    }
    pub fn value(&self) -> Abc {
        self.rows.first().map_or(EMPTY, |r| abc(r.values[0]))
    }
}

// The two bus inputs have third coordinate a + b. This relation is
// preserved by every linear fold and by padding, so store only the pair.
#[inline]
fn abc<const N: usize>(v: [F128; N]) -> Abc {
    const { assert!(N == 2 || N == 3) };
    [v[0], v[1], if N == 2 { v[0] + v[1] } else { v[2] }]
}

/// Accumulate one adjacent pair, whether projected on demand or stored.
#[inline]
fn add_pair<const N: usize>(
    h: &mut [F128Unreduced; 3],
    lo: [F128; N],
    hi: [F128; N],
    w: F128,
    v: F128,
) {
    let [a, b, c] = abc(lo);
    let [x, y, z] = abc(hi);
    let dw = w + v;
    let p0 = a * b + c;
    let p2 = (a + x) * (b + y);
    let p1 = (x * y + z) + p0 + p2;
    h[0] ^= w.mul_unreduced(p0);
    h[1] ^= w.mul_unreduced(p2) ^ dw.mul_unreduced(p1);
    h[2] ^= dw.mul_unreduced(p2);
}

/// Sum w(X) (A(X) B(X) + C(X)) over pairs, with zero extension.
/// The verifier reconstructs the linear coefficient from the previous claim.
fn weighted_round_part<const N: usize>(values: &[[F128; N]], weights: &[F128]) -> [F128; 3] {
    let mut h = [F128Unreduced::ZERO; 3];
    // Without a right sibling the lifted bus input is [a, 0, a].
    // Its product vanishes, leaving just the weighted linear term.
    if N == 2 && values.iter().all(|v| v[1] == F128::ZERO) {
        for (pair, w) in values.chunks(2).zip(weights.chunks(2)) {
            let a = pair[0][0];
            let x = pair.get(1).map_or(F128::ZERO, |v| v[0]);
            let dw = w[0] + w.get(1).copied().unwrap_or(F128::ZERO);
            h[0] ^= w[0].mul_unreduced(a);
            h[1] ^= dw.mul_unreduced(a + x);
        }
        return h.map(F128Unreduced::reduce);
    }
    // Keep the zero-extension checks out of the complete pairs.
    for (&[a, b], &[w, v]) in values
        .as_chunks::<2>()
        .0
        .iter()
        .zip(weights.as_chunks::<2>().0)
    {
        add_pair(&mut h, a, b, w, v);
    }
    let n = values.len().min(weights.len());
    if n % 2 != 0 {
        add_pair(
            &mut h,
            values[n - 1],
            values.get(n).copied().unwrap_or([F128::ZERO; N]),
            weights[n - 1],
            weights.get(n).copied().unwrap_or(F128::ZERO),
        );
    }
    h.map(F128Unreduced::reduce)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ragged_instance_rows_keep_their_component_and_group() {
        let widths = [12, 3, 2];
        let weights = widths.map(|bits| vec![F128::ONE; 1 << bits]);
        let rows = [(1, 2049), (17, 2049), (3, 1), (14, 17), (22, 17)]
            .map(|(index, n)| Row::new(index, vec![[F128::new(index as u64, 1); 3]; n]));
        let mut cubic = Cubic::new(widths, Vec::from(rows), weights);
        // Binding at zero preserves each row's first entry.
        for _ in 0..widths[0] {
            cubic.bind(F128::ZERO);
        }
        cubic.next();
        assert_eq!(cubic.rows.len(), 3);
        for row in &cubic.rows {
            for (component, &value) in row.values.iter().enumerate() {
                let index = (row.index << widths[1]) | (row.start + component);
                let expected = if [1, 17, 3, 14, 22].contains(&index) {
                    [F128::new(index as u64, 1); 3]
                } else {
                    EMPTY
                };
                assert_eq!(value, expected);
            }
        }
    }

    #[test]
    fn shifted_groups_match_full_axes() {
        let widths = [0, 13, 3];
        let sample = |i: usize| F128::new(i as u64 + 1, !(i as u64));
        let weights = widths.map(|bits| (0..1 << bits).map(sample).collect::<Vec<_>>());
        let mut rows = Vec::new();
        let mut full = Vec::new();
        // A singleton, an odd start, holes across multiple jobs, and a
        // nonzero offset again on the final axis. Shuffle the input order.
        for (group, components) in [(3, &[8191][..]), (6, &[7201, 947, 948][..])] {
            let mut values = vec![EMPTY; 1 << widths[1]];
            for &c in components {
                let index = (group << widths[1]) | c;
                values[c] = std::array::from_fn(|i| sample(3 * index + i));
                rows.push(Row::new(index, vec![values[c]]));
            }
            full.push(Row::new(group, values));
        }
        let mut actual = Cubic::new(widths, rows, weights.clone());
        actual.next();
        assert_eq!(actual.rows[0].start, 8190);
        let mut dense = Cubic::new(widths, full, weights);
        dense.axis = 1;
        dense.scale = dense.weights[0][0];
        for axis in [1, 2] {
            if axis == 2 {
                actual.next();
                dense.next();
                let row = &mut dense.rows[0];
                row.values.splice(..0, vec![EMPTY; row.start]);
                row.start = 0;
            }
            for i in 0..widths[axis] {
                assert_eq!(actual.message(), dense.message());
                let r = sample(93 + i);
                actual.bind(r);
                dense.bind(r);
            }
        }
        assert_eq!(actual.value(), dense.value());
    }

    #[test]
    fn bus_pairs_match_expanded_triples_on_every_axis() {
        let widths = [12, 4, 3];
        let sample = |i: usize| F128::new(3 * i as u64 + 2, !(i as u64));
        let weights = widths.map(|bits| (0..1 << bits).map(sample).collect::<Vec<_>>());
        let mut pairs = Vec::new();
        let mut triples = Vec::new();
        // The last row has no right sibling. Include odd lengths, holes
        // between components and a row split across message jobs.
        for (index, len, right) in [(35, 2051, true), (44, 7, true), (119, 13, false)] {
            let values: Vec<_> = (0..len)
                .map(|i| {
                    let a = sample(index + 2 * i);
                    let b = if right {
                        sample(index + 2 * i + 1)
                    } else {
                        F128::ZERO
                    };
                    [a, b]
                })
                .collect();
            let full = values.iter().map(|&[a, b]| [a, b, a + b]).collect();
            pairs.push(Row::new(index, values));
            triples.push(Row::new(index, full));
        }
        let mut bus = Cubic::new(widths, pairs, weights.clone());
        let mut full = Cubic::new(widths, triples, weights);
        for (axis, bits) in widths.into_iter().enumerate() {
            if axis != 0 {
                bus.next();
                full.next();
            }
            for i in 0..bits {
                assert_eq!(bus.message(), full.message());
                let r = sample(17 * axis + i + 97);
                bus.bind(r);
                full.bind(r);
            }
        }
        assert_eq!(bus.value(), full.value());
    }

    #[test]
    fn transmitted_coefficients_match_direct_interpolation() {
        let sample = |i: usize| F128::new((i + 2) as u64, (3 * i + 7) as u64);
        let values: Vec<Abc> = (0..4097)
            .map(|i| std::array::from_fn(|j| sample(3 * i + j)))
            .collect();
        let weights: Vec<_> = (0..4098).map(|i| sample(i + 12417)).collect();
        for n in [0, 1, 2, 7, 31, 2048, 4097] {
            let evaluate = |r: F128| {
                let bind = |lo: F128, hi: F128| lo + (lo + hi) * r;
                values[..n]
                    .chunks(2)
                    .zip(weights.chunks_exact(2))
                    .map(|(v, w)| {
                        let hi = v.get(1).copied().unwrap_or(EMPTY);
                        let [a, b, c] = std::array::from_fn(|i| bind(v[0][i], hi[i]));
                        bind(w[0], w[1]) * (a * b + c)
                    })
                    .sum::<F128>()
            };
            let [h0, h2, h3] = weighted_round_part(&values[..n], &weights);
            let h1 = evaluate(F128::ZERO) + evaluate(F128::ONE) + h2 + h3;
            for r in [F128::ZERO, F128::ONE, sample(129), sample(5021)] {
                assert_eq!(h0 + r * (h1 + r * (h2 + r * h3)), evaluate(r));
            }
        }
    }
}
