//! Bind a typed admitted-message boundary to the native backend's read-once rows.
//! The source program/key is supplied independently; this adapter does not
//! certify an arbitrary replacement program as an EVM implementation.
use super::message_batch::{self, MessageBatchReport, MessageFrames};
use super::message_witness::{self, MessageClaim, MessageWitness, MessageWitnessReport};
use super::native_receipt::{self, NATIVE_RECEIPT_TAG, NATIVE_RECEIPT_WORDS};
use crate::description::{Component, Layer, Relation, WordSource};
use crate::{Error, ErrorPath, ErrorType, Result, Statement};

/// At absolute bus word nine, beyond every packed execution-control record.
pub const PUBLIC_MARKER: u64 = 0x4556_4d4d_5347_5031;
pub const LOG_INV_RATE: u32 = 1;
const MAX_SOURCE_WIDTH: usize = 60;

fn rejected(reason: impl Into<String>) -> Error {
    Error::new(
        ErrorPath::ComponentCheck,
        ErrorType::ProofRejected,
        reason.into(),
    )
}

#[derive(Clone, Copy)]
struct Schema {
    direction: u64,
    name: &'static str,
    width: usize,
    constants: &'static [(usize, u64)],
}
const SCHEMAS: [Schema; 12] = [
    Schema {
        direction: 0,
        name: "initial_allocator",
        width: 2,
        constants: &[(0, 27)],
    },
    Schema {
        direction: 0,
        name: "message_authorization",
        width: 19,
        constants: &[(0, 89)],
    },
    Schema {
        direction: 0,
        name: "environment",
        width: 46,
        constants: &[(0, 90)],
    },
    Schema {
        direction: 0,
        name: "state_roots",
        width: 11,
        constants: &[(0, 100)],
    },
    Schema {
        direction: 0,
        name: "set_header",
        width: 5,
        constants: &[(0, 101), (1, 0)],
    },
    Schema {
        direction: 0,
        name: "warm_account",
        width: 12,
        constants: &[(0, 101), (1, 1), (2, 14), (8, 0), (9, 0), (10, 0), (11, 0)],
    },
    Schema {
        direction: 0,
        name: "warm_slot",
        width: 12,
        constants: &[(0, 101), (1, 1), (2, 13)],
    },
    Schema {
        direction: 0,
        name: "input_word",
        width: 9,
        constants: &[(0, 101), (1, 2)],
    },
    Schema {
        direction: 0,
        name: "history_word",
        width: 12,
        constants: &[(0, 101), (1, 3)],
    },
    Schema {
        direction: 1,
        name: "final_allocator",
        width: 2,
        constants: &[(0, 27)],
    },
    Schema {
        direction: 1,
        name: "public_summary",
        width: 11,
        constants: &[(0, 95)],
    },
    Schema {
        direction: 1,
        name: "public_event",
        width: 28,
        constants: &[(0, 96)],
    },
];

const NATIVE_SCHEMA: Schema = Schema {
    direction: 1,
    name: "native_receipt_v1",
    width: NATIVE_RECEIPT_WORDS,
    constants: native_receipt::FIXED_WORDS,
};
const NATIVE_V2_HEADER_SCHEMA: Schema = Schema {
    direction: 1,
    name: "native_receipt_v2_header",
    width: native_receipt::NATIVE_RECEIPT_V2_HEADER_WORDS,
    constants: native_receipt::V2_HEADER_FIXED_WORDS,
};
const NATIVE_V2_WORD_SCHEMA: Schema = Schema {
    direction: 1,
    name: "native_receipt_v2_word",
    width: native_receipt::NATIVE_RECEIPT_V2_WORD_WORDS,
    constants: native_receipt::V2_WORD_FIXED_WORDS,
};

fn excludes_constant(word: &WordSource, value: u64) -> bool {
    // One fixed differing bit proves this entire affine word cannot equal value,
    // even when other bits select between private protocol tags (e.g.29/31).
    (0..64).any(|bit| {
        let expression = word.bit(bit);
        expression.terms.is_empty() && expression.constant != (value >> bit & 1 != 0)
    })
}

fn equals_constant(word: &WordSource, value: u64) -> bool {
    (0..64).all(|bit| {
        let expression = word.bit(bit);
        expression.terms.is_empty() && expression.constant == (value >> bit & 1 != 0)
    })
}

