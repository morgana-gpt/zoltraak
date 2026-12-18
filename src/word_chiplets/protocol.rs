//! Word-first arithmetic execution with public dyadic tilings.
//!
//! The witness is committed before chiplet challenges. Freshly batched word
//! functionals pass through both public tilings and the F64 matrix. Verification
//! contracts their structured coefficients without enumerating execution visits.
use super::{
    add64, and64, code_byte,
    dyadic::{DyadicChipletShape, WordLayout},
    factored::ImageTerm,
    functional::Rank1Term,
    keccak, keccak_be, mask64, narrow21,
    permutation::{PermutationLeafClaims, PermutationPlan, Side},
    raw_gkr, rs64_field,
    tiling::*,
    word_opening::*,
};
use crate::{Digest, Error, ErrorPath, Result, E};
#[path = "repeated_adjoint.rs"]
mod repeated_adjoint;
#[path = "repeated_transport.rs"]
mod repeated_transport;
use repeated_adjoint::{RepeatedAdjointProfile, RepeatedRouting};
use repeated_transport::TransportLayout;

pub const FIELD_MUL: ChipletId = ChipletId(0);
pub const BIT_AND: ChipletId = ChipletId(1);
pub const ADD_CARRY: ChipletId = ChipletId(2);
pub const NARROW_MUL21: ChipletId = ChipletId(11);
pub const MASK_LOW_PREFIX: ChipletId = ChipletId(12);
pub const MASK_LEFT_RETAINED: ChipletId = ChipletId(13);
pub const CODE_BYTE: ChipletId = ChipletId(16);
pub const KECCAK_F: ChipletId = keccak::ID;
pub const KECCAK_F_BE: ChipletId = keccak_be::ID;
fn mask_mode(id: ChipletId) -> Option<mask64::MaskMode> {
    match id {
        MASK_LOW_PREFIX => Some(mask64::MaskMode::LowPrefix),
        MASK_LEFT_RETAINED => Some(mask64::MaskMode::LeftRetained),
        _ => None,
    }
}

const DOMAIN: &[u8] = b"ZoltraaK.experimental.word-chiplets.dyadic.v4";
const REPEATED_DOMAIN: &[u8] = b"ZoltraaK.experimental.word-chiplets.repeated-blocks.v1";

/// Public component maps and authenticated visit counts. Additional families,
/// execution/resource ports and the EVM admission layer remain separate work.
pub struct WordProgram {
    components: Vec<ComponentImages>,
    counts: Vec<u32>,
    registry: Registry,
    context: Digest,
    word_count: usize,
    permutation: Option<PermutationPlan>,
    factored_opening: bool,
    staged_opening: bool,
    staged_native_bypass: bool,
    fused_frontier_secondary: bool,
    repeated_blocks: bool,
}

/// Diagnostic wall times and word counts; none of these enter the transcript.
#[cfg(feature = "prover")]
#[derive(Debug, serde::Serialize)]
pub struct ProvingProfile {
    pub primary_words: usize,
    pub live_image_words: usize,
    pub padded_image_words: usize,
    pub layout_compile_ms: f64,
    pub pack_ms: f64,
    pub matrix_and_secondary_tiling_ms: f64,
    pub commitment_and_ood_ms: f64,
    pub permutation_preparation_ms: f64,
    pub permutation_argument_ms: f64,
    pub families: Vec<FamilyProfile>,
    pub batching_and_transpose_ms: f64,
    pub sumcheck_and_pcs_opening_ms: f64,
    pub opening: WordOpeningProfile,
    pub staged: Option<super::staged::StagedProfile>,
    pub repeated_adjoint: Option<RepeatedAdjointProfile>,
    pub total_ms: f64,
}

#[cfg(feature = "prover")]
#[derive(Debug, serde::Serialize)]
pub struct FamilyProfile {
    pub chiplet: ChipletId,
    pub live_invocations: usize,
    pub prove_ms: f64,
}

enum FamilyClaim {
    Empty(ChipletId),
    Field(rs64_field::WordClaim),
    And(and64::AndWordClaims),
    Add(ChipletId, add64::AddWordClaims),
    Narrow(narrow21::NarrowWordClaims),
    Mask(ChipletId, mask64::MaskWordClaims),
    Raw(ChipletId, raw_gkr::RawWordClaims),
    Permutation(PermutationLeafClaims, Side),
    Keccak(keccak::KeccakWordClaims),
    KeccakBE(keccak_be::KeccakWordClaims),
}

