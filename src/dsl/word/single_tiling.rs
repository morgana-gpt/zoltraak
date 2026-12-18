//! Public packet/statement bridge to the unchanged mixed Rs64 engine.
//!
//! `StockMixedProgram` is an intermediate correctness prototype. The stock
//! engine sends its combined native/Boolean contraction through one bit-view
//! initial tiling and ring switch. It is NOT the proposed endpoint that keeps
//! native word claims separate and ring-switches only Boolean image claims.
//!
//! Every public boundary packet is a constant in the program key. One appended
//! component closes those packets and consumes the actual legacy entry receipt.
//! No private resource, execution cursor or helper is an external producer.
use super::{
    Compiled, invalid,
    link::Boundary,
    single_local::{self, LoweredLocal},
};
use crate::{
    Component, Program, Result, Statement, Verifier,
    description::{FieldAffine, Relation, Tuple, WordSource},
    verifier::{BooleanBackend, Header, Profile},
    word_chiplets::{matrix::AffineWord, permutation::MAX_TUPLE_WORDS},
};
use std::collections::{BTreeMap, BTreeSet};

pub use crate::verifier::raw_single::{RawWordProgram, RawWordProof};

/// Unlike the legacy entry tag 0, this domain always denotes a DSL packet.
const PACKET_DOMAIN: u64 = 0x5a4b_5354_315f_5631;
const RESOURCE_PACKET: u64 = 1;
const CALL_PACKET: u64 = 2;
const ENTRY_MARKER: u64 = 0;

#[derive(Clone, Copy)]
struct Callable {
    id: u64,
    arguments: usize,
    results: usize,
}

fn resource_header(words: usize) -> Result<Vec<u64>> {
    if words == 0 || words > MAX_TUPLE_WORDS {
        return Err(invalid("single-tiling resource packet arity"));
    }
    Ok(vec![PACKET_DOMAIN, RESOURCE_PACKET, words as u64])
}
fn call_header(signature: Callable) -> Result<Vec<u64>> {
    let words = signature
        .arguments
        .checked_add(signature.results)
        .ok_or_else(|| invalid("single-tiling call packet arity overflow"))?;
    if words > MAX_TUPLE_WORDS {
        return Err(invalid("single-tiling call packet arity"));
    }
    Ok(vec![
        PACKET_DOMAIN,
        CALL_PACKET,
        words as u64,
        signature.id,
        signature.arguments as u64,
        signature.results as u64,
    ])
}
fn constant_packet(header: Vec<u64>, fields: impl IntoIterator<Item = u64>) -> Tuple {
    header
        .into_iter()
        .chain(fields)
        .map(WordSource::Constant)
        .collect()
}
fn local_packet(
    local: &LoweredLocal,
    header: Vec<u64>,
    fields: impl IntoIterator<Item = impl std::borrow::Borrow<AffineWord>>,
) -> Result<Tuple> {
    let mut tuple = constant_packet(header, []);
    for field in fields {
        tuple.push(local.tuple_word(field.borrow())?);
    }
    Ok(tuple)
}
fn lookup(
    directory: &BTreeMap<String, Callable>,
    name: &str,
    arguments: usize,
    results: usize,
) -> Result<Callable> {
    let signature = *directory
        .get(name)
        .ok_or_else(|| invalid("single-tiling call has no authenticated local implementation"))?;
    if (signature.arguments, signature.results) != (arguments, results) {
        return Err(invalid("single-tiling callable argument/result arity"));
    }
    Ok(signature)
}

