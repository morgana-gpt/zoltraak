//! Word-first FieldMul64/And64 execution with public dyadic tilings.
//!
//! The witness is committed before chiplet challenges. Freshly batched word
//! functionals pass through both public tilings and the F64 matrix. Verification
//! contracts their structured coefficients without enumerating execution visits.
use super::{
    and64,
    dyadic::{DyadicChipletShape, WordLayout},
    functional::Rank1Term,
    rs64_field,
    tiling::*,
    word_opening::*,
};
use crate::{Digest, E, Error, ErrorPath, Result};

pub const FIELD_MUL: ChipletId = ChipletId(0);
pub const BIT_AND: ChipletId = ChipletId(1);
const DOMAIN: &[u8] = b"ZoltraaK.experimental.word-chiplets.dyadic.v1";

/// Public component maps and authenticated visit counts. Additional families,
/// execution/resource ports and the EVM admission layer remain separate work.
pub struct WordProgram {
    components: Vec<ComponentImages>,
    counts: Vec<u32>,
    registry: Registry,
    context: Digest,
    word_count: usize,
}

enum FamilyClaim {
    Empty(ChipletId),
    Field(rs64_field::WordClaim),
    And(and64::AndWordClaims),
}

impl FamilyClaim {
    fn target(&self) -> E {
        match self {
            Self::Empty(_) => E::ZERO,
            Self::Field(c) => c.value,
            Self::And(c) => c.target,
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
            Self::And(claim) => {
                let mut out = Vec::with_capacity(192);
                for (port, functional) in claim.ports.iter().enumerate() {
                    let mut point = functional.point().to_vec();
                    for &coefficient in functional.coefficients() {
                        if coefficient != E::ZERO {
                            out.push(Rank1Term {
                                chiplet: BIT_AND,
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
        }
    }

    #[cfg(feature = "prover")]
    fn dense(&self, shape: &DyadicChipletShape, batch: E) -> Result<DenseWeights> {
        let mut ports = match self {
            Self::Empty(id) => {
                if *id != shape.signature.id {
                    return Err(invalid("empty chiplet claim identifier mismatch"));
                }
                vec![vec![E::ZERO; shape.padded_instances]; usize::from(shape.signature.ports)]
            }
            Self::Field(claim) => (0..3)
                .map(|port| claim.weights(port, shape.padded_instances))
                .collect::<Result<_>>()?,
            Self::And(claim) => claim
                .ports
                .iter()
                .map(|functional| {
                    functional
                        .weights_prefix(shape.padded_instances)
                        .map_err(|_| invalid("AND word-functional shape mismatch"))
                })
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
        let layout = WordLayout::compile(&registry, &components, &counts)?;
        if layout
            .shapes()
            .iter()
            .any(|s| s.live_instances > rs64_field::MAX_INSTANCES)
        {
            return Err(invalid("secondary chiplet size exceeds experimental limit"));
        }
        let word_count = layout.primary().word_count().max(1);
        if word_count > 1 << 24 {
            return Err(invalid("word-primary layout exceeds experimental limit"));
        }
        let context = Digest(keccak256::hash(&serde_json::to_vec(&(
            DOMAIN,
            &components,
            &counts,
        ))?));
        Ok(Self {
            components,
            counts,
            registry,
            context,
            word_count,
        })
    }

    fn layout(&self) -> Result<WordLayout<'_>> {
        WordLayout::compile(&self.registry, &self.components, &self.counts)
    }

    pub fn committed_words(&self) -> usize {
        self.word_count
    }

    #[cfg(feature = "prover")]
    pub fn prove(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<u8>> {
        let layout = self.layout()?;
        let mut words = layout.pack_primary(frames)?;
        if words.is_empty() {
            words.push(0);
        }
        let dense = layout.materialize(frames)?;
        let mut session =
            WordProverSession::new(Digest(keccak256::hash(DOMAIN)), self.context, &words)?;
        let mut claims = Vec::with_capacity(layout.shapes().len());
        for (shape, dense) in layout.shapes().iter().zip(&dense) {
            let id = shape.signature.id;
            if shape.live_instances == 0 {
                claims.push(FamilyClaim::Empty(id));
                continue;
            }
            let ports = std::array::from_fn(|port| &dense.ports[port][..shape.live_instances]);
            claims.push(if id == FIELD_MUL {
                FamilyClaim::Field(rs64_field::prove(session.transcript_mut(), ports)?)
            } else if id == BIT_AND {
                FamilyClaim::And(and64::prove(ports, session.transcript_mut())?)
            } else {
                return Err(invalid("unsupported chiplet proof family"));
            });
        }
        // All family claims are fixed before these independent batching weights.
        let batches: Vec<_> = (0..claims.len())
            .map(|_| {
                let v = session.transcript_mut().sample();
                E::new(v.c0, v.c1)
            })
            .collect();
        let target: E = claims
            .iter()
            .zip(&batches)
            .map(|(c, &b)| mul(c.target(), b))
            .sum();
        let weights = claims
            .iter()
            .zip(layout.shapes())
            .zip(&batches)
            .map(|((claim, shape), &batch)| claim.dense(shape, batch))
            .collect::<Result<Vec<_>>>()?;
        let mut pullback = layout.pullback_to_primary(&weights)?;
        if pullback.words.is_empty() {
            pullback.words.push(E::ZERO);
        }
        session.finish(&pullback.words, target + pullback.constant)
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
        let mut claims = Vec::with_capacity(layout.shapes().len());
        for shape in layout.shapes() {
            let id = shape.signature.id;
            if shape.live_instances == 0 {
                claims.push(FamilyClaim::Empty(id));
                continue;
            }
            claims.push(if id == FIELD_MUL {
                FamilyClaim::Field(
                    rs64_field::verify(session.transcript_mut(), shape.live_instances).ok()?,
                )
            } else if id == BIT_AND {
                FamilyClaim::And(and64::read(shape.live_instances, session.transcript_mut()).ok()?)
            } else {
                return None;
            });
        }
        let batches: Vec<_> = (0..claims.len())
            .map(|_| session.transcript_mut().sample())
            .collect();
        let target: E = claims
            .iter()
            .zip(&batches)
            .map(|(c, &b)| mul(c.target(), b))
            .sum();
        let terms: Vec<_> = claims
            .iter()
            .zip(&batches)
            .flat_map(|(c, &b)| c.terms(b))
            .collect();
        let variables = self.word_count.next_power_of_two().ilog2() as usize;
        let (_, constant) = layout
            .evaluate_pullback(&terms, &vec![E::ZERO; variables])
            .ok()?;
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
