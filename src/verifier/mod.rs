//! Morglir tiled RCS, revision 0.2. One commitment to compact words and one
//! deferred functional of the fixed eight-channel program tensor.
//!
//! Build a [`Verifier`] once per program. [`Verifier::verify`] makes the
//! final decision. [`Verifier::verify_core`] exposes the obligation for
//! callers that accumulate it with [`Verifier::fold`]. [`Verifier::extract`]
//! specializes the same execution decision to public inputs for evaluation in Lean.
//!
//! A callable Keccak-f receives 25 input and 25 expected output lanes.
//! Each call additionally commits its private 25-lane state after twelve rounds.
//! Both halves reduce through one twelve-level packed chi GKR. Their base
//! round shares challenges with ordinary Boolean and native R1CS and the
//! tuple-product frontier. The initial tiling authenticates the endpoints
//! with the other witness claim in one bit-view ringswitch and WHIR opening.
pub(crate) mod accumulation;
pub use accumulation::{FoldChild, MatrixPair};
pub mod component;
mod execution;
mod extract;
pub use extract::ExtractedVerifier;
#[cfg(feature = "bitz")]
mod bitz;
#[cfg(feature = "prover")]
mod entries;
mod keccak;
mod matrices;
mod native;
mod opening;
pub use matrices::Matrices;
#[cfg(feature = "prover")]
pub use matrices::{ExperimentalBooleanMatrixEvaluation, ExperimentalBooleanMatrixPlanStatistics};
mod program;
pub(crate) mod protocol;
#[cfg(feature = "prover")]
pub(crate) mod prover;
#[cfg(feature = "prover")]
pub use prover::pack_frames;
#[cfg(feature = "axis-bench")]
pub use prover::axis_bench;
pub(crate) mod product;
mod quadratic;
mod rmfe;
pub(crate) mod round_matrix;
mod rs64;
pub use round_matrix::RoundMatrixClaim;
pub(crate) mod shape;
mod sumcheck;
mod tensor;
mod tiling;
pub(crate) mod trace;
pub(crate) use tiling::basis_power;
#[cfg(feature = "prover")]
pub(crate) use tiling::word_basis as tiling_basis;
#[cfg(feature = "prover")]
pub(crate) mod whir_trace;

use std::ops::ControlFlow::Continue;

/// Control flow for proof verification. Break rejects the proof.
pub type Verification<T> = std::ops::ControlFlow<(), T>;

/// The native verifier decision.
pub type Predicate = bool;

use crate::{Digest, E, Proof, Statement, transcript::grinding_bits};
use native::ExecutionProof;
use protocol::Transcript;
pub use shape::{
    BooleanBackend, Channel, Component, Entry, Header, Interval, Profile, Program, ProgramShape,
    SparseProgram, Tile, View,
};
pub use tensor::{Accumulator, TemplateClaim};
#[derive(Clone, Debug)]
pub struct ChildObligations {
    pub tensor: TemplateClaim,
    pub keccak: Vec<RoundMatrixClaim>,
}
pub struct Verifier {
    program: Program,
    id: Digest,
    #[cfg(feature = "prover")]
    entries: std::sync::OnceLock<entries::ProverSupport>,
    #[cfg(feature = "prover")]
    maps: std::sync::OnceLock<prover::PreparedMaps>,
    #[cfg(feature = "prover")]
    fold_matrices: std::sync::OnceLock<prover::FoldMatrices>,
}
fn query<T: Transcript>(t: &mut T, n: usize) -> Verification<Vec<T::F>> {
    t.grind_check(grinding_bits(n as u128))?;
    Continue(t.samples(n))
}
impl Verifier {
    /// Compile an RCS key, retaining its validated construction support for
    /// proving when enabled. Verification still uses only the authoritative graph.
    pub fn from_rcs(source: &crate::Program, profile: Profile) -> crate::Result<Self> {
        Self::from_sparse(SparseProgram::from_rcs(source, profile)?)
    }

