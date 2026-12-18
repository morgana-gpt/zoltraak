//! Authenticate finite multiset matching of mandatory word tuple ports.
//!
//! This adapter proves neither call termination nor a RAM/KV protocol. Every
//! declared send/receive is present. A zero tuple is a real tuple, not an
//! inactive port. Public boundary tuples are statement data, never invented
//! private producers. A caller linking functions must explicitly project their
//! arguments/results rather than treating every physical input as an argument.
//!
//! The plan is fixed before the full-extension challenges. After the primary
//! commitment and OOD stage, delta = beta + sum gamma[j] * tuple[j] + 1 is
//! transported by two K-valued rows. The product tree uses leaves 1 + delta
//! and identity padding. Its terminal claims remain obligations: the caller
//! must batch and authenticate them through these exact rows and the primary
//! word commitment. No gamma-dependent product-tree layer is separately trusted.
#[cfg(feature = "prover")]
use super::word_opening::WordProverSession;
use super::{
    challenge::{ChallengeId, ChallengeRow, ChallengeTerm, ChallengeValues, ProjectionTemplate},
    functional::Rank1Term,
    matrix::{AffineWord, multiply_extension_word},
    tiling::{ChipletId, ComponentImages, DenseChiplet, Invocation, Signature},
    word_opening::WordVerifierSession,
};
use crate::{Digest, E, Error, ErrorPath, ErrorType, Result};
use serde::{Deserialize, Serialize};

const DOMAIN: &[u8] = b"ZoltraaK.experimental.word-permutation.v1";
const LABEL: u64 = u64::from_le_bytes(*b"WPERMv01");
pub const MAX_TUPLE_WORDS: usize = 1024;
pub const MAX_LIVE_TUPLES: usize = 1 << 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Send,
    Receive,
}

impl Side {
    pub const ALL: [Self; 2] = [Self::Send, Self::Receive];

    pub const fn index(self) -> usize {
        match self {
            Self::Send => 0,
            Self::Receive => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SchemaId(pub u64);

/// Distinct schemas are separated in the fingerprint, including their arity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TupleSchema {
    pub id: SchemaId,
    pub words: u16,
}

/// One mandatory occurrence on every visit to its source component.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuplePort {
    pub side: Side,
    pub schema: SchemaId,
    pub fields: Vec<AffineWord>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentPorts {
    pub witness_words: u32,
    pub tuples: Vec<TuplePort>,
}

/// A tuple supplied by the verifier's public statement on the indicated side.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicTuple {
    pub schema: SchemaId,
    pub fields: Vec<u64>,
}

/// Immutable tuple templates, public counts, routing identities and boundaries.
/// Include context_digest() in the containing program/statement context before
/// constructing its WordSession. The challenge stage also binds that digest.
#[derive(Clone, Debug)]
pub struct PermutationPlan {
    schemas: Vec<TupleSchema>,
    components: Vec<ComponentPorts>,
    counts: Vec<u32>,
    boundary: [Vec<PublicTuple>; 2],
    side_ids: [ChipletId; 2],
    templates: Vec<ProjectionTemplate>,
    tuple_words: usize,
    live: [usize; 2],
    variables: usize,
    degree: u128,
    context: Digest,
}

#[derive(Serialize)]
struct PlanContext<'a> {
    schemas: &'a [TupleSchema],
    components: &'a [ComponentPorts],
    counts: &'a [u32],
    boundary: &'a [Vec<PublicTuple>; 2],
    side_ids: [ChipletId; 2],
    templates: &'a [ProjectionTemplate],
}

