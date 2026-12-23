use super::NaiveMatrix;
use crate::verifier::prover::native;
use primitives::field::{F64, F128};
use std::collections::HashMap;
pub(super) struct SparseRows {
    offsets: Vec<usize>,
    terms: Vec<(usize, F128)>,
}
impl SparseRows {
    fn new(n: usize, entries: impl Iterator<Item = (usize, usize, F128)> + Clone) -> Self {
        let mut offsets = vec![0; n + 1];
        for (row, _, _) in entries.clone() {
            offsets[row + 1] += 1;
        }
        for i in 0..n {
            offsets[i + 1] += offsets[i];
        }
        let mut next = offsets[..n].to_vec();
        let mut terms = vec![(0, F128::ZERO); offsets[n]];
        for (row, col, w) in entries {
            terms[next[row]] = (col, w);
            next[row] += 1;
        }
        Self { offsets, terms }
    }
    pub(super) fn apply(&self, input: &[F128]) -> Vec<F128> {
        let mut out = vec![F128::ZERO; self.offsets.len() - 1];
        parallel::chunks_mut(&mut out, 512, |chunk, rows| {
            for (dst, bounds) in rows.iter_mut().zip(self.offsets[chunk * 512..].windows(2)) {
                let mut sum = F128::ZERO;
                for &(col, coefficient) in &self.terms[bounds[0]..bounds[1]] {
                    let x = input[col];
                    sum += if coefficient == F128::ONE {
                        x
                    } else if coefficient.c1 == 0 {
                        x.mul_base(F64(coefficient.c0))
                    } else {
                        x * coefficient
                    };
                }
                *dst = sum;
            }
        });
        out
    }
}

pub(super) struct Products {
    pub(super) forward: SparseRows,
    pub(super) transpose: SparseRows,
    pub(super) rows: Vec<u128>,
    pub(super) columns: Vec<u128>,
}

impl Products {
    pub(super) fn new(key: &NaiveMatrix) -> Self {
        let p = &key.program;
        let source_bits = 1 + usize::from(p.input_bits);
        let raw = key
            .entries()
            .filter(|e| e.value() != crate::transcript::ZERO)
            .map(|e| {
                let row = (u128::from(e.row) << 3) | e.channel as u128;
                let u = e.column.map_or(1, |x| 2 * u128::from(x));
                let col = (u128::from(e.component) << source_bits) | u;
                (row, col, native(e.value()))
            })
            .collect::<Vec<_>>();
        let support = |mut keys: Vec<u128>| {
            keys.sort_unstable();
            keys.dedup();
            let indices: HashMap<_, _> = keys.iter().copied().zip(0..).collect();
            (keys, indices)
        };
        let (row_indices, rows) = support(raw.iter().map(|e| e.0).collect());
        let (col_indices, cols) = support(raw.iter().map(|e| e.1).collect());
        let entries = raw
            .into_iter()
            .map(|(r, c, w)| (rows[&r], cols[&c], w))
            .collect::<Vec<_>>();
        let forward = SparseRows::new(rows.len(), entries.iter().copied());
        let transpose = SparseRows::new(cols.len(), entries.iter().map(|&(r, c, w)| (c, r, w)));
        Self {
            forward,
            transpose,
            rows: row_indices,
            columns: col_indices,
        }
    }
}
