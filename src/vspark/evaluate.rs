//! Reference evaluation. Each leaf reads at most two adjacent packed words.
use super::{
    AffineMap, Dictionary, Matrix, MatrixId, Term,
    matrix::{check_words, coordinates},
};
use crate::K;

fn read(words: &[u64], bit: usize, width: usize) -> u64 {
    let (i, shift) = (bit / 64, bit % 64);
    let mut value = words[i] >> shift;
    if shift + width > 64 {
        value |= words[i + 1] << (64 - shift);
    }
    value & (u64::MAX >> (64 - width))
}

fn xor_into(words: &mut [u64], bit: usize, width: usize, value: u64) {
    let (i, shift) = (bit / 64, bit % 64);
    words[i] ^= value << shift;
    if shift + width > 64 {
        words[i + 1] ^= value >> (64 - shift);
    }
}

impl Matrix {
    /// Packed columns of a single leaf, shared by dictionary evaluation,
    /// scalar openings and equality-weighted products.
    pub(crate) fn with_columns(&self, visit: impl FnOnce(&[u64])) {
        static POWERS: std::sync::LazyLock<[[u64; 64]; 64]> = std::sync::LazyLock::new(|| {
            std::array::from_fn(|k| std::array::from_fn(|j| (K(1 << k) * K(1 << j)).0))
        });
        match self {
            Matrix::Binary { cols, entries, .. } => {
                let mut columns = [0; 64];
                for &e in entries {
                    let (col, row) = coordinates(e);
                    columns[col] |= 1u64 << row;
                }
                visit(&columns[..*cols]);
            }
            Matrix::MulPower(k) => visit(&POWERS[*k as usize]),
            Matrix::Sum { .. } => unreachable!(),
        }
    }
}

impl Dictionary {
    /// Translate relative placements without recursing on the Rust stack.
    pub(crate) fn leaves(&self, matrix: MatrixId, mut visit: impl FnMut(usize, usize, &Matrix)) {
        let mut stack = vec![Term {
            source: 0,
            target: 0,
            matrix,
        }];
        while let Some(Term {
            source,
            target,
            matrix,
        }) = stack.pop()
        {
            let m = self.get(matrix);
            match m {
                Matrix::Sum { terms, .. } => {
                    // Each parent was bounds-checked when interned.
                    stack.extend(terms.iter().map(|t| Term {
                        source: source + t.source,
                        target: target + t.target,
                        matrix: t.matrix,
                    }));
                }
                _ => {
                    let (rows, cols) = m.dimensions();
                    if rows != 0 && cols != 0 {
                        visit(source, target, m);
                    }
                }
            }
        }
    }

    pub fn evaluate(&self, matrix: MatrixId, input: &[u64]) -> Vec<u64> {
        let (rows, cols) = self.get(matrix).dimensions();
        check_words(cols, input);
        let mut out = vec![0; rows.div_ceil(64)];
        self.leaves(matrix, |source, target, leaf| {
            let (height, width) = leaf.dimensions();
            let x = read(input, source, width);
            let y = match leaf {
                Matrix::Binary { entries, .. } => {
                    let mut y = 0;
                    for &entry in entries {
                        let (col, row) = coordinates(entry);
                        y ^= ((x >> col) & 1) << row;
                    }
                    y
                }
                Matrix::MulPower(k) => (K(1 << k) * K(x)).0,
                Matrix::Sum { .. } => unreachable!(),
            };
            xor_into(&mut out, target, height, y);
        });
        out
    }

    pub fn evaluate_affine(&self, map: &AffineMap, input: &[u64]) -> Vec<u64> {
        let mut out = self.evaluate(map.matrix, input);
        for (y, c) in out.iter_mut().zip(&map.constant) {
            *y ^= c;
        }
        out
    }

    /// Visit the placed blocks as at most 64 packed columns. Overlaps XOR.
    pub(crate) fn column_blocks(
        &self,
        matrix: MatrixId,
        mut visit: impl FnMut(usize, usize, &[u64]),
    ) {
        self.leaves(matrix, |source, target, leaf| {
            leaf.with_columns(|columns| visit(source, target, columns))
        });
    }

    /// Expand into explicit packed columns for small tests and debugging.
    /// Column j is M applied to the j-th input basis vector.
    pub fn expand(&self, matrix: MatrixId) -> Vec<Vec<u64>> {
        let (rows, cols) = self.get(matrix).dimensions();
        let mut out = vec![vec![0; rows.div_ceil(64)]; cols];
        self.column_blocks(matrix, |col, row, columns| {
            for (dst, &bits) in out[col..].iter_mut().zip(columns) {
                xor_into(dst, row, (rows - row).min(64), bits);
            }
        });
        out
    }
}
