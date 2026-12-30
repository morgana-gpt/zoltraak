//! Bind a typed admitted-message boundary to the native backend's read-once rows.
//! The source program/key is supplied independently; this adapter does not
//! certify an arbitrary replacement program as an EVM implementation.
use super::message_witness::{self, MessageClaim, MessageWitness, MessageWitnessReport};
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

fn excludes_read_once(word: &WordSource) -> bool {
    // One fixed differing bit proves this entire affine word cannot equal2,
    // even when other bits select between private protocol tags (e.g.29/31).
    (0..64).any(|bit| {
        let expression = word.bit(bit);
        expression.terms.is_empty() && expression.constant != (2u64 >> bit & 1 != 0)
    })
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
}

impl MessageProofBridge {
    pub fn new(mut source: crate::Program) -> Result<Self> {
        source.validate()?;
        let original_components = source.components.len();
        let mut tuple_width = 46;
        for (id, component) in source.components.iter().enumerate() {
            for port in component.left.iter().chain(&component.right) {
                tuple_width = tuple_width.max(port.len());
                // Short records are zero at word nine. A long record must be
                // statically disjoint from the public read-once tag.
                if port.len() > 9 && !excludes_read_once(&port[0]) {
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
            .extend(SCHEMAS.iter().map(|schema| schema.component(tuple_width)));
        source.validate()?;
        Ok(Self {
            source,
            original_components,
            tuple_width,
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
        SCHEMAS.iter().map(|s| s.name)
    }

    fn public_rows(&self, claim: &MessageClaim) -> Result<Vec<(usize, Vec<u64>)>> {
        let mut rows = Vec::new();
        for (direction, tuples) in [(0, claim.initial_boundary()?), (1, claim.final_boundary()?)] {
            for tuple in tuples {
                let schema = SCHEMAS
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
        if original_counts.len() != self.original_components {
            return Err(rejected("source count vector width"));
        }
        let mut counts = original_counts.to_vec();
        counts.push(1);
        counts.extend([0; SCHEMAS.len()]);
        let mut read_once = Vec::new();
        for (schema, mut tuple) in self.public_rows(claim)? {
            counts[self.original_components + 1 + schema] = counts
                [self.original_components + 1 + schema]
                .checked_add(1)
                .ok_or_else(|| rejected("transport count overflow"))?;
            tuple.resize(self.tuple_width, 0);
            let mut row = vec![SCHEMAS[schema].direction];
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
        mut frames: Vec<Vec<Vec<u64>>>,
    ) -> Result<Vec<Vec<Vec<u64>>>> {
        if frames.len() != self.original_components {
            return Err(rejected("source frame table width"));
        }
        frames.push(vec![vec![0]]);
        frames.extend((0..SCHEMAS.len()).map(|_| vec![]));
        for (address, (schema, tuple)) in self.public_rows(claim)?.iter().enumerate() {
            frames[self.original_components + 1 + schema]
                .push(SCHEMAS[*schema].frame(address as u64, tuple));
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
