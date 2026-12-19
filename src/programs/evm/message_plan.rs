//! Execute an explicit witness recipe against the compiled EVM component table.
//! A plan chooses conformations and supplies advice; it is not an EVM interpreter.
//! Acceptance comes from the actual local relations and the complete typed claim.
use super::witness::{execute::timing, provider_deferred::RetainedTrieFrames};
use super::{
    copy, declarations, exponentiation, hash_precompiles, hash_slices, integers,
    message_witness::{self, MessageClaim, MessageWitness, MessageWitnessReport},
    modexp, modexp_engine, root_auxiliary, root_public, trie_accounts,
};
use crate::dsl::Program;
use crate::{Error, ErrorPath, ErrorType, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessagePlan {
    pub claim: MessageClaim,
    pub steps: Vec<PlannedStep>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedStep {
    /// A later step with the same key replaces its earlier frames. This lets
    /// the producer finalize declaration timestamps without duplicating work.
    pub replacement_key: Option<String>,
    pub operation: Operation,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Kernel {
        component: String,
        /// Exact raw ABI, including the appended previous-frontier scalar for
        /// journal-head receivers. Recipes supply advice; the component guard
        /// and full typed permutation closure authenticate its chronology.
        inputs: Vec<u64>,
    },
    Copy {
        job: copy::CopyJob,
    },
    ScratchDeclarations {
        job: declarations::ScratchDeclarationJob,
    },
    Hash {
        job: hash_slices::HashJob,
    },
    HashPrecompile {
        job: hash_precompiles::HashPrecompileJob,
    },
    ModexpPrecompile {
        job: modexp::AdmissionJob,
    },
    Exponentiation {
        job: exponentiation::ExponentiationJob,
    },
    RootPublic {
        job: root_public::RootPublicJob,
    },
    TrieAccounts {
        job: trie_accounts::AccountTraversalJob,
    },
    RootAuxiliary {
        job: root_auxiliary::RootAuxiliaryJob,
    },
}

pub struct MessageExecution {
    pub witness: MessageWitness,
    pub report: MessageWitnessReport,
}

fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason.into())
}

/// Regenerate physical frames rather than importing frames from another key or
/// layout. Only the last recipe for an explicitly named replacement key is retained.
pub fn execute(program: &Program, names: &[String], plan: MessagePlan) -> Result<MessageExecution> {
    execute_with_retained_provider(program, names, plan, None)
}

/// Only the canonical deferred producer can construct this private, same-
/// Program piece. Public plans still regenerate every untrusted operation.
/// The actual retained frames receive the same local and final global checks.
pub(crate) fn execute_with_retained_provider(
    program: &Program,
    names: &[String],
    plan: MessagePlan,
    mut retained_provider: Option<RetainedTrieFrames<'_>>,
) -> Result<MessageExecution> {
    let _timing = timing::span("final_typed_replay_inclusive");
    if let Some(retained) = &retained_provider {
        retained.check_binding(program, &plan.claim)?;
        if plan.steps.iter().filter(|step| retained.follows(step)).count() != 1
            || plan.steps.iter().any(|step| {
                step.replacement_key.as_deref() == Some("trie-provider")
            })
        {
            return Err(invalid("retained trie needs one exact selector and no replayed provider"));
        }
    }
    let mut piece_by_key = BTreeMap::<String, usize>::new();
    let mut pieces = Vec::new();
    for (index, step) in plan.steps.into_iter().enumerate() {
        let insert_provider = retained_provider
            .as_ref()
            .is_some_and(|piece| piece.follows(&step));
        timing::add("replay_steps", 1);
        let operation_timing = timing::span("replay_operation_regeneration_inclusive_nested");
        let frames = (|| {
            Ok(match step.operation {
                Operation::Kernel { component, inputs } => {
                    let id = names
                        .iter()
                        .position(|name| name == &component)
                        .ok_or_else(|| invalid(format!("unknown component {component}")))?;
                    program
                        .run(id as u32, &inputs, |_, site, context, count| {
                            integers::witness_advice(site, context, count)
                        })?
                        .frames
                }
                Operation::Copy { job } => copy::execute(program, names, job)?.frames,
                Operation::ScratchDeclarations { job } => {
                    let frames = declarations::execute(program, names, &job)?.frames;
                    timing::generated_words("replay_scratch_generated_frame_words", &frames);
                    frames
                }
                Operation::Hash { job } => hash_slices::execute(program, names, job)?.frames,
                Operation::HashPrecompile { job } => {
                    hash_precompiles::execute(program, names, job)?.frames
                }
                Operation::ModexpPrecompile { job } => {
                    modexp_engine::execute(program, names, job)?.frames
                }
                Operation::Exponentiation { job } => {
                    exponentiation::execute(program, names, job)?.frames
                }
                Operation::RootPublic { job } => root_public::execute(program, names, job)?.frames,
                Operation::TrieAccounts { job } => {
                    trie_accounts::execute(program, names, job)?.frames
                }
                Operation::RootAuxiliary { job } => {
                    let frames = root_auxiliary::execute(program, names, job)?.frames;
                    timing::generated_words("replay_auxiliary_generated_frame_words", &frames);
                    frames
                }
            })
        })()
        .map_err(|error: Error| invalid(format!("message recipe step {index}: {error}")))?;
        drop(operation_timing);
        // Check even superseded pieces: a failed kernel is not a valid recipe.
        {
            let _timing = timing::span("replay_piece_local_check_nested");
            super::validate::local_frames(&program.source, &frames)?;
        }
        if let Some(key) = step.replacement_key {
            if let Some(&position) = piece_by_key.get(&key) {
                pieces[position] = frames;
                continue;
            }
            piece_by_key.insert(key, pieces.len());
        }
        pieces.push(frames);
        if insert_provider {
            // This is the original selector -> trie order, before any later
            // declarations. Moving the Vecs does not replay or clone the pool.
            let frames = retained_provider
                .take()
                .ok_or_else(|| invalid("retained trie piece was consumed twice"))?
                .into_frames(program, &plan.claim)?;
            {
                let _timing = timing::span("replay_piece_local_check_nested");
                super::validate::local_frames(&program.source, &frames)?;
            }
            timing::add("retained_trie_pieces", 1);
            timing::generated_words("retained_trie_frame_words", &frames);
            pieces.push(frames);
        }
    }
    if retained_provider.is_some() {
        return Err(invalid("retained trie selector was not consumed"));
    }
    let frames = {
        let _timing = timing::span("replay_frame_merge_nested");
        let mut frames = vec![vec![]; program.source.components.len()];
        for piece in pieces {
            for (destination, mut source) in frames.iter_mut().zip(piece) {
                destination.append(&mut source);
            }
        }
        frames
    };
    let report = {
        let _timing = timing::span("final_message_validation_inclusive_nested");
        message_witness::validate(program, names, &plan.claim, &frames)?
    };
    Ok(MessageExecution {
        witness: MessageWitness {
            claim: plan.claim,
            frames,
        },
        report,
    })
}
