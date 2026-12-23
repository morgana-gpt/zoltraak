use super::XmssRoot as Application;
use super::*;
use crate::verifier::round_matrix::ChildTrace;
use crate::verifier::{FoldChild, prover::pack_recursive_frames};
#[path = "../aggregate/prove/replay.rs"]
mod replay;
pub(super) use replay::ChildWitness;
use replay::{Frames, Replay, append};

impl XmssRoot {
    fn empty_frames(&self) -> Frames {
        vec![vec![]; self.outer.program().components.len()]
    }

    fn reduce_child<'a>(
        &self,
        node: &'a NodeProof,
        ordinal: usize,
    ) -> Result<(Frames, FoldChild, Replay<'a>)> {
        let mut out = self.empty_frames();
        let key = self.verifier.program_id();
        if node.statement.log_inv_rate as usize != self.rate {
            return Err(Error::Statement("child WHIR rate differs from program key"));
        }
        let inherited = self.verifier.empty_matrix_pair()?;
        let rows = &node.statement.left;
        if !node.statement.right.is_empty()
            || rows.is_empty()
            || rows
                .iter()
                .any(|r| r.len() != 10 || r[..2] != [0, ENTRY as u64])
        {
            return Err(Error::Statement("standalone XMSS public tuples"));
        }
        let mut trace = ChildTrace::default();
        let fresh =
            self.verifier
                .trace_child(&node.statement, &node.header, &node.proof, &mut trace)?;
        let args = [&[ordinal as u64, rows.len() as u64][..], &key.words()].concat();
        self.intake
            .run(&args, &[], |_, _| unreachable!())?
            .0
            .emit(fold::END, &mut out);
        self.layers
            .frames(&mut out, ordinal, &trace, &fresh.keccak)?;
        let (cap, ood) = self.sponge.frames(&mut out, ordinal, key, node, &trace)?;
        let headers = self.heading.frames(&mut out, ordinal, node)?;
        let replay = Replay {
            node,
            headers,
            trace,
            cap,
            ood,
        };
        self.rows.frames(&mut out, ordinal, rows, &replay.headers)?;
        Ok((out, FoldChild { inherited, fresh }, replay))
    }

    /// Generate one public root proof from sixteen independent leaf proofs.
    pub fn prove(&self, nodes: &[NodeProof; FAN_IN]) -> Result<RootProof> {
        let reductions = parallel::map_collect(FAN_IN, |i| self.reduce_child(&nodes[i], i));
        let mut frames = self.empty_frames();
        let mut children = Vec::with_capacity(FAN_IN);
        let mut replays = Vec::with_capacity(FAN_IN);
        for run in reductions {
            let (piece, child, replay) = run?;
            append(&mut frames, piece);
            children.push(child);
            replays.push(replay);
        }
        let proof = self.verifier.prove_child_fold(&children)?;
        let inner = self.verifier.fold_children(&children, &proof)?;
        append(
            &mut frames,
            self.fold
                .frames(&self.verifier, &children, &proof, &inner)?,
        );
        for pieces in self.segment_suffixes(&replays, &children)? {
            for piece in pieces {
                append(&mut frames, piece);
            }
        }
        let groups: [Vec<Claim>; FAN_IN] = std::array::from_fn(|i| {
            nodes[i]
                .statement
                .left
                .iter()
                .map(|r| r[2..].try_into().unwrap())
                .collect()
        });
        let counts = frames
            .iter()
            .map(|v| u32::try_from(v.len()).map_err(|_| Error::Statement("root frame count")))
            .collect::<Result<_>>()?;
        let statement = self.statement(groups.each_ref().map(Vec::as_slice), &inner, counts)?;
        let hash_blocks = merkle::group_hash_inputs(&mut frames)?;
        let (header, words) = pack_recursive_frames(self.outer.program(), &frames, hash_blocks)?;
        let images = self.images.generate(&frames);
        drop(frames);
        let tuples = self.images.tuples();
        let proof = self
            .outer
            .prove_wg2(&statement, &header, words, images.view(&tuples))?;
        Ok(RootProof {
            counts: statement.counts,
            header,
            proof,
            inner,
        })
    }
}