impl FamilyClaim {
    fn image_terms(&self, batch: E) -> Vec<ImageTerm> {
        if let Self::Keccak(claim) = self {
            return claim.scaled_terms(batch);
        }
        if let Self::KeccakBE(claim) = self {
            return claim.scaled_terms(batch);
        }
        let (chiplet, ports): (ChipletId, &[super::bit_bridge::WordFunctional]) = match self {
            Self::And(claim) => (BIT_AND, &claim.ports),
            Self::Add(id, claim) => (*id, &claim.ports),
            Self::Narrow(claim) => (NARROW_MUL21, &claim.ports),
            Self::Mask(id, claim) => (*id, &claim.ports),
            Self::Raw(id, claim) => (*id, &claim.ports),
            _ => {
                return self
                    .terms(batch)
                    .into_iter()
                    .map(ImageTerm::Point)
                    .collect();
            }
        };
        ports
            .iter()
            .enumerate()
            .map(|(port, functional)| ImageTerm::Additive {
                chiplet,
                port: port as u16,
                scale: batch,
                functional: functional.clone(),
            })
            .collect()
    }

    fn target(&self) -> E {
        match self {
            Self::Empty(_) => E::ZERO,
            Self::Field(c) => c.value,
            Self::And(c) => c.target,
            Self::Add(_, c) => c.target,
            Self::Narrow(c) => c.target,
            Self::Mask(_, c) => c.target,
            Self::Raw(_, c) => c.target,
            Self::Permutation(c, side) => c.target(*side),
            Self::Keccak(c) => c.target,
            Self::KeccakBE(c) => c.target,
        }
    }

    fn terms(&self, batch: E) -> Vec<Rank1Term> {
        match self {
            Self::Empty(_) => vec![],
            Self::Field(claim) => (0..3)
                .map(|port| Rank1Term {
                    chiplet: FIELD_MUL,
                    port: port as u16,
                    scale: mul(claim.port_weights[port], batch),
                    point: claim.point.clone(),
                })
                .collect(),
            Self::And(claim) => bit_terms(BIT_AND, &claim.ports, batch),
            Self::Add(id, claim) => bit_terms(*id, &claim.ports, batch),
            Self::Narrow(claim) => bit_terms(NARROW_MUL21, &claim.ports, batch),
            Self::Mask(id, claim) => bit_terms(*id, &claim.ports, batch),
            Self::Raw(id, claim) => bit_terms(*id, &claim.ports, batch),
            Self::Permutation(claim, side) => claim.terms(*side, batch),
            Self::Keccak(claim) => claim.rank1_terms(batch),
            Self::KeccakBE(claim) => claim.rank1_terms(batch),
        }
    }

    fn dense(&self, shape: &DyadicChipletShape, batch: E) -> Result<DenseWeights> {
        let mut ports = match self {
            Self::Empty(id) => {
                if *id != shape.signature.id {
                    return Err(invalid("empty chiplet claim identifier mismatch"));
                }
                vec![vec![E::ZERO; shape.padded_instances]; usize::from(shape.signature.ports)]
            }
            Self::Field(claim) => claim.all_weights(shape.padded_instances)?.into(),
            Self::And(claim) => claim
                .ports
                .iter()
                .map(|functional| {
                    functional
                        .weights_prefix(shape.padded_instances)
                        .map_err(|_| invalid("AND word-functional shape mismatch"))
                })
                .collect::<Result<_>>()?,
            Self::Add(_, claim) => claim
                .ports
                .iter()
                .map(|functional| {
                    functional
                        .weights_prefix(shape.padded_instances)
                        .map_err(|_| invalid("addition word-functional shape mismatch"))
                })
                .collect::<Result<_>>()?,
            Self::Narrow(claim) => functional_weights(&claim.ports, shape.padded_instances)?,
            Self::Mask(_, claim) => functional_weights(&claim.ports, shape.padded_instances)?,
            Self::Raw(_, claim) => functional_weights(&claim.ports, shape.padded_instances)?,
            Self::Keccak(claim) => claim.dense_weights(shape.padded_instances)?,
            Self::KeccakBE(claim) => claim.dense_weights(shape.padded_instances)?,
            Self::Permutation(claim, side) => claim
                .terms(*side, E::ONE)
                .iter()
                .map(|term| term.weights_prefix(shape.padded_instances))
                .collect::<Result<_>>()?,
        };
        for value in ports.iter_mut().flatten() {
            *value = mul(*value, batch);
        }
        Ok(DenseWeights {
            id: shape.signature.id,
            ports,
        })
    }
}