/// Enable the public receipt adapter only for a fixed source with an exact
/// outgoing emitter. No original private consumer may cancel a receipt, and
/// every other first word must be statically disjoint from its resource tag.
fn native_receipt_source(source: &crate::Program) -> Result<bool> {
    let emits = source
        .components
        .iter()
        .flat_map(|component| &component.left)
        .any(|port| {
            port.first()
                .is_some_and(|tag| equals_constant(tag, NATIVE_RECEIPT_TAG))
        });
    if !emits {
        return Ok(false);
    }
    for (id, component) in source.components.iter().enumerate() {
        for (outgoing, ports) in [(true, &component.left), (false, &component.right)] {
            for port in ports {
                let Some(tag) = port.first() else {
                    continue;
                };
                if equals_constant(tag, NATIVE_RECEIPT_TAG) {
                    if !outgoing
                        || port.len() != NATIVE_RECEIPT_WORDS
                        || native_receipt::FIXED_WORDS
                            .iter()
                            .any(|&(index, value)| !equals_constant(&port[index], value))
                    {
                        return Err(rejected(format!(
                            "component {id} has a private native receipt consumer or malformed emitter"
                        )));
                    }
                } else if !excludes_constant(tag, NATIVE_RECEIPT_TAG) {
                    return Err(rejected(format!(
                        "component {id} has a first port word not statically disjoint from the native receipt tag"
                    )));
                }
            }
        }
    }
    Ok(true)
}

/// V2 uses a separate literal tag. Both fixed outgoing widths are mandatory
/// public obligations: no private consumer or ambiguous tag may cancel them.
/// Absent V2 emitters leave the legacy source key/transport table unchanged.
fn native_receipt_v2_source(source: &crate::Program) -> Result<bool> {
    let tag = native_receipt::NATIVE_RECEIPT_V2_TAG;
    let emits = source
        .components
        .iter()
        .flat_map(|component| &component.left)
        .any(|port| port.first().is_some_and(|word| equals_constant(word, tag)));
    if !emits {
        return Ok(false);
    }
    for (id, component) in source.components.iter().enumerate() {
        for (outgoing, ports) in [(true, &component.left), (false, &component.right)] {
            for port in ports {
                let Some(word) = port.first() else { continue };
                if equals_constant(word, tag) {
                    let schema = [NATIVE_V2_HEADER_SCHEMA, NATIVE_V2_WORD_SCHEMA]
                        .into_iter()
                        .find(|schema| schema.width == port.len());
                    if !outgoing
                        || schema.is_none_or(|schema| {
                            schema
                                .constants
                                .iter()
                                .any(|&(at, value)| !equals_constant(&port[at], value))
                        })
                    {
                        return Err(rejected(format!(
                            "component {id} has a private V2 native consumer or malformed emitter"
                        )));
                    }
                } else if !excludes_constant(word, tag) {
                    return Err(rejected(format!(
                        "component {id} has a first port word not statically disjoint from the V2 native tag"
                    )));
                }
            }
        }
    }
    Ok(true)
}

impl Schema {
    fn accepts(self, tuple: &[u64], direction: u64) -> bool {
        direction == self.direction
            && tuple.len() == self.width
            && self.constants.iter().all(|&(at, value)| tuple[at] == value)
    }

    fn component(self, width: usize) -> Component {
        let mut next_word = 1;
        let tuple: Vec<_> = (0..self.width)
            .map(|at| {
                if let Some(&(_, value)) = self.constants.iter().find(|&&(index, _)| index == at) {
                    WordSource::Constant(value)
                } else {
                    let word = WordSource::Witness(next_word);
                    next_word += 1;
                    word
                }
            })
            .collect();
        let field = |at| tuple.get(at).cloned().unwrap_or(WordSource::Constant(0));
        let mut public = vec![
            WordSource::Constant(2),
            WordSource::Witness(0),
            WordSource::Constant(self.direction),
        ];
        public.extend((0..6).map(field));
        public.push(WordSource::Constant(PUBLIC_MARKER));
        public.extend((6..width).map(field));
        Component {
            subcircuits: Vec::new(),
            witness_words: next_word,
            relation: Relation::R1cs {
                constraints: Layer::default(),
            },
            left: if self.direction == 0 {
                vec![tuple.clone()]
            } else {
                vec![]
            },
            right: if self.direction == 0 {
                vec![public]
            } else {
                vec![public, tuple]
            },
        }
    }

    fn frame(self, address: u64, tuple: &[u64]) -> Vec<u64> {
        std::iter::once(address)
            .chain(
                tuple
                    .iter()
                    .enumerate()
                    .filter(|(at, _)| !self.constants.iter().any(|&(index, _)| index == *at))
                    .map(|(_, value)| *value),
            )
            .collect()
    }
}

/// The extension depends on the fixed source/schema, never private packet lengths.
pub struct MessageProofBridge {
    source: crate::Program,
    original_components: usize,
    tuple_width: usize,
    schemas: Vec<Schema>,
}

