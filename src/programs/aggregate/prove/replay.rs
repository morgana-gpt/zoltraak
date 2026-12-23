//! Shared host scheduling for the two recursive programs. Each reduction
//! produces the trace used by the circuit witness, including authenticated
//! openings. A successful native reduction alone never proves a child.
use super::*;
use crate::verifier::round_matrix::ChildTrace;

pub(in super::super) struct ChildWitness<'a> {
    pub app: &'a Application,
    pub ordinal: usize,
    pub node: &'a NodeProof,
    pub trace: &'a crate::verifier::round_matrix::ChildTrace,
    pub claims: &'a FoldChild,
}

pub(super) type Frames = Vec<Vec<Vec<u64>>>;

pub(super) fn append(out: &mut [Vec<Vec<u64>>], frames: Frames) {
    for (dest, mut rows) in out.iter_mut().zip(frames) {
        if dest.is_empty() {
            *dest = rows;
        } else {
            dest.append(&mut rows);
        }
    }
}

pub(super) struct Replay<'a> {
    pub node: &'a NodeProof,
    pub headers: Vec<[u64; 35]>,
    pub trace: ChildTrace,
    pub cap: [u64; 9],
    pub ood: Vec<u64>,
}

enum Phase {
    Shape,
    Tiling,
    Merkle(usize),
    Transcript,
}

impl Application {
    // Each job owns its output frames. Emitting them in child and level
    // order keeps the committed rows independent of the worker count.
    pub(super) fn segment_suffixes(
        &self,
        replays: &[Replay],
        children: &[FoldChild],
    ) -> Result<Vec<Vec<Frames>>> {
        let mut jobs = Vec::new();
        for (i, r) in replays.iter().enumerate() {
            jobs.extend([Phase::Shape, Phase::Tiling].map(|p| (i, p)));
            let paths = &r.trace.read.openings;
            if r.trace.whir.len() != paths.len() {
                return Err(Error::Statement("recursive WHIR level count"));
            }
            jobs.extend((0..paths.len()).map(|level| (i, Phase::Merkle(level))));
            jobs.push((i, Phase::Transcript));
        }
        let pieces = parallel::map_collect(jobs.len(), |j| -> Result<Frames> {
            let (i, phase) = &jobs[j];
            let ordinal = *i;
            let r = &replays[ordinal];
            let mut out = self.empty_frames();
            match phase {
                Phase::Shape => self.bounds.frames(&mut out, ordinal, r.node)?,
                Phase::Tiling => self.tiles.frames(&mut out, ordinal, r.node, &r.trace)?,
                Phase::Merkle(level) => self.merkle.level_frames(
                    &mut out,
                    ordinal,
                    *level,
                    &r.trace.whir[*level],
                    &r.trace.read.openings[*level],
                )?,
                Phase::Transcript => {
                    let child = ChildWitness {
                        app: self,
                        ordinal,
                        node: r.node,
                        trace: &r.trace,
                        claims: &children[ordinal],
                    };
                    let mut tape = transcript::Tape::new(
                        ordinal,
                        r.cap,
                        &r.trace.read.scalars[r.trace.prefix_end..],
                    );
                    let (tree, params) = self.common.frames(
                        &mut out,
                        ordinal,
                        r.node,
                        &self.verifier.program().components,
                        &mut tape,
                    )?;
                    let logical = self
                        .gate
                        .frames(&mut out, &child, &tree, &params, &mut tape)?;
                    let (pcs, term) = self
                        .closing
                        .frames(&mut out, &child, &logical, &r.ood, &mut tape)?;
                    self.whir.frames(&mut out, &child, &pcs, &term, &mut tape)?;
                    self.ledger
                        .frames(&mut out, r.trace.rounds[0].count, &tape)?;
                }
            }
            Ok(out)
        });
        let mut per_child = vec![vec![]; children.len()];
        for ((i, _), piece) in jobs.into_iter().zip(pieces) {
            per_child[i].push(piece?);
        }
        Ok(per_child)
    }
}
