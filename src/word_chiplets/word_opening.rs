//! Authenticate a transparent E-linear functional of committed K-valued words.
//!
//! A quadratic sumcheck reduces <weight, words> = target to one WORD MLE,
//! discharged by the existing WHIR commitment. No bit-slice witness or
//! ring-switched claim is created. This is the opening boundary needed after
//! transposing chiplet claims through the secondary layout and universal map;
//! it does not itself certify any chiplet relation.
use crate::{Digest, E, Error, ErrorPath, Result};

const LABEL: &[u8] = b"ZoltraaK.experimental.word-linear-opening.v2";
const MAX_WORDS: usize = 1 << 24;
// The pinned stacked PCS samples this compatibility map even with no rings.
// These are transcript scalars, not bit coordinates or bit-slice openings.
const PCS_RESERVED_MAP_SCALARS: usize = 16;

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, detail)
}

fn parameters(word_count: usize) -> Result<(usize, usize, Digest)> {
    if word_count == 0 || word_count > MAX_WORDS {
        return Err(invalid("word-opening size outside experimental limits"));
    }
    let log_words = word_count.next_power_of_two().ilog2() as usize;
    let stack_log = log_words.max(leanvm_verifier::MIN_STACKED_LOG);
    let lane_words = 1usize << (stack_log - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let lanes = word_count.div_ceil(lane_words);
    Ok((stack_log, lanes, Digest(keccak256::hash(LABEL))))
}

fn public_digest(domain: Digest, weights: &[E], target: E) -> Digest {
    let mut bytes = Vec::with_capacity(56 + 16 * weights.len());
    bytes.extend_from_slice(&domain.0);
    bytes.extend_from_slice(&(weights.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&target.c0.to_le_bytes());
    bytes.extend_from_slice(&target.c1.to_le_bytes());
    for w in weights {
        bytes.extend_from_slice(&w.c0.to_le_bytes());
        bytes.extend_from_slice(&w.c1.to_le_bytes());
    }
    Digest(keccak256::hash(&bytes))
}

/// Bind the caller's program/layout/statement digest and compact word count.
fn session_digest(domain: Digest, public_context: Digest, word_count: usize) -> Digest {
    let mut bytes = Vec::with_capacity(72);
    bytes.extend_from_slice(&domain.0);
    bytes.extend_from_slice(&public_context.0);
    bytes.extend_from_slice(&(word_count as u64).to_le_bytes());
    Digest(keccak256::hash(&bytes))
}

/// Shared transcript whose primary witness commitment precedes chiplet checks.
/// Gamma-independent opcode results must already be in `words`. The caller's
/// public context must bind the program, layouts, counts and public statement.
#[cfg(feature = "prover")]
pub struct WordProverSession {
    word_count: usize,
    log_words: usize,
    stack: Vec<primitives::field::F64>,
    data: pcs::whir::ProverData,
    ood: pcs::stack_open::StackClaim,
    transcript: primitives::transcript::ProverState,
}

/// Diagnostic times for the final word-functional opening. They are excluded
/// from the statement and transcript. PCS-owned stack and codeword destruction
/// happens inside the PCS call and is therefore included in `pcs_opening_ms`.
#[cfg(feature = "prover")]
#[derive(Clone, Debug, serde::Serialize)]
pub struct WordOpeningProfile {
    pub word_count: usize,
    pub product_domain_words: usize,
    pub pcs_written_words: usize,
    pub pcs_domain_words: usize,
    pub sumcheck_rounds: usize,
    /// Actual combined capacities of the two F128 sumcheck tables, retained
    /// until cleanup. This is allocated payload, not total process memory.
    pub sumcheck_table_capacity_bytes: usize,
    pub pcs_basis_kind: &'static str,
    pub pcs_identity_columns: usize,
    pub pcs_input_point_terms: usize,
    /// Public factored PCS geometry, including its OOD point term. These are
    /// derived payload counts, not measured process peak memory.
    pub pcs_point_terms: usize,
    pub pcs_additive_maps: usize,
    pub pcs_additive_groups: usize,
    pub pcs_scalar_basis_terms: usize,
    pub pcs_basis_lane_rows: usize,
    pub pcs_basis_a_payload_bytes: usize,
    pub table_preparation_ms: f64,
    pub product_sumcheck_ms: f64,
    pub claim_preparation_ms: f64,
    pub pcs_opening_ms: f64,
    pub cleanup_ms: f64,
    pub total_ms: f64,
}

#[cfg(feature = "prover")]
impl WordProverSession {
    pub fn new(domain: Digest, public_context: Digest, words: &[u64]) -> Result<Self> {
        use primitives::field::F64;
        use primitives::transcript::ProverState;
        let (log_words, lanes, iv) = parameters(words.len())?;
        let written = lanes << (log_words - leanvm_verifier::INITIAL_FOLDING_FACTOR);
        let mut stack: Vec<F64> =
            tracing::info_span!("Word primary stack collection", word_count = words.len())
                .in_scope(|| {
                    // The public written-lane length already includes the final zero
                    // suffix. Reserving it first avoids amortized growth of a full
                    // collected stack when only a short suffix remains to be added.
                    let mut stack = Vec::with_capacity(written);
                    stack.extend(words.iter().copied().map(F64));
                    stack
                });
        let padding_span = tracing::info_span!(
            "Word stack written-lane padding",
            length_before = stack.len(),
            capacity_before = stack.capacity(),
            written_words = written,
            length_after = tracing::field::Empty,
            capacity_after = tracing::field::Empty
        );
        padding_span.in_scope(|| stack.resize(written, F64::ZERO));
        padding_span.record("length_after", stack.len());
        padding_span.record("capacity_after", stack.capacity());
        let (commitment, data) = tracing::info_span!(
            "Word base PCS commitment",
            written_words = stack.len(),
            stack_capacity = stack.capacity(),
            log_words
        )
        .in_scope(|| pcs::whir::commit(&stack, log_words, 1));
        let mut transcript =
            tracing::info_span!("Word commitment transcript setup").in_scope(|| {
                let mut transcript = ProverState::new(
                    iv.words(),
                    session_digest(domain, public_context, words.len()).words(),
                );
                transcript.add_root(&commitment.root);
                transcript
            });
        let ood = tracing::info_span!("Word initial OOD sample")
            .in_scope(|| pcs::ood::ood_sample(&mut transcript, &stack, log_words));
        Ok(Self {
            word_count: words.len(),
            log_words,
            stack,
            data,
            ood,
            transcript,
        })
    }

    /// Append chiplet IOP stages after the base commitment and its OOD sample.
    pub fn transcript_mut(&mut self) -> &mut primitives::transcript::ProverState {
        &mut self.transcript
    }

    /// Discharge the final functional after chiplet claims have been bound and
    /// freshly batched. The verifier must derive these weights itself from its
    /// authenticated layout, matrix and synchronized chiplet transcript.
    pub fn finish(self, weights: &[E], target: E) -> Result<Vec<u8>> {
        self.finish_profiled(weights, target)
            .map(|(proof, _)| proof)
    }

    /// Authenticate an ordinary point already returned by a staged reduction.
    /// The caller has bound its value in this same transcript.
    pub fn finish_point_profiled(
        mut self,
        point: &[E],
        value: E,
    ) -> Result<(Vec<u8>, WordOpeningProfile)> {
        use primitives::field::F128;
        use std::time::Instant;
        let overall = Instant::now();
        if point.len() != self.word_count.next_power_of_two().ilog2() as usize {
            return Err(invalid("staged PCS point width mismatch"));
        }
        let word_count = self.word_count;
        let pcs_written_words = self.stack.len();
        let stage = Instant::now();
        let point_claim = pcs::stack_open::StackClaim::Point {
            offset: 0,
            low_point: point.iter().map(|x| F128::new(x.c0, x.c1)).collect(),
            value: F128::new(value.c0, value.c1),
        };
        let config = leanvm_verifier::derive_config(self.log_words, 1)
            .map_err(|_| invalid("unsupported staged PCS configuration"))?;
        let lanes = 1usize << config.folds[0];
        let claims = [point_claim, self.ood];
        let ring = pcs::stack_open::RingSwitchOpen {
            offset: 0,
            claims: vec![],
        };
        let claim_preparation_ms = stage.elapsed().as_secs_f64() * 1000.;
        let stage = Instant::now();
        pcs::stack_open::open_batch_mixed_whir_stacked(
            &mut self.transcript,
            self.log_words,
            self.stack,
            self.data,
            &config,
            &claims,
            &ring,
        );
        let pcs_opening_ms = stage.elapsed().as_secs_f64() * 1000.;
        let stage = Instant::now();
        drop(claims);
        drop(ring);
        drop(config);
        let proof = self.transcript.into_proof();
        let cleanup_ms = stage.elapsed().as_secs_f64() * 1000.;
        Ok((
            proof,
            WordOpeningProfile {
                word_count,
                product_domain_words: 0,
                pcs_written_words,
                pcs_domain_words: 1usize << self.log_words,
                sumcheck_rounds: 0,
                sumcheck_table_capacity_bytes: 0,
                pcs_basis_kind: "staged_point",
                pcs_identity_columns: 0,
                pcs_input_point_terms: 2,
                pcs_point_terms: 2,
                pcs_additive_maps: 0,
                pcs_additive_groups: 0,
                pcs_scalar_basis_terms: 2,
                pcs_basis_lane_rows: lanes,
                pcs_basis_a_payload_bytes: 2 * lanes * 16,
                table_preparation_ms: 0.,
                product_sumcheck_ms: 0.,
                claim_preparation_ms,
                pcs_opening_ms,
                cleanup_ms,
                total_ms: overall.elapsed().as_secs_f64() * 1000.,
            },
        ))
    }

    /// Direct factored opening. This protocol has no preliminary full-primary
    /// product sumcheck; the caller must select it in its pre-commitment key.
    pub fn finish_factored_profiled(
        self,
        functional: &super::factored::FactoredPullback,
        target: E,
    ) -> Result<(Vec<u8>, WordOpeningProfile)> {
        self.finish_direct_profiled(functional, None, target)
    }

    /// Select only from public factor geometry and allocation dimensions.
    /// Coefficient values and committed witness words are not inspected.
    pub fn identity_basis_recommended(
        &self,
        functional: &super::factored::FactoredPullback,
    ) -> Result<bool> {
        let geometry = self.factored_geometry(functional)?;
        let lane_words = (1usize << self.log_words) / geometry.lane_rows;
        Ok(geometry.scalar_terms > lane_words + 1)
    }

    fn factored_geometry(
        &self,
        functional: &super::factored::FactoredPullback,
    ) -> Result<pcs::stack_open::FactoredBasisGeometry> {
        let _span = tracing::info_span!("Direct factor geometry").entered();
        use primitives::field::F128;
        functional.validate()?;
        if functional.stack_log != self.log_words {
            return Err(invalid("factored opening stack width mismatch"));
        }
        let config = leanvm_verifier::derive_config(self.log_words, 1)
            .map_err(|_| invalid("unsupported direct PCS configuration"))?;
        let points: Vec<Vec<_>> = functional
            .additive
            .iter()
            .map(|term| term.point.iter().map(|x| F128::new(x.c0, x.c1)).collect())
            .collect();
        Ok(pcs::stack_open::factored_basis_geometry_from_points(
            self.log_words,
            &config,
            functional.points.len(),
            &points.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        ))
    }

    /// The same direct-opening protocol, using a transparent dense coefficient
    /// prefix and identity projections. The reader remains `finish_factored`.
    pub fn finish_identity_profiled(
        self,
        functional: &super::factored::FactoredPullback,
        coefficients: &[E],
        target: E,
    ) -> Result<(Vec<u8>, WordOpeningProfile)> {
        self.finish_direct_profiled(functional, Some(coefficients), target)
    }

    fn finish_direct_profiled(
        mut self,
        functional: &super::factored::FactoredPullback,
        coefficients: Option<&[E]>,
        target: E,
    ) -> Result<(Vec<u8>, WordOpeningProfile)> {
        use primitives::field::F128;
        use std::time::Instant;
        let started = Instant::now();
        let preparation_span = tracing::info_span!("Direct claim preparation").entered();
        let geometry = self.factored_geometry(functional)?;
        if coefficients.is_some_and(|values| values.len() != self.word_count) {
            return Err(invalid("identity coefficient prefix length mismatch"));
        }
        let identity = coefficients.is_some();
        let word_count = self.word_count;
        let pcs_written_words = self.stack.len();
        let points: Vec<_> = if identity {
            vec![]
        } else {
            functional
                .points
                .iter()
                .map(|term| pcs::stack_open::ScaledPointWeight {
                    point: term.point.iter().map(|x| F128::new(x.c0, x.c1)).collect(),
                    scale: F128::new(term.scale.c0, term.scale.c1),
                })
                .collect()
        };
        let additive: Vec<_> = if identity {
            vec![]
        } else {
            functional
                .additive
                .iter()
                .map(|term| pcs::stack_open::AdditivePointWeight {
                    point: term.point.iter().map(|x| F128::new(x.c0, x.c1)).collect(),
                    coordinate_images: term.coordinate_images.map(|x| F128::new(x.c0, x.c1)),
                })
                .collect()
        };
        let config = leanvm_verifier::derive_config(self.log_words, 1)
            .map_err(|_| invalid("unsupported factored PCS configuration"))?;
        let identity_columns = if identity {
            (1usize << self.log_words) / geometry.lane_rows
        } else {
            0
        };
        let dense =
            coefficients.map(|values| values.iter().map(|x| F128::new(x.c0, x.c1)).collect());
        drop(preparation_span);
        let claim_preparation_ms = started.elapsed().as_secs_f64() * 1000.;
        let stage = Instant::now();
        let span = if identity {
            tracing::info_span!("Word identity PCS opening").entered()
        } else {
            tracing::info_span!("Word factored PCS opening").entered()
        };
        if let Some(dense) = dense {
            pcs::stack_open::open_dense_linear_whir_stacked(
                &mut self.transcript,
                self.log_words,
                self.stack,
                self.data,
                &config,
                dense,
                F128::new(target.c0, target.c1),
                &self.ood,
            );
        } else {
            pcs::stack_open::open_factored_whir_stacked(
                &mut self.transcript,
                self.log_words,
                self.stack,
                self.data,
                &config,
                &points,
                &additive,
                F128::new(target.c0, target.c1),
                &self.ood,
            );
        }
        drop(span);
        let pcs_opening_ms = stage.elapsed().as_secs_f64() * 1000.;
        let stage = Instant::now();
        let proof = self.transcript.into_proof();
        drop(config);
        drop(points);
        drop(additive);
        let cleanup_ms = stage.elapsed().as_secs_f64() * 1000.;
        Ok((
            proof,
            WordOpeningProfile {
                word_count,
                product_domain_words: 0,
                pcs_written_words,
                pcs_domain_words: 1usize << self.log_words,
                sumcheck_rounds: 0,
                sumcheck_table_capacity_bytes: 0,
                pcs_basis_kind: if identity { "identity" } else { "factored" },
                pcs_identity_columns: identity_columns,
                pcs_input_point_terms: geometry.point_terms,
                pcs_point_terms: if identity { 1 } else { geometry.point_terms },
                pcs_additive_maps: geometry.input_additive_maps,
                pcs_additive_groups: if identity {
                    0
                } else {
                    geometry.additive_groups
                },
                pcs_scalar_basis_terms: if identity {
                    identity_columns + 1
                } else {
                    geometry.scalar_terms
                },
                pcs_basis_lane_rows: geometry.lane_rows,
                pcs_basis_a_payload_bytes: if identity {
                    (identity_columns + 1) * geometry.lane_rows * 16
                } else {
                    geometry.a_payload_bytes
                },
                table_preparation_ms: 0.,
                product_sumcheck_ms: 0.,
                claim_preparation_ms,
                pcs_opening_ms,
                cleanup_ms,
                total_ms: started.elapsed().as_secs_f64() * 1000.,
            },
        ))
    }

    /// The same proof stream as `finish`, with nonoverlapping diagnostic times.
    /// Table setup and cleanup are separate from the arithmetic sumcheck. The
    /// PCS timer includes its transcript batching and recursive WHIR opening.
    pub fn finish_profiled(
        mut self,
        weights: &[E],
        _target: E,
    ) -> Result<(Vec<u8>, WordOpeningProfile)> {
        use primitives::field::F128;
        use std::time::Instant;
        let overall = Instant::now();
        if weights.len() != self.word_count {
            return Err(invalid("word-opening witness length mismatch"));
        }
        let word_count = self.word_count;
        let pcs_written_words = self.stack.len();
        let pcs_domain_words = 1usize << self.log_words;
        let stage = Instant::now();
        let span = tracing::info_span!("Word sumcheck tables").entered();
        let product_log = self.word_count.next_power_of_two().ilog2() as usize;
        let n = 1usize << product_log;
        let mut a: Vec<F128> = Vec::with_capacity(n);
        a.extend(weights.iter().map(|x| F128::from_limbs([x.c0, x.c1])));
        a.resize(n, F128::ZERO);
        let mut b: Vec<F128> = Vec::with_capacity(n);
        b.extend(
            self.stack[..self.word_count]
                .iter()
                .copied()
                .map(F128::from),
        );
        b.resize(n, F128::ZERO);
        let mut point = Vec::with_capacity(product_log);
        let sumcheck_table_capacity_bytes =
            (a.capacity() + b.capacity()) * std::mem::size_of::<F128>();
        drop(span);
        let table_preparation_ms = stage.elapsed().as_secs_f64() * 1000.;

        let stage = Instant::now();
        let span = tracing::info_span!("Word product sumcheck").entered();
        while a.len() > 1 {
            let message = crate::kernels::sumcheck::product_round(&a, &b);
            self.transcript.add_round_poly(&message, false);
            let r = self.transcript.sample();
            point.push(r);
            for table in [&mut a, &mut b] {
                for i in 0..table.len() / 2 {
                    table[i] = table[2 * i] + r * (table[2 * i] + table[2 * i + 1]);
                }
                table.truncate(table.len() / 2);
            }
        }
        self.transcript.add_scalar(b[0]);
        drop(span);
        let product_sumcheck_ms = stage.elapsed().as_secs_f64() * 1000.;

        let stage = Instant::now();
        let span = tracing::info_span!("Word PCS claim preparation").entered();
        let point_claim = pcs::stack_open::StackClaim::Point {
            offset: 0,
            low_point: point,
            value: b[0],
        };
        let config = leanvm_verifier::derive_config(self.log_words, 1)
            .map_err(|_| invalid("unsupported word PCS configuration"))?;
        let pcs_basis_lane_rows = 1usize << config.folds[0];
        let point_claims = [point_claim, self.ood];
        let ring = pcs::stack_open::RingSwitchOpen {
            offset: 0,
            claims: vec![],
        };
        drop(span);
        let claim_preparation_ms = stage.elapsed().as_secs_f64() * 1000.;

        let stage = Instant::now();
        let span = tracing::info_span!("Word PCS opening").entered();
        pcs::stack_open::open_batch_mixed_whir_stacked(
            &mut self.transcript,
            self.log_words,
            self.stack,
            self.data,
            &config,
            &point_claims,
            &ring,
        );
        drop(span);
        let pcs_opening_ms = stage.elapsed().as_secs_f64() * 1000.;

        let stage = Instant::now();
        let span = tracing::info_span!("Word opening cleanup").entered();
        drop(point_claims);
        drop(ring);
        let proof = self.transcript.into_proof();
        drop(config);
        drop(b);
        drop(a);
        drop(span);
        let cleanup_ms = stage.elapsed().as_secs_f64() * 1000.;
        let total_ms = overall.elapsed().as_secs_f64() * 1000.;
        Ok((
            proof,
            WordOpeningProfile {
                word_count,
                product_domain_words: n,
                pcs_written_words,
                pcs_domain_words,
                sumcheck_rounds: product_log,
                sumcheck_table_capacity_bytes,
                pcs_basis_kind: "point_after_sumcheck",
                pcs_identity_columns: 0,
                pcs_input_point_terms: 2,
                pcs_point_terms: 2,
                pcs_additive_maps: 0,
                pcs_additive_groups: 0,
                pcs_scalar_basis_terms: 2,
                pcs_basis_lane_rows,
                pcs_basis_a_payload_bytes: 2 * pcs_basis_lane_rows * 16,
                table_preparation_ms,
                product_sumcheck_ms,
                claim_preparation_ms,
                pcs_opening_ms,
                cleanup_ms,
                total_ms,
            },
        ))
    }
}

/// Native reader of the same shared transcript. Finishing verifies the final
/// word functional, WHIR authentication and exhaustion of the proof bytes.
pub struct WordVerifierSession<'proof> {
    word_count: usize,
    log_words: usize,
    lanes: usize,
    root: Digest,
    ood: leanvm_verifier::StackClaim<'static>,
    transcript: leanvm_verifier::transcript::Transcript<'proof>,
}

impl<'proof> WordVerifierSession<'proof> {
    pub fn new(
        domain: Digest,
        public_context: Digest,
        word_count: usize,
        proof: &'proof [u8],
    ) -> Option<Self> {
        let (log_words, lanes, iv) = parameters(word_count).ok()?;
        let mut transcript = leanvm_verifier::transcript::Transcript::new(
            proof,
            iv,
            session_digest(domain, public_context, word_count),
            true,
        );
        let root = Digest::from_halves(
            transcript.next_scalar().ok()?,
            transcript.next_scalar().ok()?,
        );
        let ood = leanvm_verifier::read_ood(
            &mut transcript,
            log_words,
            leanvm_verifier::OOD_GRINDING_BITS,
        )
        .ok()?;
        Some(Self {
            word_count,
            log_words,
            lanes,
            root,
            ood,
            transcript,
        })
    }

    pub fn transcript_mut(&mut self) -> &mut leanvm_verifier::transcript::Transcript<'proof> {
        &mut self.transcript
    }

    pub fn finish(self, weights: &[E], target: E) -> bool {
        if weights.len() != self.word_count {
            return false;
        }
        self.finish_functional(
            |point| {
                Some(
                    weights
                        .iter()
                        .enumerate()
                        .map(|(i, &w)| {
                            let eq = point.iter().enumerate().fold(E::ONE, |p, (b, &r)| {
                                p * if i >> b & 1 == 1 { r } else { E::ONE + r }
                            });
                            w * eq
                        })
                        .sum(),
                )
            },
            target,
        )
    }

    /// The verifier evaluates the public coefficient MLE at one short compact
    /// point. Structured matrix/tiling contraction need not materialize weights.
    pub fn finish_functional(self, evaluate: impl FnMut(&[E]) -> Option<E>, target: E) -> bool {
        self.checked_finish(evaluate, target).is_some()
    }

    /// Close one ordinary point from the explicitly staged transport.
    pub fn finish_point(mut self, point: &[E], value: E) -> bool {
        if point.len() != self.word_count.next_power_of_two().ilog2() as usize {
            return false;
        }
        if self
            .transcript
            .grind_check(leanvm_verifier::BATCH_GRINDING_BITS)
            .is_err()
        {
            return false;
        }
        for _ in 0..PCS_RESERVED_MAP_SCALARS {
            self.transcript.sample();
        }
        let evaluation: leanvm_verifier::StackClaim = (
            Box::new(move |x| {
                crate::transcript::eq_eval(point, &x[..point.len()])
                    * crate::transcript::eq_index(&x[point.len()..], 0)
            }),
            value,
        );
        if leanvm_verifier::verify_stacked_opening(
            &mut self.transcript,
            self.root,
            self.log_words,
            self.lanes,
            1,
            &[evaluation, self.ood],
        )
        .is_err()
        {
            return false;
        }
        self.transcript.finish().is_ok()
    }

    /// Reader for the separately keyed direct factored opening. Every term and
    /// target is derived before its fresh OOD batching challenge.
    pub fn finish_factored(
        mut self,
        functional: &super::factored::FactoredPullback,
        target: E,
    ) -> bool {
        if functional.validate().is_err() || functional.stack_log != self.log_words {
            return false;
        }
        if self
            .transcript
            .grind_check(leanvm_verifier::BATCH_GRINDING_BITS)
            .is_err()
        {
            return false;
        }
        let lambda = self.transcript.sample();
        let combined = target + lambda * self.ood.1;
        let basis = |point: &[E]| {
            // verify_whir supplies exactly log_words coordinates.
            functional.evaluate(point).unwrap_or(E::ZERO) + lambda * (self.ood.0)(point)
        };
        if leanvm_verifier::whir::verify_whir(
            &mut self.transcript,
            self.log_words,
            self.lanes,
            1,
            combined,
            self.root,
            &basis,
        )
        .is_err()
        {
            return false;
        }
        self.transcript.finish().is_ok()
    }

    fn checked_finish(
        mut self,
        mut evaluate: impl FnMut(&[E]) -> Option<E>,
        target: E,
    ) -> Option<()> {
        let product_log = self.word_count.next_power_of_two().ilog2() as usize;
        let mut claim = target;
        let mut point = Vec::with_capacity(product_log);
        for _ in 0..product_log {
            let coefficients = self.transcript.sumcheck_round_poly(3, claim, None).ok()?;
            let r = self.transcript.sample();
            claim = crate::transcript::poly_eval(&coefficients, r);
            point.push(r);
        }
        let word_value = self.transcript.next_scalar().ok()?;
        let matrix_value = evaluate(&point)?;
        if claim != matrix_value * word_value {
            return None;
        }
        self.transcript
            .grind_check(leanvm_verifier::BATCH_GRINDING_BITS)
            .ok()?;
        for _ in 0..PCS_RESERVED_MAP_SCALARS {
            self.transcript.sample();
        }
        let evaluation: leanvm_verifier::StackClaim = (
            Box::new(move |x| {
                crate::transcript::eq_eval(&point, &x[..point.len()])
                    * crate::transcript::eq_index(&x[point.len()..], 0)
            }),
            word_value,
        );
        leanvm_verifier::verify_stacked_opening(
            &mut self.transcript,
            self.root,
            self.log_words,
            self.lanes,
            1,
            &[evaluation, self.ood],
        )
        .ok()?;
        self.transcript.finish().ok()?;
        Some(())
    }
}

/// A complete standalone proof of a public linear claim. The shared-session
/// interface above is used when weights arise from earlier chiplet checks.
#[cfg(feature = "prover")]
pub fn prove(domain: Digest, weights: &[E], target: E, words: &[u64]) -> Result<Vec<u8>> {
    if weights.len() != words.len() {
        return Err(invalid("word-opening witness length mismatch"));
    }
    WordProverSession::new(domain, public_digest(domain, weights, target), words)?
        .finish(weights, target)
}

pub fn verify(domain: Digest, weights: &[E], target: E, proof: &[u8]) -> bool {
    let Some(session) = WordVerifierSession::new(
        domain,
        public_digest(domain, weights, target),
        weights.len(),
        proof,
    ) else {
        return false;
    };
    session.finish(weights, target)
}
