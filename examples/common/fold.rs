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
    // Report every phase from the same median replay. The difference
    // from end-to-end time includes weight construction and cleanup.
    let mut samples = Vec::new();
    let reference = key.prove_child_fold(&children)?;
    for _ in 0..9 {
        let start = Instant::now();
        let (proof, profile) = key.profile_child_fold(&children)?;
        samples.push((start.elapsed(), profile));
        assert_eq!(proof, reference);
        assert_eq!(&key.fold_children(&children, &proof)?, expected);
    }
    samples.sort_unstable_by_key(|s| s.0);
    let (total, profile) = samples[samples.len() / 2];
    let tensor = profile.tensor;
    let keccak = profile.keccak.total();
    let other = total - tensor.total() - keccak - profile.transcript;
    let ms = |time: std::time::Duration| time.as_secs_f64() * 1e3;
    eprintln!("median_fold_prover_ms={:.3}", ms(total));
    eprintln!(
        "fold_subtotals_ms tensor_products={:.3} tensor_sumcheck={:.3}",
        ms(tensor.forward + tensor.transpose),
        ms(tensor.sumcheck()),
    );
    for (phase, time) in [
        ("tensor_forward", tensor.forward),
        ("tensor_transpose", tensor.transpose),
        ("row_setup", tensor.row_setup),
        ("row_rounds", tensor.row_rounds),
        ("column_setup", tensor.column_setup),
        ("column_rounds", tensor.column_rounds),
        ("keccak", keccak),
        ("round_transcript", profile.transcript),
        ("other", other),
    ] {
        eprintln!("fold_{phase}_ms={:.3}", ms(time));
    }
    Ok(())
}