struct StagedInputs {
    frontier: Vec<ImageTerm>,
    frontier_target: E,
    native: Vec<Rank1Term>,
    native_target: E,
}
fn staged_inputs(claims: &[FamilyClaim], batches: &[E], bypass_native: bool) -> StagedInputs {
    let mut out = StagedInputs {
        frontier: vec![],
        frontier_target: E::ZERO,
        native: vec![],
        native_target: E::ZERO,
    };
    for (claim, &batch) in claims.iter().zip(batches) {
        let terms = claim.image_terms(batch);
        let whole_target = mul(claim.target(), batch);
        if bypass_native && terms.iter().all(|term| matches!(term, ImageTerm::Point(_))) {
            out.native_target += whole_target;
            out.native.extend(terms.into_iter().map(|term| match term {
                ImageTerm::Point(term) => term,
                ImageTerm::Additive { .. } => unreachable!("all-ordinary local claim"),
            }));
        } else {
            out.frontier_target += whole_target;
            out.frontier.extend(terms);
        }
    }
    out
}

impl WordProgram {
    pub fn new(components: Vec<ComponentImages>, counts: Vec<u32>) -> Result<Self> {
        Self::build(components, counts, None)
    }

    /// Attach mandatory bus matching. The key binds static tuple templates,
    /// schemas and public boundaries before W and extension-field challenges.
    pub fn new_with_permutation(
        components: Vec<ComponentImages>,
        counts: Vec<u32>,
        plan: PermutationPlan,
    ) -> Result<Self> {
        plan.validate_sources(&components, &counts)?;
        Self::build(components, counts, Some(plan))
    }

    fn build(
        components: Vec<ComponentImages>,
        counts: Vec<u32>,
        permutation: Option<PermutationPlan>,
    ) -> Result<Self> {
        let mut signatures = vec![
            Signature {
                id: FIELD_MUL,
                ports: 3,
            },
            Signature {
                id: BIT_AND,
                ports: 3,
            },
        ];
        signatures.push(Signature {
            id: ADD_CARRY,
            ports: 5,
        });
        signatures.extend([
            Signature {
                id: NARROW_MUL21,
                ports: 3,
            },
            Signature {
                id: MASK_LOW_PREFIX,
                ports: 2,
            },
            Signature {
                id: MASK_LEFT_RETAINED,
                ports: 2,
            },
            Signature {
                id: CODE_BYTE,
                ports: 6,
            },
        ]);
        // Keep the old registry and key for sources without Keccak.
        let has_keccak = components.iter().any(|component| {
            component
                .invocations
                .iter()
                .any(|invocation| invocation.chiplet == KECCAK_F)
        });
        if has_keccak {
            signatures.push(Signature {
                id: KECCAK_F,
                ports: keccak::PORTS as u16,
            });
        }
        // A BE source reserves its distinct arithmetic identifier even at
        // zero visits. Programs without BE keep their original registry/key.
        let has_keccak_be = components.iter().any(|component| {
            component
                .invocations
                .iter()
                .any(|invocation| invocation.chiplet == KECCAK_F_BE)
        });
        if has_keccak_be {
            signatures.push(Signature {
                id: KECCAK_F_BE,
                ports: keccak_be::PORTS as u16,
            });
        }
        if let Some(plan) = &permutation {
            signatures.extend(plan.signatures());
        }
        let registry = Registry::new(signatures)?;
        let layout = WordLayout::compile(&registry, &components, &counts)?;
        if layout
            .shapes()
            .iter()
            .any(|s| s.live_instances > rs64_field::MAX_INSTANCES)
        {
            return Err(invalid("secondary chiplet size exceeds experimental limit"));
        }
        if has_keccak
            && layout.shapes().iter().any(|shape| {
                shape.signature.id == KECCAK_F && shape.live_instances > keccak::MAX_INSTANCES
            })
        {
            return Err(invalid(
                "Keccak local batch exceeds experimental cache limit",
            ));
        }
        if has_keccak_be
            && layout.shapes().iter().any(|shape| {
                shape.signature.id == KECCAK_F_BE && shape.live_instances > keccak_be::MAX_INSTANCES
            })
        {
            return Err(invalid(
                "BE Keccak local batch exceeds experimental cache limit",
            ));
        }
        let word_count = layout.primary().word_count().max(1);
        if word_count > 1 << 24 {
            return Err(invalid("word-primary layout exceeds experimental limit"));
        }
        let static_context = Digest(keccak256::hash(&serde_json::to_vec(&(
            DOMAIN,
            &components,
            &counts,
        ))?));
        let context = if let Some(plan) = &permutation {
            let mut context = b"ZoltraaK.word-with-permutation.v1".to_vec();
            context.extend_from_slice(&static_context.0);
            context.extend_from_slice(&plan.context_digest().0);
            Digest(keccak256::hash(&context))
        } else {
            static_context
        };
        Ok(Self {
            components,
            counts,
            registry,
            context,
            word_count,
            permutation,
            factored_opening: false,
            staged_opening: false,
            staged_native_bypass: false,
            fused_frontier_secondary: false,
            repeated_blocks: false,
        })
    }

