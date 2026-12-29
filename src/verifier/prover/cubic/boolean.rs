//! Delay expansion of packed Boolean operands until the first instance
//! challenge is known. Only the resulting half-width rows outlive the round.
use super::*;

struct Packed<'a> {
    rows: &'a [rs64::Operands<'a>],
    fold: rs64::Fold,
}

pub(in crate::verifier::prover) struct Boolean<'a> {
    packed: Option<Packed<'a>>,
    inner: Cubic,
}

impl<'a> Boolean<'a> {
    pub(in crate::verifier::prover) fn new(
        widths: [usize; 3],
        rows: &'a [rs64::Operands<'a>],
        weights: [Vec<F128>; 3],
        mu: &[F128],
    ) -> Self {
        let mut result = Self {
            packed: Some(Packed {
                rows,
                fold: rs64::Fold::new(mu),
            }),
            inner: Cubic::new(widths, Vec::new(), weights),
        };
        // Only complete pairs save a projected triple. A singleton row
        // needs the same storage even after binding the first coordinate.
        if widths[0] == 0 || rows.iter().map(|r| r.packs() / 2).sum::<usize>() < 1 << 15 {
            result.expand(None);
        }
        result
    }

    fn expand(&mut self, bind: Option<F128>) {
        let Packed { rows, fold } = self.packed.take().unwrap();
        let dims = self.inner.widths;
        let values = fold.rows(rows, bind);
        let data = rows
            .iter()
            .zip(values)
            .map(|(r, values)| Row::new(r.row << dims[1] | r.component, values))
            .collect();
        let mut weights = std::mem::take(&mut self.inner.weights);
        if let Some(r) = bind {
            poly::fold(&mut weights[0], r);
        }
        self.inner = Cubic::new(dims, data, weights);
    }

    pub(in crate::verifier::prover) fn message(&self) -> Abc {
        let Some(Packed { rows, fold }) = &self.packed else {
            return self.inner.message();
        };
        // Each job covers complete pairs, except for an optional odd tail.
        const BLOCK: usize = 2048;
        let jobs: Vec<_> = rows
            .iter()
            .flat_map(|row| {
                let n = row.packs();
                (0..n)
                    .step_by(BLOCK)
                    .map(move |start| (row, start, (start + BLOCK).min(n)))
            })
            .collect();
        parallel::map_reduce_with_state(
            jobs.len(),
            || (),
            || EMPTY,
            |(), out, i| {
                let (row, start, end) = jobs[i];
                let scale = self
                    .inner
                    .tail(row.row << self.inner.widths[1] | row.component);
                if scale == F128::ZERO {
                    return;
                }
                // The instance axis has at least one bit, so the last
                // odd pack still has a weight for its zero sibling.
                let weights = &self.inner.weights[0];
                // A * B + C is zero throughout this block if C and
                // either factor are absent. Retain every live column in
                // the bind, since the next axis may mix different rows.
                if row.words[2].len() <= start
                    && (row.words[0].len() <= start || row.words[1].len() <= start)
                {
                    return;
                }
                let mut sum = [F128Unreduced::ZERO; 3];
                row.project_pairs(
                    start,
                    end,
                    |a, b| [fold.lookup(a), fold.lookup(b)],
                    |p, [[a, x], [b, y], [c, z]]| {
                        add_pair(&mut sum, [a, b, c], [x, y, z], weights[p], weights[p + 1]);
                    },
                );
                for j in 0..3 {
                    out[j] += scale * sum[j].reduce();
                }
            },
            |a, b| std::array::from_fn(|i| a[i] + b[i]),
        )
    }

    pub(in crate::verifier::prover) fn bind(&mut self, r: F128) {
        if self.packed.is_some() {
            self.expand(Some(r));
        } else {
            self.inner.bind(r);
        }
    }
    pub(in crate::verifier::prover) fn next(&mut self) {
        debug_assert!(self.packed.is_none());
        self.inner.next();
    }
    pub(in crate::verifier::prover) fn value(&self) -> Abc {
        debug_assert!(self.packed.is_none());
        self.inner.value()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_counts_only_complete_pairs() {
        let words = vec![3u64; 1 << 16];
        let mu = [F128::ONE; 64];
        for n in [65535, 65536] {
            let rows = [n, 1].map(|len| rs64::Operands {
                row: 0,
                component: usize::from(len == 1),
                words: [&words[..len]; 3],
            });
            let widths = [16, 1, 0];
            let weights = widths.map(|bits| vec![F128::ONE; 1 << bits]);
            let stage = Boolean::new(widths, &rows, weights, &mu);
            assert_eq!(stage.packed.is_some(), n == 65536);
        }
    }

    #[test]
    fn first_message_and_ragged_bind_match_materialized_rows() {
        let widths = [17, 3, 2];
        let element = |j: usize| F128::new(!((j * 3) as u64), j as u64 + 1);
        let weights = widths.map(|n| (0..1 << n).map(element).collect::<Vec<_>>());
        let mu: Vec<_> = (0..64).map(|j| element(j + 13)).collect();
        let data: Vec<_> = (0..=65536u64)
            .map(|i| i.wrapping_mul(0x9e3779b97f4a7c15))
            .collect();
        let rows = [
            (1, 1, 1),
            (0, 3, 65537),
            (3, 3, 2049),
            (0, 0, 128),
            (1, 7, 127),
        ]
        .map(|(row, component, n)| rs64::Operands {
            row,
            component,
            words: [&data[..n], &data[..n / 2], &data[1..n]],
        });
        // Every nonempty subset of columns remains live at pack 2048.
        // At pack 8192, only those same columns have a lone final word.
        let mut rows = Vec::from(rows);
        for mask in 1..8 {
            rows.push(rs64::Operands {
                row: 2,
                component: mask,
                words: std::array::from_fn(|j| {
                    let n = if mask & (1 << j) != 0 { 8193 } else { 2048 - j };
                    &data[j..j + n]
                }),
            });
        }
        let mut actual = Boolean::new(widths, &rows, weights.clone(), &mu);
        assert!(actual.packed.is_some());
        let mut full = Boolean::new(widths, &rows, weights, &mu);
        full.expand(None);
        for (axis, bits) in widths.into_iter().enumerate() {
            if axis > 0 {
                actual.next();
                full.next();
            }
            for bit in 0..bits {
                assert_eq!(actual.message(), full.message());
                let r = element(923 + bit + 17 * axis);
                actual.bind(r);
                full.bind(r);
            }
        }
        assert_eq!(actual.value(), full.value());
    }
}
