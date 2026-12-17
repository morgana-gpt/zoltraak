//! Static affine maps from committed F64 words to chiplet image words.
//!
//! Coefficients use the polynomial basis of K = GF(2^64). The word `1 << j`
//! denotes the coefficient X^j, not the integer 2^j in a prime field.
use crate::{E, Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One nonzero coefficient of a component-local word column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WordTerm {
    pub column: u32,
    pub coefficient: u64,
}

/// The affine expression constant + Σ coefficient[column] · witness[column].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AffineWord {
    pub constant: u64,
    /// Strictly increasing columns and nonzero coefficients are canonical.
    pub terms: Vec<WordTerm>,
}

impl AffineWord {
    /// Combine repeated columns in F64; a coefficient that cancels is removed.
    pub fn new(constant: u64, terms: impl IntoIterator<Item = WordTerm>) -> Self {
        let mut combined = BTreeMap::<u32, u64>::new();
        for term in terms {
            *combined.entry(term.column).or_default() ^= term.coefficient;
        }
        Self {
            constant,
            terms: combined
                .into_iter()
                .filter_map(|(column, coefficient)| {
                    (coefficient != 0).then_some(WordTerm {
                        column,
                        coefficient,
                    })
                })
                .collect(),
        }
    }

    pub fn column(column: u32) -> Self {
        Self {
            constant: 0,
            terms: vec![WordTerm {
                column,
                coefficient: 1,
            }],
        }
    }

    pub(super) fn validate(&self, witness_words: u32) -> Result<()> {
        let mut previous = None;
        for term in &self.terms {
            if term.column >= witness_words {
                return Err(invalid("word-matrix column exceeds the committed frame"));
            }
            if term.coefficient == 0 || previous.is_some_and(|column| column >= term.column) {
                return Err(invalid("word-matrix terms must be canonical"));
            }
            previous = Some(term.column);
        }
        Ok(())
    }

    pub(super) fn evaluate_validated(&self, witness: &[u64]) -> u64 {
        self.terms.iter().fold(self.constant, |value, term| {
            value ^ multiply_words(term.coefficient, witness[term.column as usize])
        })
    }
}

/// The component-local part of the public, universal word-affine matrix.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentMatrix {
    pub witness_words: u32,
    pub rows: Vec<AffineWord>,
}

/// An extension-field functional on the primary witness and its affine term.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatrixPullback {
    pub constant: E,
    pub words: Vec<E>,
}

/// An immutable, validated matrix view. Preparation checks the public key once;
/// applications and bulk adjoints then check only their input dimensions.
/// No second copy of the sparse key or witness is stored in this descriptor.
#[derive(Clone, Copy, Debug)]
pub struct PreparedMatrix<'matrix> {
    matrix: &'matrix ComponentMatrix,
}

impl MatrixPullback {
    pub fn evaluate(&self, witness: &[u64]) -> Result<E> {
        if witness.len() != self.words.len() {
            return Err(invalid("matrix pullback witness width mismatch"));
        }
        Ok(self
            .words
            .iter()
            .zip(witness)
            .fold(self.constant, |sum, (&weight, &word)| {
                sum + multiply_extension_word(weight, word)
            }))
    }
}

impl ComponentMatrix {
    pub fn validate(&self) -> Result<()> {
        if self.rows.len() > u32::MAX as usize {
            return Err(invalid("word-matrix image row count exceeds u32"));
        }
        for row in &self.rows {
            row.validate(self.witness_words)?;
        }
        Ok(())
    }

    /// Evaluate in F64 without creating any bit-coordinate tables.
    pub fn apply(&self, witness: &[u64]) -> Result<Vec<u64>> {
        self.prepare()?.apply(witness)
    }

    pub fn prepare(&self) -> Result<PreparedMatrix<'_>> {
        self.validate()?;
        Ok(PreparedMatrix { matrix: self })
    }

    /// Pull an arbitrary E128-valued image functional back through the F64 map.
    /// No challenge is truncated to F64: <r, M w + b> = <Mᵀr, w> + <r, b>.
    pub fn pullback(&self, row_weights: &[E]) -> Result<MatrixPullback> {
        self.prepare()?.pullback(row_weights)
    }
}

