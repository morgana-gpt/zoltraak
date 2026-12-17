//! Transcript-dependent extension coefficients with word-valued transport.
//!
//! A public template describes M(γ) = M₀ + Σ γ[j] Mⱼ with F64-affine Mⱼ.
//! Instantiation expands each E128-valued image into two F64 image rows. It
//! never truncates γ, and it does not turn unrelated chiplet images into E128.
//!
//! The caller must sample γ after binding the program, counts and base witness
//! commitment. `ChallengeValues` is only a typed view, not a chronology proof.
//! Opcode results and other γ-independent auxiliary words belong to that base
//! commitment. A γ-dependent permutation accumulator cannot be committed before
//! γ: either a product-tree/GKR reduction binds its uncommitted intermediate
//! layers to the base ports, or a separate commitment binds its auxiliary words
//! after γ but before their checking challenges. Existing product-tree machinery
//! is the preferred route; neither accumulator protocol is implemented here.
use super::matrix::{AffineWord, ComponentMatrix, MatrixPullback, WordTerm, multiply_words};
use crate::{E, Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ChallengeId(pub u16);

/// A borrowed vector of full extension-field transcript challenges.
#[derive(Clone, Copy, Debug)]
pub struct ChallengeValues<'challenge> {
    values: &'challenge [E],
}

impl<'challenge> ChallengeValues<'challenge> {
    /// This does not authenticate where the values came from. The proof driver
    /// must supply the challenges from its own synchronized transcript.
    pub fn new(values: &'challenge [E]) -> Self {
        Self { values }
    }

    pub fn values(&self) -> &[E] {
        self.values
    }
}

/// One F64-affine expression multiplied by a public E128 challenge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChallengeTerm {
    pub challenge: ChallengeId,
    pub expression: AffineWord,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChallengeRow {
    pub base: AffineWord,
    /// Strictly increasing challenge identifiers, with canonical expressions.
    pub terms: Vec<ChallengeTerm>,
}

/// A fixed affine matrix family, included in the program key before γ is sampled.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectionTemplate {
    pub witness_words: u32,
    pub challenge_count: u16,
    pub rows: Vec<ChallengeRow>,
}

/// Each logical extension image is transported by two successive F64 rows:
/// row 2r is its coefficient of 1 and row 2r+1 its coefficient of y in E=K[y].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstantiatedProjection {
    matrix: ComponentMatrix,
    logical_rows: usize,
}

impl ProjectionTemplate {
    pub fn validate(&self) -> Result<()> {
        if self.rows.len() > (u32::MAX / 2) as usize {
            return Err(invalid("paired extension image row count exceeds u32"));
        }
        for row in &self.rows {
            row.base.validate(self.witness_words)?;
            let mut previous = None;
            for term in &row.terms {
                if term.challenge.0 >= self.challenge_count {
                    return Err(invalid(
                        "extension projection challenge index out of bounds",
                    ));
                }
                if previous.is_some_and(|id| id >= term.challenge) {
                    return Err(invalid(
                        "extension projection challenge terms must be canonical",
                    ));
                }
                term.expression.validate(self.witness_words)?;
                previous = Some(term.challenge);
            }
        }
        Ok(())
    }

    pub fn instantiate(&self, challenges: ChallengeValues<'_>) -> Result<InstantiatedProjection> {
        self.validate()?;
        if challenges.values.len() != usize::from(self.challenge_count) {
            return Err(invalid(
                "extension projection challenge vector length mismatch",
            ));
        }
        let mut rows = Vec::with_capacity(2 * self.rows.len());
        for row in &self.rows {
            let mut constants = [row.base.constant, 0];
            let mut terms = [row.base.terms.clone(), Vec::new()];
            for term in &row.terms {
                let gamma = challenges.values[usize::from(term.challenge.0)];
                for (limb, scalar) in [gamma.c0, gamma.c1].into_iter().enumerate() {
                    constants[limb] ^= multiply_words(scalar, term.expression.constant);
                    terms[limb].extend(term.expression.terms.iter().map(|term| WordTerm {
                        column: term.column,
                        coefficient: multiply_words(scalar, term.coefficient),
                    }));
                }
            }
            for (constant, terms) in constants.into_iter().zip(terms) {
                rows.push(AffineWord::new(constant, terms));
            }
        }
        Ok(InstantiatedProjection {
            matrix: ComponentMatrix {
                witness_words: self.witness_words,
                rows,
            },
            logical_rows: self.rows.len(),
        })
    }
}

impl InstantiatedProjection {
    pub fn matrix(&self) -> &ComponentMatrix {
        &self.matrix
    }