impl PermutationPlan {
    pub fn new(
        mut schemas: Vec<TupleSchema>,
        components: Vec<ComponentPorts>,
        counts: Vec<u32>,
        boundary: [Vec<PublicTuple>; 2],
        side_ids: [ChipletId; 2],
    ) -> Result<Self> {
        if components.len() != counts.len()
            || components.len() > u32::MAX as usize
            || side_ids[0] == side_ids[1]
        {
            return Err(invalid("permutation component/count or side directory"));
        }
        schemas.sort_unstable_by_key(|s| s.id);
        if schemas
            .iter()
            .any(|s| usize::from(s.words) > MAX_TUPLE_WORDS)
            || schemas.windows(2).any(|p| p[0].id == p[1].id)
        {
            return Err(invalid("permutation schema arity or duplicate identifier"));
        }
        let schema = |id| {
            schemas
                .binary_search_by_key(&id, |s| s.id)
                .ok()
                .map(|index| schemas[index])
                .ok_or_else(|| invalid("unknown permutation tuple schema"))
        };
        // The first two encoded coordinates are schema ID and exact arity.
        let tuple_words = 2 + schemas
            .iter()
            .map(|s| usize::from(s.words))
            .max()
            .unwrap_or(0);
        let challenge_count = u16::try_from(tuple_words + 1)
            .map_err(|_| invalid("permutation challenge count overflow"))?;
        let mut live = [0usize; 2];
        let mut templates = Vec::with_capacity(components.len());
        for (component, &count) in components.iter().zip(&counts) {
            if component.tuples.len() > (u32::MAX / 2) as usize {
                return Err(invalid("permutation paired row count overflow"));
            }
            let mut rows = Vec::with_capacity(component.tuples.len());
            for tuple in &component.tuples {
                let signature = schema(tuple.schema)?;
                if tuple.fields.len() != usize::from(signature.words) {
                    return Err(invalid("permutation tuple arity mismatch"));
                }
                for field in &tuple.fields {
                    field.validate(component.witness_words)?;
                }
                let side = tuple.side.index();
                live[side] = live[side]
                    .checked_add(count as usize)
                    .filter(|&n| n <= MAX_LIVE_TUPLES)
                    .ok_or_else(|| invalid("permutation live tuple count exceeds limit"))?;
                let encoded = [
                    AffineWord::new(signature.id.0, []),
                    AffineWord::new(u64::from(signature.words), []),
                ]
                .into_iter()
                .chain(tuple.fields.iter().cloned());
                let mut terms: Vec<_> = encoded
                    .enumerate()
                    .map(|(column, expression)| ChallengeTerm {
                        challenge: ChallengeId(column as u16),
                        expression,
                    })
                    .collect();
                terms.push(ChallengeTerm {
                    challenge: ChallengeId(tuple_words as u16),
                    expression: AffineWord::new(1, []),
                });
                rows.push(ChallengeRow {
                    base: AffineWord::new(1, []),
                    terms,
                });
            }
            let template = ProjectionTemplate {
                witness_words: component.witness_words,
                challenge_count,
                rows,
            };
            template.validate()?;
            templates.push(template);
        }
        for side in &boundary {
            if side.len() > MAX_LIVE_TUPLES {
                return Err(invalid("permutation public boundary exceeds limit"));
            }
            for tuple in side {
                if tuple.fields.len() != usize::from(schema(tuple.schema)?.words) {
                    return Err(invalid("permutation public tuple arity mismatch"));
                }
            }
        }
        let variables = live
            .iter()
            .copied()
            .max()
            .unwrap()
            .max(1)
            .next_power_of_two()
            .ilog2() as usize;
        let degree = (0..2)
            .map(|side| live[side] as u128 + boundary[side].len() as u128)
            .max()
            .unwrap()
            .max(1);
        let description = PlanContext {
            schemas: &schemas,
            components: &components,
            counts: &counts,
            boundary: &boundary,
            side_ids,
            templates: &templates,
        };
        let mut bytes = DOMAIN.to_vec();
        bytes.extend(serde_json::to_vec(&description)?);
        let context = Digest(keccak256::hash(&bytes));
        Ok(Self {
            schemas,
            components,
            counts,
            boundary,
            side_ids,
            templates,
            tuple_words,
            live,
            variables,
            degree,
            context,
        })
    }