    /// Consume one sparse construction input to build both the authoritative
    /// graph and its private prover support cache. No external cache is accepted.
    pub fn from_sparse(sparse: SparseProgram) -> crate::Result<Self> {
        #[cfg(feature = "prover")]
        let program = tracing::info_span!("Matrix graph compilation")
            .in_scope(|| sparse.compile_ref())?;
        #[cfg(not(feature = "prover"))]
        let program = sparse.compile_ref()?;
        #[cfg(not(feature = "prover"))]
        drop(sparse);
        #[cfg(feature = "prover")]
        let key = tracing::info_span!("Matrix graph validation and identity")
            .in_scope(|| Self::new(program));
        #[cfg(not(feature = "prover"))]
        let key = Self::new(program);
        #[cfg(feature = "prover")]
        {
            // Compile first, without normalizing the graph construction input:
            // canonical support is a cache and must not change graph identity.
            let keccak = key.program.components.iter().position(|component| component.keccak);
            let support = tracing::info_span!("Sparse support normalization")
                .in_scope(|| entries::from_sparse(sparse.tensor, keccak));
            let support = entries::ProverSupport::new(support, key.program.components.len());
            key.entries.set(support).unwrap_or_else(|_| unreachable!("fresh sparse-support cache"));
        }
        Ok(key)
    }

    pub fn new(program: Program) -> Self {
        program.validate().unwrap_or_else(|error| {
            crate::error::must_not_happen(crate::ErrorPath::Description, error)
        });
        let id = program.identity().unwrap_or_else(|error| {
            crate::error::must_not_happen(crate::ErrorPath::Description, error)
        });
        Self {
            program,
            id,
            #[cfg(feature = "prover")]
            entries: Default::default(),
            #[cfg(feature = "prover")]
            maps: Default::default(),
            #[cfg(feature = "prover")]
            fold_matrices: Default::default(),
        }
    }
    #[cfg(feature = "prover")]
    fn prover_support(&self) -> &entries::ProverSupport {
        self.entries.get_or_init(|| {
            entries::ProverSupport::new(entries::expand(&self.program), self.program.components.len())
        })
    }
    #[cfg(feature = "prover")]
    fn entry_slice(&self) -> &[Entry] {
        self.prover_support().entries()
    }
    #[cfg(feature = "prover")]
    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entry_slice().iter()
    }
    /// Explicit runtime experiment: prepare a private Boolean ALL-root level
    /// plan. The program identity, serialization and verification are unchanged.
    /// Parallel mode requires a nonnested caller; native and slot groups remain serial.
    #[cfg(feature = "prover")]
    pub fn set_experimental_boolean_matrix_evaluation(&mut self, mode: ExperimentalBooleanMatrixEvaluation) -> crate::Result<()> {
        self.program.matrices.set_experimental_boolean_evaluation(mode)
    }
    #[cfg(feature = "prover")]
    pub fn experimental_boolean_matrix_plan_statistics(&self) -> Option<ExperimentalBooleanMatrixPlanStatistics> {
        self.program.matrices.experimental_boolean_plan_statistics()
    }
    pub fn program(&self) -> &Program {
        &self.program
    }
    pub fn program_id(&self) -> Digest {
        self.id
    }
    /// The key's tensor on channel, low/high row, source and component axes.
    pub fn tensor_description(
        &self,
    ) -> (
        &crate::recursive_tensor::Description,
        crate::recursive_tensor::NodeId,
    ) {
        self.program.matrices.description()
    }
    /// Check the execution proof and its fixed graph functional.
    #[must_use]
    pub fn verify(&self, statement: &Statement, header: &Header, proof: &Proof) -> Predicate {
        let Continue(claim) = self.verify_core(statement, header, proof) else {
            return false;
        };
        self.decide_fresh(&claim)
    }
    /// Authenticate the witness and return the tensor equality that still needs a decision.
    pub fn verify_core(
        &self,
        statement: &Statement,
        header: &Header,
        proof: &Proof,
    ) -> Verification<TemplateClaim> {
        Continue(self.child_obligations(statement, header, proof)?.tensor)
    }
    /// Recovers the twelve round-matrix evaluations for an honest child's advice.
    pub fn child_obligations(
        &self,
        statement: &Statement,
        header: &Header,
        proof: &Proof,
    ) -> Verification<ChildObligations> {
        Continue(
            ExecutionProof::new(self, statement, header, proof)?
                .checked(None)?
                .0,
        )
    }
    /// Verifies the proof conditional on T and the returned K obligations.
    pub fn defer_child(
        &self,
        statement: &Statement,
        header: &Header,
        proof: &Proof,
        advice: &[E],
    ) -> Verification<ChildObligations> {
        Continue(
            ExecutionProof::new(self, statement, header, proof)?
                .checked(Some(advice))?
                .0,
        )
    }
}