/// Existing mixed arithmetic plus stock whole-opening ring switch; not the
/// final native-word/Boolean-image split endpoint. No secondary tiling is used.
pub struct StockMixedProgram {
    source: Program,
    statement: Statement,
    locals: Vec<LoweredLocal>,
    key: Verifier,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct StockMixedProof {
    pub header: Header,
    pub bytes: crate::Proof,
}

impl StockMixedProgram {
    /// Compile exactly the declared sources and public boundary. Unsupported
    /// local relations reject, including unimplemented accelerator ABIs.
    pub fn new(
        sources: &[Compiled],
        counts: &[u32],
        boundary: &Boundary,
        log_inv_rate: u32,
    ) -> Result<Self> {
        if sources.is_empty() || sources.len() != counts.len() {
            return Err(invalid("single-tiling source/count directory"));
        }
        let wrapper_id = u32::try_from(sources.len())
            .map_err(|_| invalid("single-tiling source identifier overflow"))?;
        let mut names = BTreeSet::new();
        let mut arities = BTreeMap::new();
        for source in sources {
            if !names.insert(&source.source.name) {
                return Err(invalid("single-tiling duplicate source name"));
            }
            if let Some(callable) = &source.callable {
                let arity = (callable.arguments.len(), source.returns.len());
                if let Some(previous) = arities.insert(callable.name.clone(), arity) {
                    if previous != arity {
                        return Err(invalid("single-tiling callable conformations disagree"));
                    }
                }
            }
        }
        let directory: BTreeMap<_, _> = arities
            .into_iter()
            .enumerate()
            .map(|(id, (name, (arguments, results)))| {
                (
                    name,
                    Callable {
                        id: id as u64 + 1,
                        arguments,
                        results,
                    },
                )
            })
            .collect();
        let locals = sources
            .iter()
            .map(single_local::lower)
            .collect::<Result<Vec<_>>>()?;
        let mut components = Vec::with_capacity(sources.len() + 1);
        for (source, local) in sources.iter().zip(&locals) {
            let mut component = local.component.clone();
            if !component.left.is_empty() || !component.right.is_empty() {
                return Err(invalid(
                    "single-tiling local compiler supplied unreserved packet ports",
                ));
            }
            for (destination, ports) in [
                (&mut component.left, &source.sends),
                (&mut component.right, &source.receives),
            ] {
                for fields in ports {
                    destination.push(local_packet(local, resource_header(fields.len())?, fields)?);
                }
            }
            for call in &source.calls {
                let signature = lookup(
                    &directory,
                    &call.callee,
                    call.arguments.len(),
                    call.results.len(),
                )?;
                component.left.push(local_packet(
                    local,
                    call_header(signature)?,
                    call.arguments.iter().chain(&call.results),
                )?);
            }
            if let Some(callable) = &source.callable {
                let signature = lookup(
                    &directory,
                    &callable.name,
                    callable.arguments.len(),
                    source.returns.len(),
                )?;
                component.right.push(local_packet(
                    local,
                    call_header(signature)?,
                    callable.arguments.iter().chain(&source.returns),
                )?);
            }
            components.push(component);
        }
        // This marker is bound by the actual old entry receipt. The public
        // boundary fields themselves are constants, not unconstrained advice.
        let mut wrapper = Component {
            subcircuits: vec![],
            witness_words: 1,
            relation: Relation::FieldR1cs {
                rows: vec![std::array::from_fn(|_| FieldAffine::default())],
            },
            left: vec![],
            right: vec![vec![
                WordSource::Constant(0),
                WordSource::Constant(u64::from(wrapper_id)),
                WordSource::Witness(0),
            ]],
        };
        for (destination, tuples) in [
            (&mut wrapper.left, &boundary.resources.sends),
            (&mut wrapper.right, &boundary.resources.receives),
        ] {
            for fields in tuples {
                destination.push(constant_packet(
                    resource_header(fields.len())?,
                    fields.iter().copied(),
                ));
            }
        }
        for call in &boundary.calls {
            let signature = lookup(
                &directory,
                &call.callee,
                call.arguments.len(),
                call.results.len(),
            )?;
            wrapper.left.push(constant_packet(
                call_header(signature)?,
                call.arguments.iter().chain(&call.results).copied(),
            ));
        }
        components.push(wrapper);
        let source = Program {
            version: crate::PROTOCOL_VERSION,
            entry: wrapper_id,
            components,
        };
        source.validate()?;
        let mut legacy_counts = counts.to_vec();
        legacy_counts.push(1);
        let statement = Statement {
            counts: legacy_counts,
            public_input: vec![ENTRY_MARKER],
            initial_ram: vec![],
            final_ram: vec![],
            read_once: vec![],
            log_inv_rate,
        };
        let key = Verifier::from_rcs(
            &source,
            Profile {
                boolean: BooleanBackend::Rs64,
                ..Default::default()
            },
        )?;
        Ok(Self {
            source,
            statement,
            locals,
            key,
        })
    }
    pub fn source(&self) -> &Program {
        &self.source
    }
    pub fn statement(&self) -> &Statement {
        &self.statement
    }
    pub fn verifier(&self) -> &Verifier {
        &self.key
    }
    /// Includes the original word-native field rows for the separately
    /// proposed Boolean-only ring-switch closure; stock proving does not use it.
    pub fn lowered_locals(&self) -> &[LoweredLocal] {
        &self.locals
    }

    /// Direct source-frame to hybrid-frame permutation; no external values
    /// can be supplied for the synthetic public wrapper.
    pub fn project_frames(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<Vec<Vec<u64>>>> {
        if frames.len() != self.locals.len() {
            return Err(invalid("single-tiling frame directory"));
        }
        let mut projected = Vec::with_capacity(frames.len() + 1);
        for ((frames, local), &count) in frames.iter().zip(&self.locals).zip(&self.statement.counts)
        {
            if frames.len() != count as usize {
                return Err(invalid("single-tiling frame visit count"));
            }
            projected.push(
                frames
                    .iter()
                    .map(|frame| local.project_frame(frame))
                    .collect::<Result<Vec<_>>>()?,
            );
        }
        projected.push(vec![vec![ENTRY_MARKER]]);
        Ok(projected)
    }
    #[cfg(feature = "prover")]
    pub fn prove(&self, frames: &[Vec<Vec<u64>>]) -> Result<StockMixedProof> {
        let frames = self.project_frames(frames)?;
        let (header, words) = crate::verifier::pack_frames(self.key.program(), &frames, vec![])?;
        let bytes = self.key.prove_owned(&self.statement, &header, words)?;
        Ok(StockMixedProof { header, bytes })
    }
    pub fn verify(&self, proof: &StockMixedProof) -> bool {
        self.key
            .verify(&self.statement, &proof.header, &proof.bytes)
    }
}