    pub fn context_digest(&self) -> Digest {
        self.context
    }

    pub fn counts(&self) -> &[u32] {
        &self.counts
    }

    /// Validate widths/counts and exclusive ownership of the side-table IDs
    /// before allocating or committing the primary word table.
    pub fn validate_sources(&self, components: &[ComponentImages], counts: &[u32]) -> Result<()> {
        if counts != self.counts.as_slice() || components.len() != self.components.len() {
            return Err(invalid("permutation/static source counts disagree"));
        }
        for (source, expected) in components.iter().zip(&self.components) {
            if source.matrix.witness_words != expected.witness_words
                || source
                    .invocations
                    .iter()
                    .any(|call| self.side_ids.contains(&call.chiplet))
            {
                return Err(invalid(
                    "permutation source width or reserved table ownership mismatch",
                ));
            }
        }
        Ok(())
    }

    pub fn live_counts(&self) -> [usize; 2] {
        self.live
    }

    pub fn signatures(&self) -> [Signature; 2] {
        self.side_ids.map(|id| Signature { id, ports: 2 })
    }

    pub fn variables(&self) -> usize {
        self.variables
    }

    pub fn fingerprint_degree(&self) -> u128 {
        self.degree
    }

    fn header(&self) -> [E; 3] {
        let words: [u64; 4] = std::array::from_fn(|i| {
            u64::from_le_bytes(self.context.0[8 * i..8 * i + 8].try_into().unwrap())
        });
        [
            E::new(LABEL, 1),
            E::new(words[0], words[1]),
            E::new(words[2], words[3]),
        ]
    }

    /// The typed session has already committed W and performed its OOD stage.
    #[cfg(feature = "prover")]
    pub fn begin_prover<'plan>(
        &'plan self,
        session: &mut WordProverSession,
    ) -> Result<InstantiatedPermutation<'plan>> {
        self.begin_prover_transcript(session.transcript_mut())
    }

    #[cfg(feature = "prover")]
    fn begin_prover_transcript<'plan>(
        &'plan self,
        transcript: &mut primitives::transcript::ProverState,
    ) -> Result<InstantiatedPermutation<'plan>> {
        use crate::verifier::prover::{native, scalar};
        transcript.add_scalars(&self.header().map(native));
        transcript.grind(crate::transcript::grinding_bits(self.degree));
        let values = (0..self.tuple_words + 1)
            .map(|_| scalar(transcript.sample()))
            .collect();
        self.instantiate(values)
    }

    /// Read the same post-commitment stage, binding the complete static plan.
    pub fn begin_verifier<'plan>(
        &'plan self,
        session: &mut WordVerifierSession<'_>,
    ) -> Result<InstantiatedPermutation<'plan>> {
        self.begin_verifier_transcript(session.transcript_mut())
    }

    fn begin_verifier_transcript<'plan>(
        &'plan self,
        transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
    ) -> Result<InstantiatedPermutation<'plan>> {
        for expected in self.header() {
            if transcript.next_scalar()? != expected {
                return Err(rejected("permutation plan/header mismatch"));
            }
        }
        transcript.grind_check(crate::transcript::grinding_bits(self.degree))?;
        let values = transcript.samples(self.tuple_words + 1);
        self.instantiate(values)
    }

    fn instantiate(&self, values: Vec<E>) -> Result<InstantiatedPermutation<'_>> {
        if values.len() != self.tuple_words + 1 {
            return Err(invalid("permutation challenge shape mismatch"));
        }
        let mut components = Vec::with_capacity(self.components.len());
        for (source, template) in self.components.iter().zip(&self.templates) {
            let matrix = template
                .instantiate(ChallengeValues::new(&values))?
                .into_matrix();
            let invocations = source
                .tuples
                .iter()
                .enumerate()
                .map(|(index, tuple)| Invocation {
                    chiplet: self.side_ids[tuple.side.index()],
                    image_rows: vec![2 * index as u32, 2 * index as u32 + 1],
                })
                .collect();
            components.push(ComponentImages {
                matrix,
                invocations,
            });
        }
        let boundary_products = self.boundary.each_ref().map(|side| {
            side.iter().fold(E::ONE, |product, tuple| {
                let signature = self.schemas[self
                    .schemas
                    .binary_search_by_key(&tuple.schema, |s| s.id)
                    .unwrap()];
                let coordinates = [signature.id.0, u64::from(signature.words)]
                    .into_iter()
                    .chain(tuple.fields.iter().copied());
                let fingerprint = coordinates
                    .zip(&values)
                    .fold(values[self.tuple_words], |sum, (word, &weight)| {
                        sum + multiply_extension_word(weight, word)
                    });
                multiply(product, fingerprint)
            })
        });
        Ok(InstantiatedPermutation {
            plan: self,
            components,
            values,
            boundary_products,
        })
    }
}

