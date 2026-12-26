//! Stateless Osaka block execution against one trusted parent.
//!
//! Generate the Rust witnesses with `cargo xtask codegen evm_block`.
//! Use [Input::from_rlp] to split a raw block and provide the pre-state
//! [ExecutionWitness]. Keep [Key] across blocks. The verifier supplies the
//! expected pair of hashes independently of the proof.
pub use evm::block::{ExecutionWitness, Input};
use rcs::{
    Error, Result, Statement, Verifier,
    dsl::build::Program,
    verifier::{Header, Profile},
};
use serde::{Deserialize, Serialize};

/// Decode the hex arrays of an execution witness. State nodes and code
/// preimages can arrive in any order. Headers run from oldest to parent.
pub fn decode_witness(json: &[u8]) -> serde_json::Result<ExecutionWitness> {
    #[derive(Deserialize)]
    struct Hex(#[serde(with = "const_hex::serde")] Vec<u8>);
    #[derive(Deserialize)]
    struct Encoded {
        state: Vec<Hex>,
        codes: Vec<Hex>,
        headers: Vec<Hex>,
    }
    let input: Encoded = serde_json::from_slice(json)?;
    let raw = |v: Vec<Hex>| v.into_iter().map(|h| h.0).collect();
    Ok(ExecutionWitness {
        state: raw(input.state),
        codes: raw(input.codes),
        headers: raw(input.headers),
    })
}

pub struct Key {
    verifier: Verifier,
    entry_paths: Vec<usize>,
    components: usize,
}

/// Only execution counts, the packing layout and the proof travel with
/// this object. The verifier reconstructs the exact public statement.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockProof {
    pub counts: Vec<u32>,
    pub header: Header,
    #[serde(with = "const_hex::serde")]
    pub proof: rcs::Proof,
}

impl Key {
    pub fn build() -> Result<Self> {
        let built = program::Target::build();
        let terms = affine_kernels::extract().map_err(|e| Error::Description(e.to_string()))?;
        built.install_extraction(&terms)?;
        Ok(Self {
            entry_paths: built.paths(built.root).to_vec(),
            components: built.components.len(),
            verifier: Verifier::vspark(&built, Profile::default())?,
        })
    }

    /// Static sizes in the same component order as `BlockProof::counts`.
    /// The program total counts each shared V-SPARK definition once.
    #[cfg(feature = "timings")]
    pub fn program_stats(&self) -> Result<impl Serialize + '_> {
        #[derive(Serialize)]
        struct Stats<'a> {
            total: &'a rcs::verifier::ComponentStats,
            // Static declarations and slice payloads before compiler pooling.
            vspark_bytes: usize,
            components: &'a [rcs::verifier::ComponentStats],
            layout: &'a [rcs::verifier::Component],
        }
        let stats = self.verifier.program_stats()?;
        Ok(Stats {
            total: &stats.total,
            vspark_bytes: witness::vspark::PROGRAM.stats().total_bytes,
            components: &stats.components,
            layout: &self.verifier.program().components,
        })
    }

    /// The DSL splits different branch choices into separate physical
    /// components. Exactly one root path must occur across the entire block.
    fn statement(&self, counts: Vec<u32>, parent: [u8; 32], child: [u8; 32]) -> Result<Statement> {
        if counts.len() != self.components
            || self
                .entry_paths
                .iter()
                .map(|&i| u64::from(counts[i]))
                .sum::<u64>()
                != 1
        {
            return Err(Error::Statement("expected one Osaka block"));
        }
        Ok(Statement {
            counts,
            left: vec![evm::block::statement(parent, child)],
            right: vec![],
            log_inv_rate: 1,
        })
    }

    pub fn verify(&self, parent: [u8; 32], child: [u8; 32], proof: &BlockProof) -> Result<()> {
        let statement = self.statement(proof.counts.clone(), parent, child)?;
        self.verifier
            .verify(&statement, &proof.header, &proof.proof)
    }

    /// Execute the block, construct a proof, and verify it against the two
    /// expected hashes before returning. No precomputed receipt or intermediate
    /// root is an input to the prover.
    #[cfg(feature = "proof")]
    pub fn prove(
        &self,
        parent: [u8; 32],
        child: [u8; 32],
        input: Input,
        workers: usize,
    ) -> Result<BlockProof> {
        self.prove_with_workspace(parent, child, input, workers, None)
    }

    /// Reuse a caller-owned workspace for a stream of blocks. Pass `None`
    /// to release the Mul256 scratch before the later proving stages.
    #[cfg(feature = "proof")]
    pub fn prove_with_workspace(
        &self,
        parent: [u8; 32],
        child: [u8; 32],
        input: Input,
        workers: usize,
        workspace: Option<&mut rcs::ProverWorkspace>,
    ) -> Result<BlockProof> {
        let w = tracing::info_span!("Block witness").in_scope(|| execute(input, workers))?;
        let counts = w
            .components
            .iter()
            .map(|c| {
                u32::try_from(c.count).map_err(|_| Error::Statement("component count overflow"))
            })
            .collect::<Result<_>>()?;
        let statement = self.statement(counts, parent, child)?;
        let program = self.verifier.program();
        let (header, words) = tracing::info_span!("Block packing")
            .in_scope(|| rcs::verifier::pack_wg2(program, &w.components, &w.images.witness))?;
        let proving = tracing::info_span!("Block prover").entered();
        let images = rcs::verifier::Wg2 {
            components: &w.components,
            images: &w.images,
            tuple_bits: &writer::TUPLE_BITS,
        };
        let proof = match workspace {
            Some(ws) => ws.prove_wg2(&self.verifier, &statement, &header, words, images),
            None => self.verifier.prove_wg2(&statement, &header, words, images),
        }?;
        drop(proving);
        drop(w);
        tracing::info_span!("Block verification")
            .in_scope(|| self.verifier.verify(&statement, &header, &proof))?;
        Ok(BlockProof {
            counts: statement.counts,
            header,
            proof,
        })
    }
}

/// Generate the witness for diagnostics. A successful return alone does
/// not establish that the block is valid. Use [Key::verify] for acceptance.
pub fn execute(input: Input, workers: usize) -> Result<writer::Witness> {
    if workers == 0 {
        return Err(Error::Statement("zero witness workers"));
    }
    let (mut state, args) = input
        .seed()
        .map_err(|_| Error::Statement("invalid execution witness inputs"))?;
    std::thread::Builder::new()
        .name("block witness".into())
        .stack_size(128 << 20)
        .spawn(move || {
            let (rows, []) = witness::wg1(&mut state, &args);
            drop(state);
            writer::write(writer::allocate(
                &rows,
                workers,
                &writer::BalancedStaticScheduler,
            ))
        })
        .map_err(|_| Error::Statement("failed to start witness thread"))?
        .join()
        .map_err(|_| Error::Statement("block witness generation failed"))
}
