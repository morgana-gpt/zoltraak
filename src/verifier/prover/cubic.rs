//! A common quadratic layer over ragged rows. Only materialize the next
//! axis after the previous one has collapsed, so different component widths
//! and call counts do not multiply one another.
use super::*;
use std::collections::BTreeMap;
pub(super) type Abc = [F128; 3];
const EMPTY: Abc = [F128::ZERO; 3];
pub(super) struct Row {
    pub index: usize,
    pub values: Vec<Abc>,
}
/// Instance, component and local row axes, in sumcheck order.
pub(super) struct Cubic {
    widths: [usize; 3],
    axis: usize,
    rows: Vec<Row>,
    weights: [Vec<F128>; 3],
    scale: F128,
}
impl Cubic {
    pub fn new(widths: [usize; 3], mut rows: Vec<Row>, weights: [Vec<F128>; 3]) -> Self {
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
        let jobs: Vec<_> = self
            .rows
            .iter()
            .flat_map(|row| {
                row.values
                    .chunks(BLOCK)
                    .enumerate()
                    .map(move |(i, chunk)| (row.index, i * BLOCK, chunk))
            })
            .collect();
        parallel::map_reduce_with_state(
            jobs.len(),
            || (),
            || [F128::ZERO; 3],
            |(), out, i| {
                let (index, start, values) = jobs[i];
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
                    let b = row.values.get(2 * i + 1).copied().unwrap_or(EMPTY);
                    row.values[i] = std::array::from_fn(|j| a[j] + r * (a[j] + b[j]));
                }
                row.values.truncate(n);
            }
        });
        poly::fold(&mut self.weights[self.axis], r);
    }
    pub fn next(&mut self) {
        self.scale *= self.weights[self.axis][0];
        self.axis += 1;
        let b = self.widths[self.axis];
        // Restore component order before draining the instance rows. This
        // keeps releases of the large buffers together by allocation group.
        if self.axis == 1 && self.widths[0] >= 10 && parallel::num_threads() > 1 {
            self.rows.sort_by_key(|row| row.index & ((1 << b) - 1));
        }
        let mut groups = BTreeMap::<usize, Vec<Abc>>::new();
        for row in self.rows.drain(..) {
            let j = row.index & ((1 << b) - 1);
            let values = groups.entry(row.index >> b).or_default();
            if values.len() <= j {
                values.resize(j + 1, EMPTY);
            }
            values[j] = row.values[0];
        }
        self.rows = groups
            .into_iter()
            .map(|(index, values)| Row { index, values })
            .collect();
    }
    pub fn value(&self) -> Abc {
        self.rows.first().map_or(EMPTY, |r| r.values[0])
    }
}

/// Sum w(X) (A(X) B(X) + C(X)) over pairs, with zero extension.
/// The verifier reconstructs the linear coefficient from the previous claim.
fn weighted_round_part(values: &[Abc], weights: &[F128]) -> [F128; 3] {
    use primitives::field::F128Unreduced;
    let mut h = [F128Unreduced::ZERO; 3];
    let mut add = |[a, b, c]: Abc, [x, y, z]: Abc, w: F128, v: F128| {
        let dw = w + v;
        let p0 = a * b + c;
        let p2 = (a + x) * (b + y);
        let p1 = (x * y + z) + p0 + p2;
        h[0] ^= w.mul_unreduced(p0);
        h[1] ^= w.mul_unreduced(p2) ^ dw.mul_unreduced(p1);
        h[2] ^= dw.mul_unreduced(p2);
    };
    // Keep the zero-extension checks out of the complete pairs.
    for (&[a, b], &[w, v]) in values
        .as_chunks::<2>()
        .0
        .iter()
        .zip(weights.as_chunks::<2>().0)
    {
        add(a, b, w, v);
    }
    let n = values.len().min(weights.len());
    if n % 2 != 0 {
        add(
            values[n - 1],
            values.get(n).copied().unwrap_or(EMPTY),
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
        let rows = [(1, 2049), (17, 2049), (3, 1), (14, 17), (22, 17)].map(|(index, n)| Row {
            index,
            values: vec![[F128::new(index as u64, 1); 3]; n],
        });
        let mut cubic = Cubic::new(widths, Vec::from(rows), weights);
        // Binding at zero preserves each row's first entry.
        for _ in 0..widths[0] {
            cubic.bind(F128::ZERO);
        }
        cubic.next();
        assert_eq!(cubic.rows.len(), 3);
        for row in &cubic.rows {
            for (component, &value) in row.values.iter().enumerate() {
                let index = (row.index << widths[1]) | component;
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
