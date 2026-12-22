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
pub(super) struct Weight {
    pub scale: F128,
    pub axes: [Vec<F128>; 4],
}
pub(super) struct Cubic {
    widths: [usize; 4],
    axis: usize,
    pub rows: Vec<Row>,
    weights: Vec<Weight>,
    kappa: F128,
}
impl Cubic {
    pub fn new(widths: [usize; 4], rows: Vec<Row>, weights: Vec<Weight>, kappa: F128) -> Self {
        Self {
            widths,
            axis: 0,
            rows,
            weights,
            kappa,
        }
    }
    fn tail(&self, w: &Weight, mut index: usize) -> F128 {
        let mut v = w.scale;
        for d in self.axis + 1..4 {
            let len = 1 << self.widths[d];
            v *= w.axes[d][index & (len - 1)];
            index >>= self.widths[d];
        }
        v
    }
    pub fn message(&self) -> [F128; 4] {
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
            || [F128::ZERO; 4],
            |(), out, i| {
                let (index, start, values) = jobs[i];
                for w in &self.weights {
                    let scale = self.tail(w, index);
                    if scale == F128::ZERO {
                        continue;
                    }
                    let msg = weighted_round_part(values, &w.axes[self.axis][start..], self.kappa);
                    for j in 0..4 {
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
        for w in &mut self.weights {
            poly::fold(&mut w.axes[self.axis], r);
        }
    }
    pub fn next(&mut self) {
        for w in &mut self.weights {
            w.scale *= w.axes[self.axis][0];
        }
        self.axis += 1;
        if self.axis == 4 {
            return;
        }
        let b = self.widths[self.axis];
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

/// Sum w(X) (A(X) B(X) + kappa C(X)) over pairs, with zero extension.
fn weighted_round_part(values: &[Abc], weights: &[F128], kappa: F128) -> [F128; 4] {
    let mut h = [F128::ZERO; 4];
    let plain = kappa == F128::ONE;
    let zero = F128::ZERO;
    for j in 0..values.len().min(weights.len()).div_ceil(2) {
        let lo = values[2 * j];
        let hi = values.get(2 * j + 1).copied().unwrap_or(EMPTY);
        let w0 = weights[2 * j];
        let w = (w0, w0 + weights.get(2 * j + 1).copied().unwrap_or(zero));
        let [a, b, c] = std::array::from_fn(|k| (lo[k], lo[k] + hi[k]));
        let c = if plain { c } else { (kappa * c.0, kappa * c.1) };
        let (low, high) = (a.0 * b.0, a.1 * b.1);
        let p = [
            low + c.0,
            (a.0 + a.1) * (b.0 + b.1) + low + high + c.1,
            high,
        ];
        h[0] += w.0 * p[0];
        h[1] += w.0 * p[1] + w.1 * p[0];
        h[2] += w.0 * p[2] + w.1 * p[1];
        h[3] += w.1 * p[2];
    }
    h
}
