use rcs::{
    Result,
    programs::aggregate::{AggregateProgram, Claim, NodeProof},
};
use recursion::{Part, application, fixture, prove, witness};

fn reject_repacked(app: &AggregateProgram, pairs: &[Claim], w: &recursion::Witness) -> Result<()> {
    let (st, h, words) = app.pack_prepared(pairs, &w.prepared, w.images(), 1)?;
    let invalid = app.prove_packed(st, h, words, &w.prepared, w.images())?;
    assert!(app.verify(pairs, &invalid).is_err());
    Ok(())
}

#[test]
fn recursive_statement_and_witness() -> Result<()> {
    parallel::set_num_threads(4);
    let app = application()?;
    let input = fixture::batch_from(47, 22);
    let pairs: Vec<_> = input.iter().map(|(c, _)| c.words()).collect();
    let sigs: Vec<_> = input.iter().map(|(_, s)| Part::Signature(s)).collect();
    let leaf = |range: std::ops::Range<usize>| -> Result<NodeProof> {
        let node = prove(&app, &pairs[range.clone()], &sigs[range.clone()], 2)?;
        app.verify(&pairs[range], &node)?;
        Ok(node)
    };
    // A full batch and a tail in one child. The other child starts at a
    // different global address and has its own zero-based local cursor.
    let first = leaf(1..18)?;
    let second = leaf(18..20)?;
    let parts = [sigs[0], Part::Proof(&first), Part::Proof(&second), sigs[20]];
    // The same packed mixed node must produce the same proof if all images
    // are evaluated from the sparse matrices instead of WG2.
    let mixed = witness(&app, &pairs[..21], &parts)?;
    let (st, h, words) = app.pack_prepared(&pairs[..21], &mixed.prepared, mixed.images(), 2)?;
    assert!(
        app.protocol
            .prove_wg2(&st, &h, vec![], mixed.images())
            .is_err()
    );
    let reference = app.protocol.prove(&st, &h, &words)?;
    let middle = app.prove_packed(st, h, words, &mixed.prepared, mixed.images())?;
    assert!(
        middle.proof == reference,
        "generated and sparse images must agree"
    );
    app.verify(&pairs[..21], &middle)?;
    let top = [Part::Proof(&middle), sigs[21]];
    let root = prove(&app, &pairs, &top, 1)?;
    app.verify(&pairs, &root)?;

    // Recompute the signature witness with a different claimed Merkle root.
    let mut wrong_key = [pairs[0]];
    wrong_key[0][0] ^= 1;
    let bad_signature = prove(&app, &wrong_key, &sigs[..1], 2)?;
    assert!(app.verify(&wrong_key, &bad_signature).is_err());

    let mut reordered = pairs.clone();
    reordered.swap(1, 2);
    assert!(app.verify(&reordered, &root).is_err());
    assert!(witness(&app, &reordered[..21], &parts).is_err());
    assert!(witness(&app, &pairs[1..18], &[Part::Proof(&first)]).is_err());
    let tiny = leaf(0..1)?;
    assert!(witness(&app, &pairs[..2], &[Part::Proof(&tiny), sigs[1]]).is_err());
    assert!(witness(&app, &pairs[..2], &sigs[..1]).is_err());
    let mut altered = first.clone();
    altered.statement.left[1][1] = 1;
    assert!(app.verify(&pairs[1..18], &altered).is_err());
    altered = first.clone();
    altered.statement.left[0].push(0);
    assert!(app.verify(&pairs[1..18], &altered).is_err());
    altered = first.clone();
    altered.statement.log_inv_rate = 1;
    assert!(witness(&app, &pairs[..18], &[sigs[0], Part::Proof(&altered)]).is_err());
    altered = first.clone();
    altered.proof.truncate(altered.proof.len() / 2);
    assert!(witness(&app, &pairs[..18], &[sigs[0], Part::Proof(&altered)]).is_err());

    // Regenerate the outer proof after changing a native child opening.
    // Rejection must survive bypassing the host's early consistency checks.
    let mut bad = witness(&app, &pairs[..21], &parts)?;
    let perm = app
        .protocol
        .program()
        .components
        .iter()
        .position(|c| c.is_keccak())
        .unwrap();
    bad.prepared.execution_frames[perm][0][0] ^= 1;
    reject_repacked(&app, &pairs[..21], &bad)?;
    bad.prepared.execution_frames[perm][0][0] ^= 1;
    bad.prepared.output.tensor.value.c0 ^= 1;
    reject_repacked(&app, &pairs[..21], &bad)?;

    // The child proof and generated witness are valid, but the outer
    // statement now swaps two embedded public claims.
    reject_repacked(&app, &reordered[..21], &mixed)?;
    Ok(())
}