/// Challenge-dependent image coefficients. The static plan, not this matrix,
/// supplies the pre-challenge program/statement context.
pub struct InstantiatedPermutation<'plan> {
    plan: &'plan PermutationPlan,
    components: Vec<ComponentImages>,
    values: Vec<E>,
    boundary_products: [E; 2],
}

impl InstantiatedPermutation<'_> {
    pub fn components(&self) -> &[ComponentImages] {
        &self.components
    }

    pub fn gamma(&self) -> &[E] {
        &self.values[..self.plan.tuple_words]
    }

    pub fn beta(&self) -> E {
        self.values[self.plan.tuple_words]
    }

    pub fn boundary_products(&self) -> [E; 2] {
        self.boundary_products
    }

    /// Append paired resource rows to source arithmetic maps, without adding
    /// source components or changing their primary witness widths/counts.
    pub fn append_to(&self, components: &mut [ComponentImages]) -> Result<()> {
        if components.len() != self.components.len() {
            return Err(invalid("permutation/static component directory mismatch"));
        }
        // Validate every component before mutating any of them.
        for (target, source) in components.iter().zip(&self.components) {
            if target.matrix.witness_words != source.matrix.witness_words
                || target
                    .invocations
                    .iter()
                    .any(|call| self.plan.side_ids.contains(&call.chiplet))
                || target
                    .matrix
                    .rows
                    .len()
                    .checked_add(source.matrix.rows.len())
                    .is_none_or(|n| n > u32::MAX as usize)
            {
                return Err(invalid(
                    "permutation row append width, role or offset mismatch",
                ));
            }
        }
        for (target, source) in components.iter_mut().zip(&self.components) {
            let offset = target.matrix.rows.len() as u32;
            target
                .matrix
                .rows
                .extend(source.matrix.rows.iter().cloned());
            target
                .invocations
                .extend(source.invocations.iter().map(|call| Invocation {
                    chiplet: call.chiplet,
                    image_rows: call.image_rows.iter().map(|row| offset + row).collect(),
                }));
        }
        Ok(())
    }

    /// Prove the two product trees. Root balance is enforced by read(); a
    /// malformed multiset can still produce a proof which read() rejects.
    #[cfg(feature = "prover")]
    pub fn prove(
        &self,
        dense: [&DenseChiplet; 2],
        transcript: &mut primitives::transcript::ProverState,
    ) -> Result<PermutationLeafClaims> {
        use crate::verifier::prover::scalar;
        use primitives::field::F128;
        let mut segments: [crate::kernels::product_gkr::Segments; 2] = Default::default();
        for side in 0..2 {
            let count = self.plan.live[side];
            let padded = count.max(1).next_power_of_two();
            let source = dense[side];
            if source.id != self.plan.side_ids[side]
                || source.ports.len() != 2
                || source
                    .ports
                    .iter()
                    .any(|port| port.len() != padded || port[count..].iter().any(|&x| x != 0))
            {
                return Err(invalid(
                    "permutation dense side shape or zero padding mismatch",
                ));
            }
            if count != 0 {
                let leaves = (0..count)
                    .map(|i| F128::new(source.ports[0][i], source.ports[1][i]) + F128::ONE)
                    .collect();
                segments[side].push((0, leaves));
            }
        }
        let (point, values) =
            crate::kernels::product_gkr::prove_products(self.plan.variables, segments, transcript);
        self.claims(point.into_iter().map(scalar).collect(), values.map(scalar))
    }

    /// Verify root balance and GKR. The returned claims must still be bound to
    /// the exact paired images and W; this is not a complete proof verifier.
    pub fn read(
        &self,
        transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
    ) -> Result<PermutationLeafClaims> {
        let roots = [transcript.next_scalar()?, transcript.next_scalar()?];
        if multiply(roots[0], self.boundary_products[0])
            != multiply(roots[1], self.boundary_products[1])
        {
            return Err(rejected(
                "permutation public boundary products do not balance",
            ));
        }
        for side in 0..2 {
            if self.plan.live[side] == 0 && roots[side] != E::ONE {
                return Err(rejected("permutation empty side root is not the identity"));
            }
        }
        let children =
            crate::verifier::product::verify_tree(transcript, self.plan.variables, roots)
                .continue_value()
                .ok_or_else(|| rejected("permutation product tree rejected"))?;
        if children[0].point != children[1].point {
            return Err(rejected("permutation tree side points disagree"));
        }
        self.claims(children[0].point.clone(), children.map(|child| child.value))
    }

    fn claims(&self, point: Vec<E>, values: [E; 2]) -> Result<PermutationLeafClaims> {
        if point.len() != self.plan.variables {
            return Err(rejected("permutation leaf point dimensions disagree"));
        }
        for side in 0..2 {
            if self.plan.live[side] == 0 && values[side] != E::ONE {
                return Err(rejected("permutation empty side leaf is not the identity"));
            }
        }
        Ok(PermutationLeafClaims {
            point,
            delta_targets: values.map(|value| value + E::ONE),
            side_ids: self.plan.side_ids,
            live: self.plan.live,
        })
    }
}

