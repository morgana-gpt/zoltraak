//! Stateless Osaka block execution against one trusted parent.
//!
//! Generate the Rust witnesses with `cargo xtask codegen evm_block`.
//! Use [Input::from_rlp] to split a raw block and provide the pre-state
//! [ExecutionWitness]. Keep [Key] across blocks. The verifier supplies the
//! expected pair of hashes independently of the proof.
pub use evm::block::{ExecutionWitness, Input};
use rcs::{Error, Result, Statement, Verifier, verifier::Header};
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

/// Read only the block number and execution gas used. The actual header
/// checks are part of execution. Never report these values before verification.
#[cfg(feature = "timings")]
pub fn block_gas(mut header: &[u8]) -> Option<(u64, u64)> {
    use alloy_rlp::{Header, PayloadView, decode_exact};
    let PayloadView::List(fields) = Header::decode_raw(&mut header).ok()? else {
        return None;
    };
    if !header.is_empty() {
        return None;
    }
    Some((
        decode_exact(*fields.get(8)?).ok()?,
        decode_exact(*fields.get(10)?).ok()?,
    ))
}

#[cfg(all(test, feature = "timings"))]
#[test]
fn block_gas_excludes_the_limit_and_blob_gas() {
    for (raw, expected) in [
        (
            include_bytes!("../tests/data/26709514.rlp").as_slice(),
            (26_709_514, 21_000),
        ),
        (
            include_bytes!("../tests/data/blob-limit.rlp").as_slice(),
            (23_000_001, 84_000),
        ),
    ] {
        let alloy_rlp::PayloadView::List(block) =
            alloy_rlp::Header::decode_raw(&mut &raw[..]).unwrap()
        else {
            panic!("expected RLP block");
        };
        assert_eq!(block_gas(block[0]), Some(expected));
    }
    assert_eq!(block_gas(&[0xc0]), None);
    assert_eq!(block_gas(&[0x80]), None);
}

type Previous = Option<Box<writer::Witness>>;

/// Optional WG2 storage for sequential proofs with multiple witness workers.
/// A retained block still contains its witness data. Clear or drop the cache
/// before switching between callers that should not share storage.
#[cfg(feature = "proof")]
pub struct ImageCache {
    limit: usize,
    previous: Previous,
}