impl PreparedMatrix<'_> {
    pub fn apply(&self, witness: &[u64]) -> Result<Vec<u64>> {
        if witness.len() != self.matrix.witness_words as usize {
            return Err(invalid("word-matrix witness width mismatch"));
        }
        Ok(self
            .matrix
            .rows
            .iter()
            .map(|row| row.evaluate_validated(witness))
            .collect())
    }

    pub fn pullback(&self, row_weights: &[E]) -> Result<MatrixPullback> {
        if row_weights.len() != self.matrix.rows.len() {
            return Err(invalid("word-matrix pullback image width mismatch"));
        }
        let mut out = MatrixPullback {
            constant: E::ZERO,
            words: vec![E::ZERO; self.matrix.witness_words as usize],
        };
        for (row, &weight) in self.matrix.rows.iter().zip(row_weights) {
            out.constant += multiply_extension_word(weight, row.constant);
            for term in &row.terms {
                out.words[term.column as usize] +=
                    multiply_extension_word(weight, term.coefficient);
            }
        }
        Ok(out)
    }

    /// Transpose a row-major image functional over all component visits at once.
    /// The returned primary coefficients use [visit][word] order.
    pub fn pullback_instances<W: AsRef<[E]> + Sync>(
        &self,
        row_weights: &[W],
        instances: usize,
    ) -> Result<MatrixPullback> {
        let width = self.matrix.witness_words as usize;
        let size = width
            .checked_mul(instances)
            .ok_or_else(|| invalid("bulk word adjoint size overflow"))?;
        let mut words = vec![E::ZERO; size];
        let constant = self.pullback_instances_into(row_weights, instances, &mut words)?;
        Ok(MatrixPullback { constant, words })
    }

    /// The same adjoint written directly into the caller's compact primary
    /// buffer. The destination is overwritten only after all shape checks pass.
    pub fn pullback_instances_into<W: AsRef<[E]> + Sync>(
        &self,
        row_weights: &[W],
        instances: usize,
        destination: &mut [E],
    ) -> Result<E> {
        let width = self.matrix.witness_words as usize;
        if row_weights.len() != self.matrix.rows.len()
            || row_weights
                .iter()
                .any(|row| row.as_ref().len() != instances)
            || width.checked_mul(instances) != Some(destination.len())
        {
            return Err(invalid("bulk word adjoint dimensions disagree"));
        }
        destination.fill(E::ZERO);
        if width != 0 && instances != 0 {
            // Keep the instance-major accumulator in cache while each sparse
            // row's SoA weights stream through it. No per-instance allocation.
            let bytes_per_instance = width.saturating_mul(std::mem::size_of::<E>());
            let block_instances = (65536 / bytes_per_instance).clamp(1, 256);
            let block_words = width
                .checked_mul(block_instances)
                .ok_or_else(|| invalid("bulk word adjoint block overflow"))?;
            let apply_block = |block: usize, out: &mut [E]| {
                let first = block * block_instances;
                let count = out.len() / width;
                for (row, weights) in self.matrix.rows.iter().zip(row_weights) {
                    let weights = &weights.as_ref()[first..first + count];
                    for term in &row.terms {
                        for (instance, &weight) in weights.iter().enumerate() {
                            out[instance * width + term.column as usize] +=
                                multiply_extension_word(weight, term.coefficient);
                        }
                    }
                }
            };
            #[cfg(feature = "prover")]
            parallel::chunks_mut(destination, block_words, apply_block);
            #[cfg(not(feature = "prover"))]
            for (block, out) in destination.chunks_mut(block_words).enumerate() {
                apply_block(block, out);
            }
        }
        // A constant coefficient is shared by all visits. Add its row weights
        // first, then do a single K-scalar multiplication per constant row.
        let constant = self
            .matrix
            .rows
            .iter()
            .zip(row_weights)
            .filter(|(row, _)| row.constant != 0)
            .map(|(row, weights)| {
                multiply_extension_word(weights.as_ref().iter().copied().sum(), row.constant)
            })
            .sum();
        Ok(constant)
    }
}

/// Use the prover's machine-word field kernels on hot affine-map paths.
#[inline]
pub(super) fn multiply_words(left: u64, right: u64) -> u64 {
    match left {
        0 => 0,
        1 => right,
        _ => {
            #[cfg(feature = "prover")]
            {
                use primitives::field::F64;
                (F64(left) * F64(right)).0
            }
            #[cfg(not(feature = "prover"))]
            {
                (crate::K(left) * crate::K(right)).0
            }
        }
    }
}

