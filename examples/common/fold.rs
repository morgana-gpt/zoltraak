use super::NodeProof;
use rcs::{Verifier, verifier::MatrixPair};
use std::time::Instant;

// Replay only the fold prover on the same verified leaves used by the root.
// Reducing the children and checking the root are outside this timer.
pub fn measure<'a>(
    key: &Verifier,
    leaves: impl Iterator<Item = &'a NodeProof>,
    expected: &MatrixPair,
) -> rcs::Result<()> {
    let children = leaves
        .map(|leaf| {
            Ok(rcs::verifier::FoldChild {
                inherited: key.empty_matrix_pair()?,
                fresh: key.child_obligations(&leaf.statement, &leaf.header, &leaf.proof)?,
            })
        })
        .collect::<rcs::Result<Vec<_>>>()?;
    let mut times = Vec::new();
    for _ in 0..9 {
        let start = Instant::now();
        let proof = key.prove_child_fold(&children)?;
        times.push(start.elapsed());
        assert_eq!(&key.fold_children(&children, &proof)?, expected);
    }
    times.sort_unstable();
    eprintln!(
        "median_fold_prover_ms={:.3}",
        times[times.len() / 2].as_secs_f64() * 1e3
    );
    Ok(())
}