#[cfg(feature = "proof")]
impl ImageCache {
    /// Bound bytes held between calls. Large blocks still run normally.
    /// This limit excludes working memory during execution and proving.
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            previous: None,
        }
    }

    /// The boxed witness, including component ranges, and its nine images.
    /// Allocator overhead is excluded.
    pub fn retained_bytes(&self) -> usize {
        self.previous.as_deref().map_or(0, Self::bytes)
    }

    pub fn clear(&mut self) {
        self.previous = None;
    }

    fn bytes(w: &writer::Witness) -> usize {
        use std::mem::size_of_val;
        let v = &w.images;
        size_of_val(w)
            + std::iter::once(&v.witness)
                .chain(&v.boolean)
                .chain(&v.field)
                .chain(&v.permutation)
                .map(|image| size_of_val(image.as_ref()))
                .sum::<usize>()
    }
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
    /// Choose the key source once, independently of timing instrumentation.
    pub fn new() -> Result<Self> {
        #[cfg(feature = "generated-vspark")]
        {
            Self::load()
        }
        #[cfg(not(feature = "generated-vspark"))]
        {
            Self::build()
        }
    }

    #[cfg(feature = "generated-vspark")]
    pub fn load() -> Result<Self> {
        let (verifier, entry_paths) = Verifier::load_vspark(
            prepared::VERIFIER,
            #[cfg(feature = "proof")]
            prepared::PROVER,
        )?;
        Ok(Self {
            components: verifier.program().components.len(),
            verifier,
            entry_paths,
        })
    }

    pub fn build() -> Result<Self> {
        use rcs::{dsl::build::Program, verifier::Profile};
        let built = program::Target::build();
        let terms = affine_kernels::extract().map_err(|e| Error::Description(e.to_string()))?;
        built.install_extraction(&terms)?;
        Ok(Self {
            entry_paths: built.paths(built.root).to_vec(),
            components: built.components.len(),
            #[cfg(feature = "proof")]
            verifier: Verifier::vspark_wg2_only(&built, Profile::default())?,
            #[cfg(not(feature = "proof"))]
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
            vspark_dictionary_bytes: usize,
            vspark_depth: usize,
            linear_layer: rcs::verifier::LinearLayerStats,
            components: &'a [rcs::verifier::ComponentStats],
            layout: &'a [rcs::verifier::Component],
            channels: Vec<rcs::verifier::ChannelStats>,
            // Declared widths of individual sends and receives, including
            // tags and trailing constants, before any 64-bit rounding.
            tuple_bits: Vec<[&'a [usize]; 2]>,
        }
        let stats = self.verifier.program_stats()?;
        let description = &stats.vspark;
        let layout = &self.verifier.program().components;
        let tuple_bits = layout
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if c.keccak || c.mul256 {
                    // These ports are supplied by the verifier. Their
                    // single receive spans the entire fixed image.
                    [&[][..], std::slice::from_ref(&stats.components[i].io_bits)]
                } else {
                    writer::TUPLE_BITS[i]
                }
            })
            .collect();
        Ok(Stats {
            total: &stats.total,
            vspark_bytes: description.total_bytes,
            vspark_dictionary_bytes: description.dictionary_bytes,
            vspark_depth: description.depth,
            linear_layer: self
                .verifier
                .matrix()
                .linear_layer_stats()
                .ok_or_else(|| Error::Description("missing compiled V-SPARK statistics".into()))?,
            components: &stats.components,
            layout,
            channels: self.verifier.channel_stats()?,
            tuple_bits,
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
        self.prove_with_buffers(parent, child, input, workers, workspace, None)
    }

    /// As [Self::prove_with_workspace], optionally reusing the last verified
    /// block's WG2 storage. Every component layout and image is written anew.
    /// Zero workers and invalid seeds leave the cache untouched. After seeding,
    /// failures, one-worker runs and over-limit outputs leave it empty.
    #[cfg(feature = "proof")]
    pub fn prove_with_buffers(
        &self,
        parent: [u8; 32],
        child: [u8; 32],
        input: Input,
        workers: usize,
        workspace: Option<&mut rcs::ProverWorkspace>,
        mut cache: Option<&mut ImageCache>,
    ) -> Result<BlockProof> {
        #[cfg(feature = "timings")]
        let gas = block_gas(&input.header);
        #[cfg(feature = "timings")]
        let pipeline_start = std::time::Instant::now();
        #[cfg(feature = "timings")]
        let to_proof = tracing::info_span!("Block to proof").entered();
        let previous = cache.as_deref_mut().map(|c| &mut c.previous);
        let w = tracing::info_span!("Block witness")
            .in_scope(|| execute_inner(input, workers, previous))?;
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
        #[cfg(feature = "timings")]
        let prover_start = std::time::Instant::now();
        // A reusable witness retains its original allocations. Otherwise
        // transfer ownership so each image can be freed at its last use.
        let (proof, pending) = if let Some(c) = cache
            && workers > 1
            && ImageCache::bytes(&w) <= c.limit
        {
            let images = rcs::verifier::Wg2 {
                components: &w.components,
                images: &w.images,
                tuple_bits: &writer::TUPLE_BITS,
            };
            let proof = match workspace {
                Some(ws) => ws.prove_wg2(&self.verifier, &statement, &header, words, images),
                None => self.verifier.prove_wg2(&statement, &header, words, images),
            }?;
            (proof, Some((c, Box::new(w))))
        } else {
            let images = rcs::verifier::Wg2 {
                components: &w.components,
                images: w.images,
                tuple_bits: &writer::TUPLE_BITS,
            };
            let proof = self
                .verifier
                .prove_wg2_owned(&statement, &header, words, images, workspace)?;
            (proof, None)
        };
        #[cfg(feature = "timings")]
        let prover_seconds = prover_start.elapsed().as_secs_f64();
        drop(proving);
        #[cfg(feature = "timings")]
        drop(to_proof);
        tracing::info_span!("Block verification")
            .in_scope(|| self.verifier.verify(&statement, &header, &proof))?;
        if let Some((cache, w)) = pending {
            cache.previous = Some(w);
        }
        #[cfg(feature = "timings")]
        if let Some((block_number, gas_used)) = gas {
            let pipeline_seconds = pipeline_start.elapsed().as_secs_f64();
            tracing::info!(
                block_number,
                gas_used,
                prover_seconds,
                prover_gas_per_second = gas_used as f64 / prover_seconds,
                pipeline_seconds,
                pipeline_gas_per_second = gas_used as f64 / pipeline_seconds,
                "Verified block throughput"
            );
        }
        Ok(BlockProof {
            counts: statement.counts,
            header,
            proof,
        })
    }
}

// Keep the outer witness timer inclusive of worker startup and teardown.
// The generated code stays identical with and without timing enabled.
macro_rules! phase {
    ($name:literal, $work:expr) => {{
        #[cfg(feature = "timings")]
        let _guard = tracing::info_span!($name).entered();
        $work
    }};
}

mod transactions;

/// Generate the witness for diagnostics. Multiple workers trace and replay
/// signed transactions independently. A single worker or at most one signed
/// transaction uses the serial discovery path. A successful return alone does
/// not establish that the block is valid. Use [Key::verify] for acceptance.
pub fn execute(input: Input, workers: usize) -> Result<writer::Witness> {
    execute_inner(input, workers, None)
}

fn execute_inner(
    input: Input,
    workers: usize,
    previous: Option<&mut Previous>,
) -> Result<writer::Witness> {
    if workers == 0 {
        return Err(Error::Statement("zero witness workers"));
    }
    let (mut state, args) = phase!("Witness seed", input.seed())
        .map_err(|_| Error::Statement("invalid execution witness inputs"))?;
    let previous = previous.and_then(Option::take);
    std::thread::Builder::new()
        .name("block witness".into())
        .stack_size(128 << 20)
        .spawn(move || {
            if workers > 1 {
                return transactions::generate(state, &args, workers, previous);
            }
            drop(previous);
            let (rows, []) = phase!("WG1", witness::wg1(&mut state, &args));
            phase!("Witness state release", drop(state));
            let prepared = phase!(
                "WG2 allocation",
                writer::allocate(&rows, workers, &writer::BalancedStaticScheduler)
            );
            let out = phase!("WG2 write", writer::write(prepared));
            phase!("Witness row release", drop(rows));
            Ok(out)
        })
        .map_err(|_| Error::Statement("failed to start witness thread"))?
        .join()
        .map_err(|_| Error::Statement("block witness generation failed"))?
}