/// Unauthenticated paired K-word openings after the finite-multiset reduction.
/// All targets are fixed before the caller samples fresh batching coefficients.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermutationLeafClaims {
    pub point: Vec<E>,
    pub delta_targets: [E; 2],
    side_ids: [ChipletId; 2],
    live: [usize; 2],
}

impl PermutationLeafClaims {
    pub fn target(&self, side: Side) -> E {
        self.delta_targets[side.index()]
    }

    /// The full common point is intentional: higher zero selectors must not
    /// be dropped when this side's own dense cube is shorter than the tree.
    pub fn terms(&self, side: Side, scale: E) -> Vec<Rank1Term> {
        let side = side.index();
        if self.live[side] == 0 {
            return vec![];
        }
        [scale, multiply(scale, E::new(0, 1))]
            .into_iter()
            .enumerate()
            .map(|(port, scale)| Rank1Term {
                chiplet: self.side_ids[side],
                port: port as u16,
                scale,
                point: self.point.clone(),
            })
            .collect()
    }
}

fn multiply(left: E, right: E) -> E {
    #[cfg(feature = "prover")]
    {
        let product = primitives::field::F128::new(left.c0, left.c1)
            * primitives::field::F128::new(right.c0, right.c1);
        E::new(product.c0, product.c1)
    }
    #[cfg(not(feature = "prover"))]
    {
        left * right
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}

fn rejected(detail: &'static str) -> Error {
    Error::new(ErrorPath::Verification, ErrorType::ProofRejected, detail)
}

#[cfg(test)]
mod tests {
    use super::super::{dyadic::WordLayout, matrix::WordTerm, tiling::Registry};
    use super::*;
    use crate::K;

    const IDS: [ChipletId; 2] = [ChipletId(51), ChipletId(52)];

    fn scalar(seed: usize) -> E {
        E::new((seed as u64 + 3) * 17, (seed as u64 + 5) * 23)
    }

    fn eq(point: &[E], address: usize) -> E {
        point.iter().enumerate().fold(E::ONE, |weight, (bit, &r)| {
            weight
                * if address >> bit & 1 == 1 {
                    r
                } else {
                    E::ONE + r
                }
        })
    }

    fn authenticated_image_value(
        instance: &InstantiatedPermutation<'_>,
        frames: &[Vec<Vec<u64>>],
        claims: &PermutationLeafClaims,
        scales: [E; 2],
    ) -> E {
        let registry = Registry::new(instance.plan.signatures().to_vec()).unwrap();
        let layout =
            WordLayout::compile(&registry, instance.components(), instance.plan.counts()).unwrap();
        let terms: Vec<_> = Side::ALL
            .into_iter()
            .flat_map(|side| claims.terms(side, scales[side.index()]))
            .collect();
        let weights = layout.materialize_functional(&terms).unwrap();
        let pullback = layout.pullback_to_primary(&weights).unwrap();
        let packed = layout.pack_primary(frames).unwrap();
        pullback.evaluate(&packed).unwrap()
    }

    #[test]
    fn paired_images_and_unequal_side_lifts_match_full_extension_fingerprints() {
        let schemas = vec![
            TupleSchema {
                id: SchemaId(3),
                words: 1,
            },
            TupleSchema {
                id: SchemaId(7),
                words: 2,
            },
        ];
        let components = vec![ComponentPorts {
            witness_words: 3,
            tuples: vec![
                TuplePort {
                    side: Side::Send,
                    schema: SchemaId(3),
                    fields: vec![AffineWord::new(
                        7,
                        [WordTerm {
                            column: 0,
                            coefficient: 1 << 63,
                        }],
                    )],
                },
                TuplePort {
                    side: Side::Send,
                    schema: SchemaId(7),
                    fields: vec![AffineWord::column(1), AffineWord::column(2)],
                },
                TuplePort {
                    side: Side::Receive,
                    schema: SchemaId(7),
                    fields: vec![AffineWord::column(2), AffineWord::column(0)],
                },
            ],
        }];
        let plan =
            PermutationPlan::new(schemas, components, vec![3], Default::default(), IDS).unwrap();
        let values: Vec<_> = (0..plan.tuple_words + 1).map(scalar).collect();
        let instance = plan.instantiate(values.clone()).unwrap();
        let frames = vec![vec![vec![11, 13, 17], vec![19, 23, 29], vec![31, 37, 41]]];
        for frame in &frames[0] {
            let images = instance.components[0].matrix.apply(frame).unwrap();
            for (index, tuple) in plan.components[0].tuples.iter().enumerate() {
                let fields = [tuple.schema.0, tuple.fields.len() as u64]
                    .into_iter()
                    .chain(
                        tuple
                            .fields
                            .iter()
                            .map(|field| field.evaluate_validated(frame)),
                    );
                let expected = fields
                    .zip(&values)
                    .fold(values[plan.tuple_words] + E::ONE, |sum, (word, &weight)| {
                        sum + weight * K(word)
                    });
                assert_eq!(E::new(images[2 * index], images[2 * index + 1]), expected);
            }
            assert!(images.chunks_exact(2).any(|pair| pair[1] != 0));
        }
        let registry = Registry::new(plan.signatures().to_vec()).unwrap();
        let layout = WordLayout::compile(&registry, instance.components(), plan.counts()).unwrap();
        let dense = layout.materialize(&frames).unwrap();
        let point: Vec<_> = (0..plan.variables).map(|i| scalar(i + 31)).collect();
        assert_eq!(plan.live_counts(), [6, 3]);
        let leaves = Side::ALL.map(|side| {
            let table = dense
                .iter()
                .find(|table| table.id == IDS[side.index()])
                .unwrap();
            E::ONE
                + (0..plan.live[side.index()])
                    .map(|i| eq(&point, i) * E::new(table.ports[0][i], table.ports[1][i]))
                    .sum::<E>()
        });
        let claims = instance.claims(point, leaves).unwrap();
        let scales = [scalar(47), scalar(53)];
        let expected: E = Side::ALL
            .into_iter()
            .map(|side| scales[side.index()] * claims.target(side))
            .sum();
        assert_eq!(
            authenticated_image_value(&instance, &frames, &claims, scales),
            expected
        );
        // The shorter receive side still uses the complete common tree point.
        assert_eq!(claims.terms(Side::Receive, E::ONE)[0].point.len(), 3);
    }

    #[test]
    fn malformed_zero_count_ports_and_ambiguous_schema_directories_reject() {
        let schemas = vec![TupleSchema {
            id: SchemaId(3),
            words: 1,
        }];
        let component = ComponentPorts {
            witness_words: 1,
            tuples: vec![TuplePort {
                side: Side::Send,
                schema: SchemaId(3),
                fields: vec![AffineWord::column(0)],
            }],
        };
        let make = |schemas, component, count, ids| {
            PermutationPlan::new(
                schemas,
                vec![component],
                vec![count],
                Default::default(),
                ids,
            )
        };
        let mut bad = component.clone();
        bad.tuples[0].schema = SchemaId(99);
        assert!(make(schemas.clone(), bad, 0, IDS).is_err());
        let mut bad = component.clone();
        bad.tuples[0].fields.push(AffineWord::new(0, []));
        assert!(make(schemas.clone(), bad, 0, IDS).is_err());
        let mut bad = component.clone();
        bad.tuples[0].fields[0] = AffineWord::column(1);
        assert!(make(schemas.clone(), bad, 0, IDS).is_err());
        assert!(make(vec![schemas[0], schemas[0]], component.clone(), 0, IDS).is_err());
        assert!(make(schemas.clone(), component.clone(), 0, [IDS[0]; 2]).is_err());
        assert!(
            make(
                schemas.clone(),
                component.clone(),
                MAX_LIVE_TUPLES as u32 + 1,
                IDS
            )
            .is_err()
        );
        let baseline = make(schemas.clone(), component.clone(), 0, IDS).unwrap();
        let changed_count = make(schemas.clone(), component.clone(), 1, IDS).unwrap();
        assert_ne!(baseline.context_digest(), changed_count.context_digest());
        let mut changed = component.clone();
        changed.tuples[0].side = Side::Receive;
        assert_ne!(
            baseline.context_digest(),
            make(schemas.clone(), changed, 0, IDS)
                .unwrap()
                .context_digest()
        );
        let boundary = [
            vec![PublicTuple {
                schema: SchemaId(3),
                fields: vec![1],
            }],
            vec![],
        ];
        let changed_boundary =
            PermutationPlan::new(schemas, vec![component], vec![0], boundary, IDS).unwrap();
        assert_ne!(baseline.context_digest(), changed_boundary.context_digest());
    }

    #[cfg(feature = "prover")]
    fn local_case(send: u32, receive: u32) -> (PermutationPlan, Vec<Vec<Vec<u64>>>) {
        let components = Side::ALL
            .map(|side| ComponentPorts {
                witness_words: 1,
                tuples: vec![TuplePort {
                    side,
                    schema: SchemaId(3),
                    fields: vec![AffineWord::column(0)],
                }],
            })
            .to_vec();
        let payload = |i: u32| 11 + 7 * u64::from(i);
        let boundary = Side::ALL.map(|side| {
            let (first, end) = if side == Side::Send {
                (send, receive)
            } else {
                (receive, send)
            };
            (first..end)
                .map(|i| PublicTuple {
                    schema: SchemaId(3),
                    fields: vec![payload(i)],
                })
                .collect()
        });
        let plan = PermutationPlan::new(
            vec![TupleSchema {
                id: SchemaId(3),
                words: 1,
            }],
            components,
            vec![send, receive],
            boundary,
            IDS,
        )
        .unwrap();
        let frames = [send, receive]
            .map(|count| (0..count).map(|i| vec![payload(i)]).collect())
            .to_vec();
        (plan, frames)
    }

    #[cfg(feature = "prover")]
    const LOCAL_LABEL: &[u8] = b"word-permutation-adapter-local-reduction";

    #[cfg(feature = "prover")]
    fn local_proof(
        plan: &PermutationPlan,
        frames: &[Vec<Vec<u64>>],
        forge_both: bool,
    ) -> (Vec<u8>, PermutationLeafClaims) {
        // This exercises the actual local IOP, not a complete W commitment.
        let mut transcript = primitives::transcript::ProverState::from_label(LOCAL_LABEL);
        let instance = plan.begin_prover_transcript(&mut transcript).unwrap();
        let registry = Registry::new(plan.signatures().to_vec()).unwrap();
        let layout = WordLayout::compile(&registry, instance.components(), plan.counts()).unwrap();
        let mut dense = layout.materialize(frames).unwrap();
        if forge_both {
            for table in &mut dense {
                table.ports[0][0] ^= 1;
            }
        }
        let sides = IDS.map(|id| dense.iter().find(|table| table.id == id).unwrap());
        let claims = instance.prove(sides, &mut transcript).unwrap();
        (transcript.into_proof(), claims)
    }

    #[cfg(feature = "prover")]
    fn local_reader(proof: &[u8]) -> leanvm_verifier::transcript::Transcript<'_> {
        leanvm_verifier::transcript::Transcript::new(
            proof,
            Digest(keccak256::hash(LOCAL_LABEL)),
            Digest([0; 32]),
            true,
        )
    }

    #[cfg(feature = "prover")]
    #[test]
    fn actual_tree_transcripts_cover_empty_ragged_and_unequal_sides() {
        for (send, receive) in [
            (0, 0),
            (1, 1),
            (1, 3),
            (3, 1),
            (63, 64),
            (65, 3),
            (0, 65),
            (65, 0),
        ] {
            let (plan, frames) = local_case(send, receive);
            let (proof, expected) = local_proof(&plan, &frames, false);
            let mut transcript = local_reader(&proof);
            let instance = plan.begin_verifier_transcript(&mut transcript).unwrap();
            let claims = instance.read(&mut transcript).unwrap();
            assert_eq!(claims, expected);
            transcript.finish().unwrap();
            let scales = [scalar(61), scalar(67)];
            let target: E = Side::ALL
                .into_iter()
                .map(|side| scales[side.index()] * claims.target(side))
                .sum();
            assert_eq!(
                authenticated_image_value(&instance, &frames, &claims, scales),
                target
            );
            if send != 0 || receive != 0 {
                let mut malformed = frames.clone();
                malformed[usize::from(send == 0)][0][0] ^= 1;
                let (bad_proof, _) = local_proof(&plan, &malformed, false);
                let mut transcript = local_reader(&bad_proof);
                let instance = plan.begin_verifier_transcript(&mut transcript).unwrap();
                assert!(instance.read(&mut transcript).is_err());
            }
        }
    }

    #[cfg(feature = "prover")]
    #[test]
    fn balanced_but_forged_image_requires_the_returned_primary_opening() {
        let (plan, frames) = local_case(3, 3);
        let (proof, _) = local_proof(&plan, &frames, true);
        let mut transcript = local_reader(&proof);
        let instance = plan.begin_verifier_transcript(&mut transcript).unwrap();
        // Both forged sides match each other. Only their binding to W rejects.
        let claims = instance.read(&mut transcript).unwrap();
        transcript.finish().unwrap();
        let scales = [scalar(71), scalar(73)];
        let target: E = Side::ALL
            .into_iter()
            .map(|side| scales[side.index()] * claims.target(side))
            .sum();
        assert_ne!(
            authenticated_image_value(&instance, &frames, &claims, scales),
            target
        );
    }
}