    /// Select the direct factored PCS boundary in the program key before the
    /// primary commitment. Default constructors keep the baseline format.
    /// A verifier never falls back between these two opening protocols.
    pub fn with_factored_opening(mut self) -> Self {
        if !self.factored_opening {
            let mut bytes = b"ZoltraaK.word-chiplets.factored-opening.v1".to_vec();
            bytes.extend_from_slice(&self.context.0);
            self.context = Digest(keccak256::hash(&bytes));
            self.factored_opening = true;
        }
        self
    }

    /// Tight frame-major records and direct repeated affine blocks. The local
    /// chiplet protocols and word-session closing remain unchanged. Initial
    /// baseline construction still performs its historical key admission;
    /// this mode's proving/verification paths construct no dyadic layouts.
    pub fn with_repeated_blocks(mut self) -> Result<Self> {
        if self.factored_opening
            || self.staged_opening
            || self.staged_native_bypass
            || self.fused_frontier_secondary
        {
            return Err(invalid(
                "repeated blocks cannot be combined with another transport selector",
            ));
        }
        if !self.repeated_blocks {
            let mut context = REPEATED_DOMAIN.to_vec();
            context.extend_from_slice(&self.context.0);
            self.context = Digest(keccak256::hash(&context));
            self.repeated_blocks = true;
        }
        Ok(self)
    }
    fn validate_transport(&self) -> Result<()> {
        if self.repeated_blocks
            && (self.factored_opening
                || self.staged_opening
                || self.staged_native_bypass
                || self.fused_frontier_secondary)
        {
            return Err(invalid("incompatible repeated-block transport selectors"));
        }
        Ok(())
    }
    fn transport_domain(&self) -> Digest {
        Digest(keccak256::hash(if self.repeated_blocks {
            REPEATED_DOMAIN
        } else {
            DOMAIN
        }))
    }

    /// Select separate local frontier, T2, matrix and T1 reductions before W.
    /// This is a separately keyed proof format; no verifier fallback is used.
    pub fn with_staged_opening(mut self) -> Self {
        if !self.staged_opening {
            let mut bytes = b"ZoltraaK.word-chiplets.staged-transport.v1".to_vec();
            bytes.extend_from_slice(&self.context.0);
            self.context = Digest(keccak256::hash(&bytes));
            self.staged_opening = true;
        }
        self
    }

    /// Route whole ordinary local claims directly into T2. A local claim with
    /// any additive term retains its complete original target in the frontier.
    /// The new schedule is key-bound before W; old staged proofs stay supported
    /// only by their original program key, without verifier fallback.
    pub fn with_staged_native_bypass(mut self) -> Self {
        self = self.with_staged_opening();
        if !self.staged_native_bypass {
            let mut bytes = b"ZoltraaK.word-chiplets.staged-native-bypass.v1".to_vec();
            bytes.extend_from_slice(&self.context.0);
            self.context = Digest(keccak256::hash(&bytes));
            self.staged_native_bypass = true;
        }
        self
    }

    /// Fuse only the local word-functional and public T2 reductions. The
    /// canonical-image claim still passes through the matrix, T1 and PCS.
    /// This is a distinct pre-commitment key; no old-format fallback occurs.
    pub fn with_fused_frontier_secondary(mut self) -> Self {
        self = self.with_staged_native_bypass();
        if !self.fused_frontier_secondary {
            let mut bytes = b"ZoltraaK.word-chiplets.fused-frontier-secondary.v1".to_vec();
            bytes.extend_from_slice(&self.context.0);
            self.context = Digest(keccak256::hash(&bytes));
            self.fused_frontier_secondary = true;
        }
        self
    }

