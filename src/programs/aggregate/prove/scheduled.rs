//! Validate the partition once. Only child proofs require native reductions.
//! The affine program handles the signatures, translated rows and header sponge.
use super::*;

pub(super) fn prepare(
    app: &AggregateProgram,
    pairs: &[Claim],
    segments: &[Segment<'_>],
) -> Result<PreparedChildren> {
    let n = u32::try_from(pairs.len())
        .map_err(|_| Error::Statement("too many aggregate signature rows"))?;
    let mut ranges = Vec::with_capacity(segments.len());
    let mut proofs = Vec::new();
    let mut start = 0usize;
    for segment in segments {
        let len = match segment {
            Segment::Singleton => 1,
            Segment::Child(node) => {
                let len = node.statement.left.len().saturating_sub(1);
                if len < 2 || len >= pairs.len() {
                    return Err(Error::Statement(
                        "child must cover at least two rows and fewer than its parent",
                    ));
                }
                proofs.push((ranges.len(), *node));
                len
            }
        };
        let end = start
            .checked_add(len)
            .filter(|&v| v <= pairs.len())
            .ok_or(Error::Statement("aggregate range bounds"))?;
        ranges.push(start..end);
        start = end;
    }
    if start != pairs.len() {
        return Err(Error::Statement("incomplete aggregate partition"));
    }

    let mut children = Vec::with_capacity(proofs.len());
    let mut replays = Vec::with_capacity(proofs.len());
    let mut prefixes = Vec::with_capacity(proofs.len());
    let reductions = parallel::map_collect(proofs.len(), |ordinal| {
        let (i, node) = proofs[ordinal];
        app.reduce_child(pairs, node, ranges[i].clone(), ordinal)
    });
    for result in reductions {
        let (frames, child, replay) = result?;
        prefixes.push(frames);
        children.push(child);
        replays.push(replay);
    }
    let (output, fold_frames) = if children.is_empty() {
        (app.verifier.empty_matrix_pair()?, app.empty_frames())
    } else {
        let proof = app.verifier.prove_child_fold(&children)?;
        let output = app.verifier.fold_children(&children, &proof)?;
        let frames = app.fold.frames(&app.verifier, &children, &proof, &output)?;
        (output, frames)
    };

    let mut execution_frames = app.empty_frames();
    let words = public_input(app.verifier.program_id(), n, &output);
    app.partition
        .begin(&mut execution_frames, &words, children.len() as u64)?;
    let suffixes = app.segment_suffixes(&replays, &children)?;
    for (prefix, suffix) in prefixes.into_iter().zip(suffixes) {
        replay::append(&mut execution_frames, prefix);
        for piece in suffix {
            replay::append(&mut execution_frames, piece);
        }
    }
    replay::append(&mut execution_frames, fold_frames);
    Ok(PreparedChildren {
        ranges,
        headers: replays.into_iter().map(|r| r.headers).collect(),
        output,
        execution_frames,
    })
}