#[inline]
pub(super) fn multiply_extension_word(value: E, word: u64) -> E {
    match word {
        0 => E::ZERO,
        1 => value,
        _ => {
            #[cfg(feature = "prover")]
            {
                use primitives::field::{F64, F128};
                let value = F128::new(value.c0, value.c1).mul_base(F64(word));
                E::new(value.c0, value.c1)
            }
            #[cfg(not(feature = "prover"))]
            {
                value * crate::K(word)
            }
        }
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::new(
        ErrorPath::Description,
        crate::ErrorType::MustNotHappen,
        detail,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::K;

    #[test]
    fn field_affine_adjoint_preserves_extension_challenges() {
        // The high polynomial-basis coefficient exercises field reduction,
        // while E128 weights exercise both extension limbs.
        let matrix = ComponentMatrix {
            witness_words: 3,
            rows: vec![
                AffineWord::new(
                    7,
                    [
                        WordTerm {
                            column: 0,
                            coefficient: 1 << 63,
                        },
                        WordTerm {
                            column: 1,
                            coefficient: 3,
                        },
                    ],
                ),
                AffineWord::new(
                    11,
                    [WordTerm {
                        column: 2,
                        coefficient: 0xfedcba9876543210,
                    }],
                ),
                AffineWord::new(19, []),
            ],
        };
        let witness = [0xabcdef0123456789, 0x765432109abcdef0, u64::MAX];
        let weights = [E::new(31, 37), E::new(41, 43), E::new(47, 53)];
        let images = matrix.apply(&witness).unwrap();
        let image_claim = weights
            .iter()
            .zip(images)
            .fold(E::ZERO, |sum, (&w, v)| sum + w * K(v));
        assert_eq!(
            image_claim,
            matrix
                .pullback(&weights)
                .unwrap()
                .evaluate(&witness)
                .unwrap()
        );
        assert_ne!(image_claim.c1, 0);
        let mut altered = witness;
        altered[2] ^= 1;
        assert_ne!(
            image_claim,
            matrix
                .pullback(&weights)
                .unwrap()
                .evaluate(&altered)
                .unwrap()
        );
    }

    #[test]
    fn bulk_adjoint_matches_image_functional_across_cache_blocks() {
        let matrix = ComponentMatrix {
            witness_words: 5,
            rows: vec![
                AffineWord::new(
                    17,
                    [
                        WordTerm {
                            column: 0,
                            coefficient: 1,
                        },
                        WordTerm {
                            column: 4,
                            coefficient: 1 << 63,
                        },
                    ],
                ),
                AffineWord::new(
                    19,
                    [
                        WordTerm {
                            column: 0,
                            coefficient: 7,
                        },
                        WordTerm {
                            column: 2,
                            coefficient: 0xabcdef0123456789,
                        },
                    ],
                ),
                AffineWord::new(23, []),
            ],
        };
        let prepared = matrix.prepare().unwrap();
        for instances in [0, 1, 257, 513] {
            let witness: Vec<_> = (0..5 * instances)
                .map(|i| (i as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15))
                .collect();
            let row_weights: Vec<Vec<E>> = (0..3)
                .map(|row| {
                    (0..instances)
                        .map(|i| E::new((i + 1 + row * 7) as u64, (i + 3 + row * 11) as u64))
                        .collect()
                })
                .collect();
            let mut expected = E::ZERO;
            for (instance, frame) in witness.chunks_exact(5).enumerate() {
                for (row, image) in prepared.apply(frame).unwrap().into_iter().enumerate() {
                    expected += row_weights[row][instance] * K(image);
                }
            }
            let bulk = prepared
                .pullback_instances(&row_weights, instances)
                .unwrap();
            assert_eq!(bulk.evaluate(&witness).unwrap(), expected);
            let slices: Vec<&[E]> = row_weights.iter().map(Vec::as_slice).collect();
            let mut destination = vec![E::ONE; witness.len()];
            let constant = prepared
                .pullback_instances_into(&slices, instances, &mut destination)
                .unwrap();
            assert_eq!(constant, bulk.constant);
            assert_eq!(destination, bulk.words);
        }
        let constant_only = ComponentMatrix {
            witness_words: 0,
            rows: vec![AffineWord::new(31, [])],
        };
        let values = [vec![E::new(1, 2), E::new(3, 4), E::new(5, 6)]];
        let claim = constant_only
            .prepare()
            .unwrap()
            .pullback_instances(&values, 3)
            .unwrap();
        assert!(claim.words.is_empty());
        assert_eq!(claim.constant, values[0].iter().copied().sum::<E>() * K(31));
    }

    #[test]
    fn canonicalization_is_field_addition_and_invalid_columns_reject() {
        let row = AffineWord::new(
            0,
            [
                WordTerm {
                    column: 2,
                    coefficient: 7,
                },
                WordTerm {
                    column: 0,
                    coefficient: 1,
                },
                WordTerm {
                    column: 2,
                    coefficient: 7,
                },
            ],
        );
        assert_eq!(row, AffineWord::column(0));
        assert!(
            ComponentMatrix {
                witness_words: 1,
                rows: vec![AffineWord::column(1)]
            }
            .validate()
            .is_err()
        );
        assert!(
            ComponentMatrix {
                witness_words: 1,
                rows: vec![AffineWord {
                    constant: 0,
                    terms: vec![WordTerm {
                        column: 0,
                        coefficient: 0
                    }],
                }]
            }
            .validate()
            .is_err()
        );
    }
}