    fn layout(&self) -> Result<TransportLayout<'_>> {
        self.layout_for(&self.components)
    }
    fn layout_for<'a>(&self, components: &'a [ComponentImages]) -> Result<TransportLayout<'a>> {
        TransportLayout::compile(
            &self.registry,
            components,
            &self.counts,
            self.repeated_blocks,
        )
    }

    pub fn committed_words(&self) -> usize {
        self.word_count
    }

    #[cfg(feature = "prover")]
    pub fn prove(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<u8>> {
        self.prove_profiled(frames).map(|(proof, _)| proof)
    }

    /// Same proof format as `prove`, with an exhaustive top-level cost split.
    #[cfg(feature = "prover")]
    pub fn prove_profiled(&self, frames: &[Vec<Vec<u64>>]) -> Result<(Vec<u8>, ProvingProfile)> {
        use std::time::Instant;
        self.validate_transport()?;
        let started = Instant::now();
        let layout = self.layout()?;
        let layout_compile_ms = started.elapsed().as_secs_f64() * 1000.;
        let stage = Instant::now();
        let mut words = layout.pack_primary(frames)?;
        let packed_word_count = words.len();
        if words.is_empty() {
            words.push(0);
        }
        let pack_ms = stage.elapsed().as_secs_f64() * 1000.;
        let stage = Instant::now();
        let mut session = WordProverSession::new(self.transport_domain(), self.context, &words)?;
        let commitment_and_ood_ms = stage.elapsed().as_secs_f64() * 1000.;
        let stage = Instant::now();
        let permutation = self
            .permutation
            .as_ref()
            .map(|plan| plan.begin_prover(&mut session))
            .transpose()?;
        let execution_components = permutation
            .as_ref()
            .map(|permutation| {
                let mut components = self.components.clone();
                permutation.append_to(&mut components)?;
                Ok::<_, Error>(components)
            })
            .transpose()?;
        let layout = match execution_components.as_deref() {
            Some(components) => self.layout_for(components)?,
            None => layout,
        };
        let permutation_preparation_ms = if permutation.is_some() {
            stage.elapsed().as_secs_f64() * 1000.
        } else {
            0.
        };
        let stage = Instant::now();
        let dense = layout.materialize_from_primary(&words[..packed_word_count])?;
        let matrix_and_secondary_tiling_ms = stage.elapsed().as_secs_f64() * 1000.;
        let stage = Instant::now();
        let permutation_claims = match (&permutation, &self.permutation) {
            (Some(permutation), Some(plan)) => {
                let signatures = plan.signatures();
                let table = |side: usize| {
                    dense
                        .iter()
                        .find(|d| d.id == signatures[side].id)
                        .ok_or_else(|| invalid("missing permutation side table"))
                };
                Some(permutation.prove([table(0)?, table(1)?], session.transcript_mut())?)
            }
            _ => None,
        };
        let permutation_argument_ms = if permutation_claims.is_some() {
            stage.elapsed().as_secs_f64() * 1000.
        } else {
            0.
        };
        let mut claims = Vec::with_capacity(layout.shapes().len());
        let mut families = Vec::new();
        for (shape, dense) in layout.shapes().iter().zip(&dense) {
            let id = shape.signature.id;
            if shape.live_instances == 0 {
                claims.push(FamilyClaim::Empty(id));
                continue;
            }
            if let Some(plan) = &self.permutation {
                if let Some(side) = plan
                    .signatures()
                    .iter()
                    .position(|signature| signature.id == id)
                {
                    claims.push(FamilyClaim::Permutation(
                        permutation_claims.as_ref().unwrap().clone(),
                        Side::ALL[side],
                    ));
                    continue;
                }
            }
            let stage = Instant::now();
            let three_ports =
                || std::array::from_fn(|port| &dense.ports[port][..shape.live_instances]);
            claims.push(if id == FIELD_MUL {
                FamilyClaim::Field(rs64_field::prove(session.transcript_mut(), three_ports())?)
            } else if id == BIT_AND {
                FamilyClaim::And(and64::prove(three_ports(), session.transcript_mut())?)
            } else if id == ADD_CARRY {
                FamilyClaim::Add(
                    id,
                    add64::prove(
                        std::array::from_fn(|port| &dense.ports[port][..shape.live_instances]),
                        session.transcript_mut(),
                    )?,
                )
            } else if id == NARROW_MUL21 {
                FamilyClaim::Narrow(narrow21::prove(three_ports(), session.transcript_mut())?)
            } else if let Some(mode) = mask_mode(id) {
                FamilyClaim::Mask(
                    id,
                    mask64::prove(
                        std::array::from_fn(|port| &dense.ports[port][..shape.live_instances]),
                        mode,
                        session.transcript_mut(),
                    )?,
                )
            } else if id == KECCAK_F {
                let ports: Vec<_> = dense
                    .ports
                    .iter()
                    .map(|port| &port[..shape.live_instances])
                    .collect();
                FamilyClaim::Keccak(keccak::prove(&ports, session.transcript_mut())?)
            } else if id == KECCAK_F_BE {
                let ports: Vec<_> = dense
                    .ports
                    .iter()
                    .map(|port| &port[..shape.live_instances])
                    .collect();
                FamilyClaim::KeccakBE(keccak_be::prove(&ports, session.transcript_mut())?)
            } else if id == CODE_BYTE {
                FamilyClaim::Raw(
                    id,
                    code_byte::prove(
                        std::array::from_fn(|port| &dense.ports[port][..shape.live_instances]),
                        session.transcript_mut(),
                    )?,
                )
            } else {
                return Err(invalid("unsupported chiplet proof family"));
            });
            families.push(FamilyProfile {
                chiplet: id,
                live_invocations: shape.live_instances,
                prove_ms: stage.elapsed().as_secs_f64() * 1000.,
            });
        }
        let stage = Instant::now();
        // All family claims are fixed before these independent batching weights.
        let batches: Vec<_> = claims
            .iter()
            .map(|claim| {
                if matches!(claim, FamilyClaim::Empty(_)) {
                    return E::ZERO;
                }
                let v = session.transcript_mut().sample();
                E::new(v.c0, v.c1)
            })
            .collect();
        let target: E = claims
            .iter()
            .zip(&batches)
            .map(|(c, &b)| mul(c.target(), b))
            .sum();
        if self.staged_opening {
            let dyadic = layout.dyadic()?;
            let primary_words = words.len();
            let padded_image_words = dense.iter().flat_map(|d| &d.ports).map(Vec::len).sum();
            let inputs = staged_inputs(&claims, &batches, self.staged_native_bypass);
            let (point, staged) = if self.fused_frontier_secondary {
                super::staged::prove_fused_secondary(
                    dyadic,
                    frames,
                    words,
                    dense,
                    &inputs.frontier,
                    inputs.frontier_target,
                    super::staged::NativeEvaluations {
                        terms: &inputs.native,
                        target: inputs.native_target,
                    },
                    session.transcript_mut(),
                )?
            } else if self.staged_native_bypass {
                super::staged::prove_native_bypass(
                    dyadic,
                    frames,
                    words,
                    dense,
                    &inputs.frontier,
                    inputs.frontier_target,
                    super::staged::NativeEvaluations {
                        terms: &inputs.native,
                        target: inputs.native_target,
                    },
                    session.transcript_mut(),
                )?
            } else {
                super::staged::prove(
                    dyadic,
                    frames,
                    words,
                    dense,
                    &inputs.frontier,
                    target,
                    session.transcript_mut(),
                )?
            };
            let batching_and_transpose_ms = stage.elapsed().as_secs_f64() * 1000.;
            let stage = Instant::now();
            let (proof, opening) = session.finish_point_profiled(&point.point, point.value)?;
            let sumcheck_and_pcs_opening_ms = stage.elapsed().as_secs_f64() * 1000.;
            return Ok((
                proof,
                ProvingProfile {
                    primary_words,
                    layout_compile_ms,
                    live_image_words: layout
                        .shapes()
                        .iter()
                        .map(|s| usize::from(s.signature.ports) * s.live_instances)
                        .sum(),
                    padded_image_words,
                    pack_ms,
                    matrix_and_secondary_tiling_ms,
                    commitment_and_ood_ms,
                    permutation_preparation_ms,
                    permutation_argument_ms,
                    families,
                    batching_and_transpose_ms,
                    sumcheck_and_pcs_opening_ms,
                    opening,
                    staged: Some(staged),
                    repeated_adjoint: None,
                    total_ms: started.elapsed().as_secs_f64() * 1000.,
                },
            ));
        }
        let direct_terms: Vec<_> = if self.factored_opening || self.repeated_blocks {
            claims
                .iter()
                .zip(&batches)
                .flat_map(|(claim, &batch)| claim.image_terms(batch))
                .collect()
        } else {
            vec![]
        };
        let mut factored = if self.factored_opening {
            let _span = tracing::info_span!("Direct descriptor preparation").entered();
            Some(
                layout.dyadic()?.factored_pullback_coefficients(
                    &direct_terms,
                    (self.word_count.next_power_of_two().ilog2() as usize)
                        .max(leanvm_verifier::MIN_STACKED_LOG),
                )?,
            )
        } else {
            None
        };
        let identity = {
            let _span = tracing::info_span!("Direct public basis selection").entered();
            factored
                .as_ref()
                .map(|functional| session.identity_basis_recommended(functional))
                .transpose()?
                .unwrap_or(false)
        };
        if factored.is_some() && !identity {
            let _span = tracing::info_span!("Direct projection images preparation").entered();
            // Only the sparse PCS basis consumes these 128-coordinate images.
            // Identity selection and its dense coefficients do not use them.
            factored = Some(
                layout
                    .dyadic()?
                    .factored_pullback(&direct_terms, factored.as_ref().unwrap().stack_log)?,
            );
        }
        let mut repeated_adjoint = None;
        let mut pullback = if self.repeated_blocks {
            let _span = tracing::info_span!("Repeated functional adjoint").entered();
            let (pulled, profile) = layout.pullback_terms(&direct_terms)?;
            repeated_adjoint = Some(profile);
            Some(pulled)
        } else if factored.is_none() || identity {
            let weights = {
                let _span = tracing::info_span!("Direct dense chiplet weights").entered();
                claims
                    .iter()
                    .zip(layout.shapes())
                    .zip(&batches)
                    .map(|((claim, shape), &batch)| claim.dense(shape, batch))
                    .collect::<Result<Vec<_>>>()?
            };
            let pulled = {
                let _span = tracing::info_span!("Direct primary adjoint").entered();
                layout.pullback_to_primary(weights)?
            };
            Some(pulled)
        } else {
            None
        };
        if let Some(pullback) = &mut pullback {
            if pullback.words.is_empty() {
                pullback.words.push(E::ZERO);
            }
            if let Some(functional) = &factored {
                if functional.constant != pullback.constant {
                    return Err(invalid("dense and sparse affine contractions disagree"));
                }
            }
        }
        let batching_and_transpose_ms = stage.elapsed().as_secs_f64() * 1000.;
        let stage = Instant::now();
        let (proof, opening) = if let Some(functional) = &factored {
            if identity {
                session.finish_identity_profiled(
                    functional,
                    &pullback.as_ref().unwrap().words,
                    target + functional.constant,
                )?
            } else {
                session.finish_factored_profiled(functional, target + functional.constant)?
            }
        } else {
            let pullback = pullback.as_ref().unwrap();
            session.finish_profiled(&pullback.words, target + pullback.constant)?
        };
        let sumcheck_and_pcs_opening_ms = stage.elapsed().as_secs_f64() * 1000.;
        let profile = ProvingProfile {
            primary_words: words.len(),
            layout_compile_ms,
            live_image_words: layout
                .shapes()
                .iter()
                .map(|shape| usize::from(shape.signature.ports) * shape.live_instances)
                .sum(),
            padded_image_words: dense.iter().flat_map(|d| &d.ports).map(Vec::len).sum(),
            pack_ms,
            matrix_and_secondary_tiling_ms,
            commitment_and_ood_ms,
            permutation_preparation_ms,
            permutation_argument_ms,
            families,
            batching_and_transpose_ms,
            sumcheck_and_pcs_opening_ms,
            opening,
            staged: None,
            repeated_adjoint,
            total_ms: started.elapsed().as_secs_f64() * 1000.,
        };
        Ok((proof, profile))
    }

    pub fn verify(&self, proof: &[u8]) -> bool {
        self.checked(proof).is_some()
    }

    fn checked(&self, proof: &[u8]) -> Option<()> {
        self.validate_transport().ok()?;
        let layout = self.layout().ok()?;
        let mut session = WordVerifierSession::new(
            self.transport_domain(),
            self.context,
            self.word_count,
            proof,
        )?;
        let permutation = self
            .permutation
            .as_ref()
            .map(|plan| plan.begin_verifier(&mut session))
            .transpose()
            .ok()?;
        let execution_components = permutation
            .as_ref()
            .map(|permutation| {
                let mut components = self.components.clone();
                permutation.append_to(&mut components)?;
                Ok::<_, Error>(components)
            })
            .transpose()
            .ok()?;
        let layout = match execution_components.as_deref() {
            Some(components) => self.layout_for(components).ok()?,
            None => layout,
        };
        let permutation_claims = permutation
            .as_ref()
            .map(|permutation| permutation.read(session.transcript_mut()))
            .transpose()
            .ok()?;
        let mut claims = Vec::with_capacity(layout.shapes().len());
        for shape in layout.shapes() {
            let id = shape.signature.id;
            if shape.live_instances == 0 {
                claims.push(FamilyClaim::Empty(id));
                continue;
            }
            if let Some(plan) = &self.permutation {
                if let Some(side) = plan
                    .signatures()
                    .iter()
                    .position(|signature| signature.id == id)
                {
                    claims.push(FamilyClaim::Permutation(
                        permutation_claims.as_ref()?.clone(),
                        Side::ALL[side],
                    ));
                    continue;
                }
            }
            claims.push(if id == FIELD_MUL {
                FamilyClaim::Field(
                    rs64_field::verify(session.transcript_mut(), shape.live_instances).ok()?,
                )
            } else if id == BIT_AND {
                FamilyClaim::And(and64::read(shape.live_instances, session.transcript_mut()).ok()?)
            } else if id == ADD_CARRY {
                FamilyClaim::Add(
                    id,
                    add64::read(shape.live_instances, session.transcript_mut()).ok()?,
                )
            } else if id == NARROW_MUL21 {
                FamilyClaim::Narrow(
                    narrow21::read(shape.live_instances, session.transcript_mut()).ok()?,
                )
            } else if let Some(mode) = mask_mode(id) {
                FamilyClaim::Mask(
                    id,
                    mask64::read(shape.live_instances, mode, session.transcript_mut()).ok()?,
                )
            } else if id == KECCAK_F {
                FamilyClaim::Keccak(
                    keccak::read(shape.live_instances, session.transcript_mut()).ok()?,
                )
            } else if id == KECCAK_F_BE {
                FamilyClaim::KeccakBE(
                    keccak_be::read(shape.live_instances, session.transcript_mut()).ok()?,
                )
            } else if id == CODE_BYTE {
                FamilyClaim::Raw(
                    id,
                    code_byte::read(shape.live_instances, session.transcript_mut()).ok()?,
                )
            } else {
                return None;
            });
        }
        let batches: Vec<_> = claims
            .iter()
            .map(|claim| {
                if matches!(claim, FamilyClaim::Empty(_)) {
                    E::ZERO
                } else {
                    session.transcript_mut().sample()
                }
            })
            .collect();
        let target: E = claims
            .iter()
            .zip(&batches)
            .map(|(c, &b)| mul(c.target(), b))
            .sum();
        if self.staged_opening {
            let dyadic = layout.dyadic().ok()?;
            let inputs = staged_inputs(&claims, &batches, self.staged_native_bypass);
            let point = if self.fused_frontier_secondary {
                super::staged::read_fused_secondary(
                    dyadic,
                    &inputs.frontier,
                    inputs.frontier_target,
                    super::staged::NativeEvaluations {
                        terms: &inputs.native,
                        target: inputs.native_target,
                    },
                    session.transcript_mut(),
                )
                .ok()?
            } else if self.staged_native_bypass {
                super::staged::read_native_bypass(
                    dyadic,
                    &inputs.frontier,
                    inputs.frontier_target,
                    super::staged::NativeEvaluations {
                        terms: &inputs.native,
                        target: inputs.native_target,
                    },
                    session.transcript_mut(),
                )
                .ok()?
            } else {
                super::staged::read(dyadic, &inputs.frontier, target, session.transcript_mut())
                    .ok()?
            };
            return session
                .finish_point(&point.point, point.value)
                .then_some(());
        }
        if self.repeated_blocks {
            let terms = claims
                .iter()
                .zip(&batches)
                .flat_map(|(claim, &batch)| claim.image_terms(batch))
                .collect::<Vec<_>>();
            let (mut pullback, _) = layout.pullback_terms(&terms).ok()?;
            if pullback.words.is_empty() {
                pullback.words.push(E::ZERO);
            }
            return session
                .finish_functional(
                    |point| super::weight_table::evaluate_dense(&pullback.words, point),
                    target + pullback.constant,
                )
                .then_some(());
        }
        let layout = layout.dyadic().ok()?;
        if self.factored_opening {
            let terms: Vec<_> = claims
                .iter()
                .zip(&batches)
                .flat_map(|(claim, &batch)| claim.image_terms(batch))
                .collect();
            let functional = layout
                .factored_pullback_coefficients(
                    &terms,
                    (self.word_count.next_power_of_two().ilog2() as usize)
                        .max(leanvm_verifier::MIN_STACKED_LOG),
                )
                .ok()?;
            return session
                .finish_factored(&functional, target + functional.constant)
                .then_some(());
        }
        let terms: Vec<_> = claims
            .iter()
            .zip(&batches)
            .flat_map(|(c, &b)| c.terms(b))
            .collect();
        let constant = layout.affine_constant(&terms).ok()?;
        if session.finish_functional(
            |point| layout.evaluate_pullback(&terms, point).ok().map(|x| x.0),
            target + constant,
        ) {
            Some(())
        } else {
            None
        }
    }
}