impl MessageProofBridge {
    pub fn new(mut source: crate::Program) -> Result<Self> {
        source.validate()?;
        let mut schemas = SCHEMAS.to_vec();
        if native_receipt_source(&source)? {
            schemas.push(NATIVE_SCHEMA);
        }
        if native_receipt_v2_source(&source)? {
            schemas.extend([NATIVE_V2_HEADER_SCHEMA, NATIVE_V2_WORD_SCHEMA]);
        }
        let original_components = source.components.len();
        let mut tuple_width = 46;
        for (id, component) in source.components.iter().enumerate() {
            for port in component.left.iter().chain(&component.right) {
                tuple_width = tuple_width.max(port.len());
                // Short records are zero at word nine. A long record must be
                // statically disjoint from the public read-once tag.
                if port.len() > 9 && !excludes_constant(&port[0], 2) {
                    return Err(rejected(format!(
                        "component {id} has a long port without a static bit excluding read-once tag2"
                    )));
                }
            }
        }
        if tuple_width > MAX_SOURCE_WIDTH {
            return Err(rejected(
                "message bridge exceeds the64-word permutation bus",
            ));
        }
        let anchor =
            u64::try_from(original_components).map_err(|_| rejected("entry index overflow"))?;
        source.entry = u32::try_from(anchor).map_err(|_| rejected("entry index overflow"))?;
        // The backend requires at least one backing word even for an entry
        // with no semantic input or output. No matrix/port reads this word.
        source.components.push(Component {
            subcircuits: Vec::new(),
            witness_words: 1,
            relation: Relation::R1cs {
                constraints: Layer::default(),
            },
            left: vec![],
            right: vec![vec![WordSource::Constant(0), WordSource::Constant(anchor)]],
        });
        source
            .components
            .extend(schemas.iter().map(|schema| schema.component(tuple_width)));
        source.validate()?;
        Ok(Self {
            source,
            original_components,
            tuple_width,
            schemas,
        })
    }

    pub fn source(&self) -> &crate::Program {
        &self.source
    }
    pub fn tuple_width(&self) -> usize {
        self.tuple_width
    }
    pub fn original_components(&self) -> usize {
        self.original_components
    }
    pub fn transport_names(&self) -> impl Iterator<Item = &'static str> {
        self.schemas.iter().map(|s| s.name)
    }

    fn public_rows(&self, claim: &MessageClaim) -> Result<Vec<(usize, Vec<u64>)>> {
        self.rows_from_boundaries(claim.initial_boundary()?, claim.final_boundary()?)
    }

    fn public_rows_many(&self, claims: &[MessageClaim]) -> Result<Vec<(usize, Vec<u64>)>> {
        let (initial, final_rows) = message_batch::boundaries_many(claims)?;
        self.rows_from_boundaries(initial, final_rows)
    }

    fn rows_from_boundaries(
        &self,
        initial: Vec<Vec<u64>>,
        final_rows: Vec<Vec<u64>>,
    ) -> Result<Vec<(usize, Vec<u64>)>> {
        let mut rows = Vec::new();
        for (direction, tuples) in [(0, initial), (1, final_rows)] {
            for tuple in tuples {
                let schema = self
                    .schemas
                    .iter()
                    .position(|schema| schema.accepts(&tuple, direction))
                    .ok_or_else(|| {
                        rejected("typed message packet does not match a fixed public schema")
                    })?;
                rows.push((schema, tuple));
            }
        }
        if rows.len() > u32::MAX as usize {
            return Err(rejected("public row count exceeds32 bits"));
        }
        Ok(rows)
    }

    /// Only original visit counts are proof metadata. Public packets and all
    /// adapter counts are reconstructed from the independently supplied claim.
    pub fn statement(&self, claim: &MessageClaim, original_counts: &[u32]) -> Result<Statement> {
        self.statement_from_rows(original_counts, self.public_rows(claim)?)
    }

    /// One entry and one commitment/proof for the complete ordered batch.
    /// Native receipts remain obligations for the independent outer checker.
    pub fn statement_many(
        &self,
        claims: &[MessageClaim],
        counts_by_message: &[Vec<u32>],
    ) -> Result<Statement> {
        if claims.len() != counts_by_message.len() {
            return Err(rejected("message batch claim/count table length"));
        }
        let counts = message_batch::sum_counts(counts_by_message, self.original_components)?;
        self.statement_from_rows(&counts, self.public_rows_many(claims)?)
    }

    fn statement_from_rows(
        &self,
        original_counts: &[u32],
        rows: Vec<(usize, Vec<u64>)>,
    ) -> Result<Statement> {
        if original_counts.len() != self.original_components {
            return Err(rejected("source count vector width"));
        }
        let mut counts = original_counts.to_vec();
        counts.push(1);
        counts.extend(vec![0; self.schemas.len()]);
        let mut read_once = Vec::new();
        for (schema, mut tuple) in rows {
            counts[self.original_components + 1 + schema] = counts
                [self.original_components + 1 + schema]
                .checked_add(1)
                .ok_or_else(|| rejected("transport count overflow"))?;
            tuple.resize(self.tuple_width, 0);
            let mut row = vec![self.schemas[schema].direction];
            row.extend_from_slice(&tuple[..6]);
            row.push(PUBLIC_MARKER);
            row.extend_from_slice(&tuple[6..]);
            read_once.push(row);
        }
        Ok(Statement {
            counts,
            public_input: vec![],
            initial_ram: vec![],
            final_ram: vec![],
            read_once,
            log_inv_rate: LOG_INV_RATE,
        })
    }

    /// Add the fixed typed boundary frames for a claim. This does not check
    /// source frames; callers must validate them separately, as `prepare` does.
    /// Exposing this operation lets fixed-key benchmarks reuse one source and
    /// bridge across independently checked message witnesses.
    pub fn extend_frames(
        &self,
        claim: &MessageClaim,
        frames: Vec<Vec<Vec<u64>>>,
    ) -> Result<Vec<Vec<Vec<u64>>>> {
        self.extend_from_rows(frames, self.public_rows(claim)?)
    }

    /// Concatenate source instances before packing, preserving physical source
    /// columns/values. Only the first/last allocator endpoints are external.
    pub fn extend_frames_many(
        &self,
        claims: &[MessageClaim],
        frames: Vec<MessageFrames>,
    ) -> Result<MessageFrames> {
        if claims.len() != frames.len() {
            return Err(rejected("message batch claim/frame table length"));
        }
        let rows = self.public_rows_many(claims)?;
        let combined = message_batch::concatenate_frames(frames, self.original_components)?;
        self.extend_from_rows(combined, rows)
    }

    fn extend_from_rows(
        &self,
        mut frames: MessageFrames,
        rows: Vec<(usize, Vec<u64>)>,
    ) -> Result<MessageFrames> {
        if frames.len() != self.original_components {
            return Err(rejected("source frame table width"));
        }
        frames.push(vec![vec![0]]);
        frames.extend((0..self.schemas.len()).map(|_| vec![]));
        for (address, (schema, tuple)) in rows.iter().enumerate() {
            frames[self.original_components + 1 + schema]
                .push(self.schemas[*schema].frame(address as u64, tuple));
        }
        Ok(frames)
    }
}

