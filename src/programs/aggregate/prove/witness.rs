use super::*;
use crate::verifier::round_matrix::ChildTrace;
use std::ops::Range;

impl AggregateProgram {
    pub(super) fn empty_frames(&self) -> Frames {
        vec![vec![]; self.verifier.program().components.len()]
    }

    pub(super) fn reduce_child<'a>(
        &self,
        pairs: &[Claim],
        node: &'a NodeProof,
        range: Range<usize>,
        ordinal: usize,
    ) -> Result<(Frames, FoldChild, Replay<'a>)> {
        let mut out = self.empty_frames();
        let key = self.verifier.program_id();
        if node.statement.log_inv_rate as usize != CHILD_LOG_INV_RATE {
            return Err(Error::Statement("child WHIR rate differs from program key"));
        }
        let inherited = read_output(&self.verifier, &node.statement)?;
        if !pairs[range.clone()]
            .iter()
            .map(Claim::as_slice)
            .eq(node.statement.left[1..].iter().map(|r| &r[2..]))
        {
            return Err(Error::Statement("child public rows differ from its range"));
        }
        let mut trace = ChildTrace::default();
        let fresh =
            self.verifier
                .trace_child(&node.statement, &node.header, &node.proof, &mut trace)?;
        self.intake.frames(&mut out, range, ordinal, node)?;
        self.layers
            .frames(&mut out, ordinal, &trace, &fresh.keccak)?;
        let (cap, ood) = self.sponge.frames(&mut out, ordinal, key, node, &trace)?;
        let headers = self.heading.frames(&mut out, ordinal, node)?;
        Ok((
            out,
            FoldChild { inherited, fresh },
            Replay {
                headers,
                node,
                trace,
                cap,
                ood,
            },
        ))
    }
}