fn functional_weights(
    functionals: &[super::bit_bridge::WordFunctional],
    instances: usize,
) -> Result<Vec<Vec<E>>> {
    functionals
        .iter()
        .map(|f| {
            f.weights_prefix(instances)
                .map_err(|_| invalid("chiplet word-functional shape mismatch"))
        })
        .collect()
}

fn bit_terms(
    id: ChipletId,
    functionals: &[super::bit_bridge::WordFunctional],
    batch: E,
) -> Vec<Rank1Term> {
    let mut out = Vec::with_capacity(64 * functionals.len());
    for (port, functional) in functionals.iter().enumerate() {
        let mut point = functional.point().to_vec();
        for &coefficient in functional.coefficients() {
            if coefficient != E::ZERO {
                out.push(Rank1Term {
                    chiplet: id,
                    port: port as u16,
                    scale: mul(coefficient, batch),
                    point: point.clone(),
                });
            }
            for coordinate in &mut point {
                *coordinate = coordinate.square();
            }
        }
    }
    out
}

fn mul(a: E, b: E) -> E {
    #[cfg(feature = "prover")]
    {
        let v = primitives::field::F128::new(a.c0, a.c1) * primitives::field::F128::new(b.c0, b.c1);
        E::new(v.c0, v.c1)
    }
    #[cfg(not(feature = "prover"))]
    {
        a * b
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}
