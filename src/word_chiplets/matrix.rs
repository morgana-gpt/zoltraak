//! Static affine maps from committed F64 words to chiplet image words.
//!
//! Coefficients use the polynomial basis of K = GF(2^64). The word `1 << j`
//! denotes the coefficient X^j, not the integer 2^j in a prime field.
use crate::{E, Error, ErrorPath, K, Result};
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

    fn validate(&self, witness_words: u32) -> Result<()> {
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
            value ^ (K(term.coefficient) * K(witness[term.column as usize])).0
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
                sum + weight * K(word)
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
        self.validate()?;
        if witness.len() != self.witness_words as usize {
            return Err(invalid("word-matrix witness width mismatch"));
        }
        Ok(self
            .rows
            .iter()
            .map(|row| row.evaluate_validated(witness))
            .collect())
    }

    /// Pull an arbitrary E128-valued image functional back through the F64 map.
    /// No challenge is truncated to F64: <r, M w + b> = <Mᵀr, w> + <r, b>.
    pub fn pullback(&self, row_weights: &[E]) -> Result<MatrixPullback> {
        self.validate()?;
        if row_weights.len() != self.rows.len() {
            return Err(invalid("word-matrix pullback image width mismatch"));
        }
        let mut out = MatrixPullback {
            constant: E::ZERO,
            words: vec![E::ZERO; self.witness_words as usize],
        };
        for (row, &weight) in self.rows.iter().zip(row_weights) {
            out.constant += weight * K(row.constant);
            for term in &row.terms {
                out.words[term.column as usize] += weight * K(term.coefficient);
            }
        }
        Ok(out)
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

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