    pub fn into_matrix(self) -> ComponentMatrix {
        self.matrix
    }

    pub fn logical_rows(&self) -> usize {
        self.logical_rows
    }

    /// For logical image v=lo+y·hi, λv uses port weights (λ, λy).
    /// Arbitrary paired-port weights can instead use matrix().pullback directly.
    pub fn expand_logical_weights(&self, weights: &[E]) -> Result<Vec<E>> {
        if weights.len() != self.logical_rows {
            return Err(invalid("logical extension projection claim width mismatch"));
        }
        let y = E::new(0, 1);
        Ok(weights
            .iter()
            .flat_map(|&weight| [weight, weight * y])
            .collect())
    }

    pub fn pullback_logical(&self, weights: &[E]) -> Result<MatrixPullback> {
        self.matrix.pullback(&self.expand_logical_weights(weights)?)
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::K;

    #[test]
    fn extension_projection_transport_and_adjoint_retain_both_challenge_limbs() {
        let template = ProjectionTemplate {
            witness_words: 3,
            challenge_count: 2,
            rows: vec![
                ChallengeRow {
                    base: AffineWord::new(
                        0x1234,
                        [WordTerm {
                            column: 0,
                            coefficient: 3,
                        }],
                    ),
                    terms: vec![
                        ChallengeTerm {
                            challenge: ChallengeId(0),
                            expression: AffineWord::column(1),
                        },
                        ChallengeTerm {
                            challenge: ChallengeId(1),
                            expression: AffineWord::new(
                                7,
                                [WordTerm {
                                    column: 2,
                                    coefficient: 1 << 63,
                                }],
                            ),
                        },
                    ],
                },
                ChallengeRow {
                    base: AffineWord::column(2),
                    terms: vec![ChallengeTerm {
                        challenge: ChallengeId(0),
                        expression: AffineWord::new(
                            1,
                            [WordTerm {
                                column: 0,
                                coefficient: 0xabcdef0123456789,
                            }],
                        ),
                    }],
                },
            ],
        };
        let witness = [0x123456789abcdef0, u64::MAX, 0x765432109abcdef0];
        let gammas = [E::new(41, 43), E::new(47, 53)];
        let projection = template.instantiate(ChallengeValues::new(&gammas)).unwrap();
        let images = projection.matrix().apply(&witness).unwrap();
        let direct: Vec<_> = template
            .rows
            .iter()
            .map(|row| {
                row.terms.iter().fold(
                    E::from(K(row.base.evaluate_validated(&witness))),
                    |sum, term| {
                        sum + gammas[usize::from(term.challenge.0)]
                            * K(term.expression.evaluate_validated(&witness))
                    },
                )
            })
            .collect();
        assert_eq!(
            direct,
            images
                .chunks_exact(2)
                .map(|pair| E::new(pair[0], pair[1]))
                .collect::<Vec<_>>()
        );
        assert!(images.chunks_exact(2).all(|pair| pair[1] != 0));
        let weights = [E::new(59, 61), E::new(67, 71)];
        let claim = weights
            .iter()
            .zip(&direct)
            .fold(E::ZERO, |sum, (&weight, &value)| sum + weight * value);
        assert_eq!(
            claim,
            projection
                .pullback_logical(&weights)
                .unwrap()
                .evaluate(&witness)
                .unwrap()
        );
        // Dropping the high limb of γ changes the claimed image relation.
        let truncated = gammas.map(|g| E::new(g.c0, 0));
        let wrong = template
            .instantiate(ChallengeValues::new(&truncated))
            .unwrap();
        assert_ne!(
            claim,
            wrong
                .pullback_logical(&weights)
                .unwrap()
                .evaluate(&witness)
                .unwrap()
        );
    }

    #[test]
    fn projection_template_and_challenge_shape_are_checked() {
        let mut template = ProjectionTemplate {
            witness_words: 1,
            challenge_count: 1,
            rows: vec![ChallengeRow {
                base: AffineWord::default(),
                terms: vec![ChallengeTerm {
                    challenge: ChallengeId(0),
                    expression: AffineWord::column(0),
                }],
            }],
        };
        assert!(template.instantiate(ChallengeValues::new(&[])).is_err());
        template.rows[0].terms[0].challenge = ChallengeId(1);
        assert!(template.validate().is_err());
        template.rows[0].terms[0].challenge = ChallengeId(0);
        let duplicate = template.rows[0].terms[0].clone();
        template.rows[0].terms.push(duplicate);
        assert!(template.validate().is_err());
    }
}
