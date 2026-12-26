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
        // Short inputs do not repay the extra projection. Zero instance
        // coordinates go straight to a component or row round.
        if widths[0] == 0 || rows.iter().map(|r| r.packs()).sum::<usize>() < 1 << 16 {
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
        // Project a few pairs at a time into a reusable worker-local buffer.
        const BLOCK: usize = 2048;
        const CHUNK: usize = 128;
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
            || [EMPTY; CHUNK],
            || EMPTY,
            |buffer, out, i| {
                let (row, start, end) = jobs[i];
                let scale = self
                    .inner
                    .tail(row.row << self.inner.widths[1] | row.component);
                if scale == F128::ZERO {
                    return;
                }
                let mut sum = EMPTY;
                for first in (start..end).step_by(CHUNK) {
                    let values = &mut buffer[..CHUNK.min(end - first)];
                    for (j, dst) in values.iter_mut().enumerate() {
                        *dst = fold.at(row, first + j);
                    }
                    let msg = weighted_round_part(values, &self.inner.weights[0][first..]);
                    for j in 0..3 {
                        sum[j] += msg[j];
                    }
                }
                for j in 0..3 {
                    out[j] += scale * sum[j];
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