pub struct PreparedMessageProof {
    pub bridge: MessageProofBridge,
    pub statement: Statement,
    pub frames: Vec<Vec<Vec<u64>>>,
    pub validation: MessageWitnessReport,
}

/// A bound aggregate execution statement, not a transaction/block validator.
/// `validation.pending_native_checks` must be discharged by the outer verifier.
pub struct PreparedMessageBatchProof {
    pub bridge: MessageProofBridge,
    pub statement: Statement,
    pub claims: Vec<MessageClaim>,
    pub frames: MessageFrames,
    pub validation: MessageBatchReport,
}

/// Validate the original witness before adding any boundary transport frames.
pub fn prepare(
    program: crate::dsl::Program,
    names: &[String],
    witness: MessageWitness,
) -> Result<PreparedMessageProof> {
    let validation = message_witness::validate(&program, names, &witness.claim, &witness.frames)?;
    let original_counts: Result<Vec<_>> = witness
        .frames
        .iter()
        .map(|frames| {
            u32::try_from(frames.len()).map_err(|_| rejected("source visit count overflow"))
        })
        .collect();
    let bridge = MessageProofBridge::new(program.source)?;
    let statement = bridge.statement(&witness.claim, &original_counts?)?;
    let frames = bridge.extend_frames(&witness.claim, witness.frames)?;
    super::validate::local_frames(&bridge.source, &frames)?;
    Ok(PreparedMessageProof {
        bridge,
        statement,
        frames,
        validation,
    })
}

/// Aggregate already generated original witnesses under one fixed source/key.
/// This validates all original locals and the full combined boundary; it never
/// accepts private unfinished endpoints or authenticates native recovery.
pub fn prepare_many(
    program: crate::dsl::Program,
    names: &[String],
    witnesses: Vec<MessageWitness>,
) -> Result<PreparedMessageBatchProof> {
    let mut claims = Vec::with_capacity(witnesses.len());
    let mut frames = Vec::with_capacity(witnesses.len());
    for witness in witnesses {
        claims.push(witness.claim);
        frames.push(witness.frames);
    }
    let validation = message_batch::validate_many(&program, names, &claims, &frames)?;
    let counts = message_batch::counts_by_message(&frames, program.source.components.len())?;
    let bridge = MessageProofBridge::new(program.source)?;
    let statement = bridge.statement_many(&claims, &counts)?;
    let frames = bridge.extend_frames_many(&claims, frames)?;
    super::validate::local_frames(&bridge.source, &frames)?;
    Ok(PreparedMessageBatchProof {
        bridge,
        statement,
        claims,
        frames,
        validation,
    })
}
