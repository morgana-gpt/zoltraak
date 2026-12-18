//! Link mandatory DSL resource tuples and explicit callable receipts.
//!
//! A resource tuple preserves every source coordinate, including its channel.
//! A call receipt binds a callable's logical arguments AND returned results;
//! other physical inputs remain advice. Several checked source conformations
//! may implement the same callable. Public boundaries are statement data.
//!
//! This establishes finite tuple matching together with local chiplet
//! relations. It does not establish RAM/KV laws, reachability, call termination
//! or equivalence to a deterministic source program. In particular, recursive
//! call specifications still need a well-founded implementation obligation.
use super::{Compiled, invalid};
use crate::{
    Result,
    word_chiplets::{
        permutation::{
            ComponentPorts, MAX_TUPLE_WORDS, PermutationPlan, PublicTuple, SchemaId, Side,
            TuplePort, TupleSchema,
        },
        protocol::WordProgram,
        tiling::ChipletId,
    },
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// Resource schemas are identified by exact arity (1..=1024). The high bit
// separates callable receipt schemas, assigned in sorted callable-name order.
const CALLABLE_SCHEMA_BIT: u64 = 1 << 63;
const PERMUTATION_SIDES: [ChipletId; 2] = [ChipletId(3), ChipletId(4)];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceBoundary {
    pub sends: Vec<Vec<u64>>,
    pub receives: Vec<Vec<u64>>,
}

/// One public invocation, with both arguments and expected results fixed by
/// the verifier's statement. This is not an unproved private external callee.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicCall {
    pub callee: String,
    pub arguments: Vec<u64>,
    pub results: Vec<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boundary {
    pub resources: ResourceBoundary,
    pub calls: Vec<PublicCall>,
}

#[derive(Clone, Copy)]
struct CallableSchema {
    id: SchemaId,
    arguments: usize,
    results: usize,
}

fn resource_schema(arity: usize) -> Result<SchemaId> {
    if arity == 0 || arity > MAX_TUPLE_WORDS {
        return Err(invalid("word resource boundary tuple arity"));
    }
    Ok(SchemaId(arity as u64))
}

/// Compile all declared interfaces into the existing permutation adapter.
/// No read/write component, inferred call argument, or private boundary is
/// introduced. Zero-valued resource tuples remain real mandatory tuples.
pub fn program(sources: &[Compiled], counts: &[u32], boundary: &Boundary) -> Result<WordProgram> {
    if sources.is_empty() || sources.len() != counts.len() {
        return Err(invalid("word linked source/count directory"));
    }
    let mut names = BTreeSet::new();
    let mut callable_arities = BTreeMap::new();
    let mut resource_arities = BTreeSet::new();
    for source in sources {
        if !names.insert(&source.source.name) {
            return Err(invalid("duplicate linked word source"));
        }
        for tuple in source.sends.iter().chain(&source.receives) {
            resource_schema(tuple.len())?;
            resource_arities.insert(tuple.len());
        }
        if let Some(callable) = &source.callable {
            let arity = (callable.arguments.len(), source.returns.len());
            if let Some(previous) = callable_arities.insert(callable.name.clone(), arity) {
                if previous != arity {
                    return Err(invalid("linked callable conformations disagree on arity"));
                }
            }
        }
    }
    for tuple in boundary
        .resources
        .sends
        .iter()
        .chain(&boundary.resources.receives)
    {
        resource_schema(tuple.len())?;
        resource_arities.insert(tuple.len());
    }
    let directory: BTreeMap<_, _> = callable_arities
        .into_iter()
        .enumerate()
        .map(|(index, (name, (arguments, results)))| {
            (
                name,
                CallableSchema {
                    id: SchemaId(CALLABLE_SCHEMA_BIT | index as u64),
                    arguments,
                    results,
                },
            )
        })
        .collect();
    let lookup = |name: &str, arguments: usize, results: usize| -> Result<CallableSchema> {
        let signature = directory
            .get(name)
            .ok_or_else(|| invalid("linked call has no local authenticated implementation"))?;
        if signature.arguments != arguments || signature.results != results {
            return Err(invalid("linked callable argument/result arity"));
        }
        Ok(*signature)
    };
    let mut schemas: Vec<_> = resource_arities
        .into_iter()
        .map(|words| TupleSchema {
            id: SchemaId(words as u64),
            words: words as u16,
        })
        .collect();
    schemas.extend(directory.values().map(|signature| TupleSchema {
        id: signature.id,
        words: (signature.arguments + signature.results) as u16,
    }));
    let components = sources
        .iter()
        .map(|source| {
            let mut tuples = Vec::new();
            for (side, ports) in [
                (Side::Send, &source.sends),
                (Side::Receive, &source.receives),
            ] {
                for fields in ports {
                    tuples.push(TuplePort {
                        side,
                        schema: resource_schema(fields.len())?,
                        fields: fields.clone(),
                    });
                }
            }
            for call in &source.calls {
                let signature = lookup(&call.callee, call.arguments.len(), call.results.len())?;
                tuples.push(TuplePort {
                    side: Side::Send,
                    schema: signature.id,
                    fields: call
                        .arguments
                        .iter()
                        .chain(&call.results)
                        .cloned()
                        .collect(),
                });
            }
            if let Some(callable) = &source.callable {
                let signature = lookup(
                    &callable.name,
                    callable.arguments.len(),
                    source.returns.len(),
                )?;
                tuples.push(TuplePort {
                    side: Side::Receive,
                    schema: signature.id,
                    fields: callable
                        .arguments
                        .iter()
                        .chain(&source.returns)
                        .cloned()
                        .collect(),
                });
            }
            Ok(ComponentPorts {
                witness_words: source.witness_words() as u32,
                tuples,
            })
        })
        .collect::<Result<_>>()?;
    let mut public = [Vec::new(), Vec::new()];
    for (side, tuples) in [
        (Side::Send, &boundary.resources.sends),
        (Side::Receive, &boundary.resources.receives),
    ] {
        for fields in tuples {
            public[side.index()].push(PublicTuple {
                schema: resource_schema(fields.len())?,
                fields: fields.clone(),
            });
        }
    }
    for call in &boundary.calls {
        let signature = lookup(&call.callee, call.arguments.len(), call.results.len())?;
        public[Side::Send.index()].push(PublicTuple {
            schema: signature.id,
            fields: call
                .arguments
                .iter()
                .chain(&call.results)
                .copied()
                .collect(),
        });
    }
    let images = sources
        .iter()
        .map(Compiled::images)
        .collect::<Result<_>>()?;
    let plan = PermutationPlan::new(
        schemas,
        components,
        counts.to_vec(),
        public,
        PERMUTATION_SIDES,
    )?;
    WordProgram::new_with_permutation(images, counts.to_vec(), plan)
}
