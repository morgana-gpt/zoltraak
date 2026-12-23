use super::*;
use crate::verifier::prover::{Wg2, wg2_frames};
use crate::verifier::{FoldChild, Header, prover::pack_recursive_frames};
mod scheduled;
mod witness;

use super::AggregateProgram as Application;
mod replay;
pub(super) use replay::ChildWitness;
use replay::{Frames, Replay};

/// The order of these witnesses is the order of the contiguous ranges.
pub enum Segment<'a> {
    Singleton,
    Child(&'a NodeProof),
}

/// Witnesses for the recursive part of a node. Preparing them runs the native
/// counterpart of the child reductions and invokes the fold prover once.
pub struct PreparedChildren {
    pub ranges: Vec<std::ops::Range<usize>>,
    /// Each block carries 18 consecutive word positions and 17 message words.
    pub headers: Vec<Vec<[u64; 35]>>,

    pub output: MatrixPair,
    /// Entry, child verification, folding and authenticated opening frames.
    pub execution_frames: Vec<Vec<Vec<u64>>>,
}

impl AggregateProgram {
    pub fn prepare_children(
        &self,
        pairs: &[Claim],
        segments: &[Segment<'_>],
    ) -> Result<PreparedChildren> {
        let _span = tracing::info_span!("Recursive witness preparation").entered();
        scheduled::prepare(self, pairs, segments)
    }

    /// Borrow both WG2 allocations in registry order. The shared Keccak calls
    /// have already been packed into the commitment.
    pub fn prove_packed(
        &self,
        statement: Statement,
        header: Header,
        words: Vec<u64>,
        prepared: &PreparedChildren,
        wg2: Wg2<'_>,
    ) -> Result<NodeProof> {
        if wg2.components.len() != partition::ROOT
            || prepared.execution_frames.len() != self.verifier.program().components.len()
        {
            return Err(Error::Statement("recursive WG2 component count"));
        }
        let recursive = self
            .images
            .generate(&prepared.execution_frames[partition::ROOT..]);
        let tuples = self.images.tuples();
        let proof = self.verifier.prove_wg2_parts(
            &statement,
            &header,
            words,
            &[wg2, recursive.view(&tuples)],
        )?;
        Ok(NodeProof {
            statement,
            header,
            proof,
        })
    }

    /// Pack the phase witnesses into the tiled commitment consumed by the prover.
    pub fn pack_prepared(
        &self,
        pairs: &[Claim],
        prepared: &PreparedChildren,
        wg2: Wg2<'_>,
        log_inv_rate: u32,
    ) -> Result<(Statement, Header, Vec<u64>)> {
        let _span = tracing::info_span!("Recursive witness packing").entered();
        let n = u32::try_from(pairs.len())
            .map_err(|_| Error::Statement("too many aggregate signature rows"))?;
        let len = self.verifier.program().components.len();
        if prepared.execution_frames.len() != len
            || wg2.components.len() != partition::ROOT
            || !matches!(log_inv_rate, 1 | 2)
        {
            return Err(Error::Statement("aggregate frame layout or rate"));
        }
        let mut frames = wg2_frames(wg2.components, &wg2.images.witness)?;
        frames.resize_with(len, Vec::new);
        for (rows, more) in frames.iter_mut().zip(&prepared.execution_frames) {
            rows.extend(more.iter().map(Vec::as_slice));
        }
        let public = public_input(self.verifier.program_id(), n, &prepared.output);
        let mut left = vec![[vec![0, ENTRY.into()], public].concat()];
        left.extend(
            pairs
                .iter()
                .enumerate()
                .map(|(i, c)| [&[2, i as u64][..], c].concat()),
        );
        let statement = Statement {
            left,
            right: vec![],
            log_inv_rate,
            counts: frames
                .iter()
                .map(|rows| {
                    u32::try_from(rows.len())
                        .map_err(|_| Error::Statement("aggregate component count"))
                })
                .collect::<Result<_>>()?,
        };
        let hash_blocks = merkle::group_hash_inputs(&mut frames)?;
        let (header, words) = pack_recursive_frames(self.verifier.program(), &frames, hash_blocks)?;
        Ok((statement, header, words))
    }
}
