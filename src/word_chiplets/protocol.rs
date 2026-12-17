//! Experimental word-first execution path for FieldMul64 and And64.
//!
//! The primary commitment precedes RS64; the returned word functional is
//! transposed through the public secondary layout and F64 matrix, then opened
//! by WHIR on the SAME transcript. Other chiplet families are unsupported.
use super::{and64, rs64_field, tiling::*, word_opening::*};
use crate::{Digest, E, Error, ErrorPath, Result};

pub const FIELD_MUL: ChipletId = ChipletId(0);
pub const BIT_AND: ChipletId = ChipletId(1);
const DOMAIN: &[u8] = b"ZoltraaK.experimental.word-chiplets.v1";

/// Public component maps and authenticated counts for one execution.
/// This prototype makes no EVM/resource/public-I/O admission claim yet.
pub struct WordProgram {
    components: Vec<ComponentImages>,
    counts: Vec<u32>,
    registry: Registry,
    context: Digest,
    word_count: usize,
}

impl WordProgram {
    pub fn new(components: Vec<ComponentImages>, counts: Vec<u32>) -> Result<Self> {
        let registry = Registry::new(vec![
            Signature {
                id: FIELD_MUL,
                ports: 3,
            },
            Signature {
                id: BIT_AND,
                ports: 3,
            },
        ])?;
        let layout = SecondaryLayout::compile(&registry, &components, &counts)?;
        if layout
            .shapes()
            .iter()
            .any(|shape| shape.live_instances > rs64_field::MAX_INSTANCES)
        {
            return Err(invalid("secondary chiplet size exceeds experimental limit"));
        }
        let word_count = components
            .iter()
            .zip(&counts)
            .try_fold(0usize, |n, (c, &count)| {
                (c.matrix.witness_words as usize)
                    .checked_mul(count as usize)
                    .and_then(|local| n.checked_add(local))
                    .ok_or_else(|| invalid("word-primary layout size overflow"))
            })?
            .max(1);
        if word_count > 1 << 24 {
            return Err(invalid("word-primary layout exceeds experimental limit"));
        }
        let encoded = serde_json::to_vec(&(DOMAIN, &components, &counts))?;
        let context = Digest(keccak256::hash(&encoded));
        Ok(Self {
            components,
            counts,
            registry,
            context,
            word_count,
        })
    }

    fn layout(&self) -> Result<SecondaryLayout<'_>> {
        SecondaryLayout::compile(&self.registry, &self.components, &self.counts)
    }

    pub fn committed_words(&self) -> usize {
        self.word_count
    }

    fn pullback(&self, claims: Vec<(DenseWeights, E)>, batches: &[E]) -> Result<(Vec<E>, E)> {
        if claims.len() != batches.len() {
            return Err(invalid("chiplet batching shape mismatch"));
        }
        let mut target = E::ZERO;
        let weights: Vec<_> = claims
            .into_iter()
            .zip(batches)
            .map(|((mut weights, value), &batch)| {
                target += value * batch;
                for weight in weights.ports.iter_mut().flatten() {
                    *weight *= batch;
                }
                weights
            })
            .collect();
        let layout = self.layout()?;
        let images = layout.pullback(&weights)?;
        let mut primary = Vec::with_capacity(self.word_count);
        let mut constant = E::ZERO;
        for (component, (source, &count)) in self.components.iter().zip(&self.counts).enumerate() {
            for instance in 0..count as usize {
                let row_weights: Vec<_> =
                    images[component].iter().map(|row| row[instance]).collect();
                let pull = source.matrix.pullback(&row_weights)?;
                primary.extend(pull.words);
                constant += pull.constant;
            }
        }
        // Empty executions have one unused PCS carrier with zero coefficient.
        if primary.is_empty() {
            primary.push(E::ZERO);
        }
        Ok((primary, target + constant))
    }

    #[cfg(feature = "prover")]
    pub fn prove(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<u8>> {
        let layout = self.layout()?;
        let dense = layout.materialize(frames)?;
        let mut words: Vec<_> = frames.iter().flatten().flatten().copied().collect();
        if words.is_empty() {
            words.push(0);
        }
        let mut session =
            WordProverSession::new(Digest(keccak256::hash(DOMAIN)), self.context, &words)?;
        let mut claims = Vec::new();
        for (shape, dense) in layout.shapes().iter().zip(&dense) {
            if shape.live_instances == 0 {
                claims.push(zero_claim(shape));
                continue;
            }
            let ports = std::array::from_fn(|port| &dense.ports[port][..shape.live_instances]);
            claims.push(if shape.signature.id == FIELD_MUL {
                field_claim(rs64_field::prove(session.transcript_mut(), ports)?, shape)?
            } else if shape.signature.id == BIT_AND {
                and_claim(and64::prove(ports, session.transcript_mut())?, shape)?
            } else {
                return Err(invalid("unsupported chiplet proof family"));
            });
        }
        // Fresh weights follow ALL family claims, preventing cross-family cancellation.
        let batches: Vec<_> = (0..claims.len())
            .map(|_| {
                let x = session.transcript_mut().sample();
                E::new(x.c0, x.c1)
            })
            .collect();
        let (weights, target) = self.pullback(claims, &batches)?;
        session.finish(&weights, target)
    }

    pub fn verify(&self, proof: &[u8]) -> bool {
        self.checked(proof).is_some()
    }

    fn checked(&self, proof: &[u8]) -> Option<()> {
        let layout = self.layout().ok()?;
        let mut session = WordVerifierSession::new(
            Digest(keccak256::hash(DOMAIN)),
            self.context,
            self.word_count,
            proof,
        )?;
        let mut claims = Vec::new();
        for shape in layout.shapes() {
            if shape.live_instances == 0 {
                claims.push(zero_claim(shape));
                continue;
            }
            claims.push(if shape.signature.id == FIELD_MUL {
                field_claim(
                    rs64_field::verify(session.transcript_mut(), shape.live_instances).ok()?,
                    shape,
                )
                .ok()?
            } else if shape.signature.id == BIT_AND {
                and_claim(
                    and64::read(shape.live_instances, session.transcript_mut()).ok()?,
                    shape,
                )
                .ok()?
            } else {
                return None;
            });
        }
        let batches: Vec<_> = (0..claims.len())
            .map(|_| session.transcript_mut().sample())
            .collect();
        let (weights, target) = self.pullback(claims, &batches).ok()?;
        if session.finish(&weights, target) {
            Some(())
        } else {
            None
        }
    }
}

fn zero_claim(shape: &ChipletShape) -> (DenseWeights, E) {
    (
        DenseWeights {
            id: shape.signature.id,
            ports: vec![vec![E::ZERO; shape.padded_instances]; 3],
        },
        E::ZERO,
    )
}

fn field_claim(claim: rs64_field::WordClaim, shape: &ChipletShape) -> Result<(DenseWeights, E)> {
    Ok((
        DenseWeights {
            id: FIELD_MUL,
            ports: (0..3)
                .map(|p| claim.weights(p, shape.padded_instances))
                .collect::<Result<_>>()?,
        },
        claim.value,
    ))
}

fn and_claim(claim: and64::AndWordClaims, shape: &ChipletShape) -> Result<(DenseWeights, E)> {
    let ports = claim
        .ports
        .iter()
        .map(|functional| {
            functional
                .weights_prefix(shape.padded_instances)
                .map_err(|_| invalid("AND word-functional shape mismatch"))
        })
        .collect::<Result<_>>()?;
    Ok((DenseWeights { id: BIT_AND, ports }, claim.target))
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}
