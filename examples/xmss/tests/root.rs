#![cfg(feature = "xmss-root")]
use rcs::{
    Result, Verifier,
    programs::xmss_root::{Claim, FAN_IN, NodeProof, XmssRoot},
    verifier::pack_wg2,
};

fn leaf(key: &Verifier, inputs: &[xmss::Input]) -> Result<NodeProof> {
    let w = xmss::witness(inputs, 4);
    let statement = xmss::statement(
        inputs.iter().map(|x| x.0.clone()),
        w.components.map(|c| c.count as u32).to_vec(),
    );
    let (header, words) = pack_wg2(key.program(), &w.components, &w.images.witness)?;
    let proof = key.prove_wg2(&statement, &header, words, xmss::images(&w))?;
    key.verify(&statement, &header, &proof)?;
    Ok(NodeProof {
        statement,
        header,
        proof,
    })
}

#[test]
fn fixed_root_binds_ordered_standalone_statements_and_both_openings() -> Result<()> {
    parallel::set_num_threads(4);
    let app = XmssRoot::new(xmss::verifier(Default::default())?)?;
    let mut leaves = Vec::new();
    let mut groups: [Vec<Claim>; FAN_IN] = std::array::from_fn(|_| vec![]);
    for (i, group) in groups.iter_mut().enumerate() {
        let inputs = xmss::fixture::batch_from(32 * i, if i == 1 { 17 } else { 1 + i % 2 });
        group.extend(inputs.iter().map(|x| x.0.words()));
        leaves.push(leaf(app.inner_key(), &inputs)?);
    }
    let leaves: [_; FAN_IN] = leaves.try_into().ok().unwrap();
    let public = groups.each_ref().map(Vec::as_slice);
    let proof = app.prove(&leaves)?;
    let pair = app.verify_deferred(public, &proof)?;
    app.inner_key().decide_pair(&pair)?;
    app.verify(public, &proof)?;

    let mut reordered = public;
    reordered.swap(0, 2);
    assert!(app.verify(reordered, &proof).is_err());
    let mut shortened = public;
    shortened[1] = &shortened[1][1..];
    assert!(app.verify(shortened, &proof).is_err());

    let mut altered = groups.clone();
    altered[0][0][0] ^= 1;
    assert!(
        app.verify(altered.each_ref().map(Vec::as_slice), &proof)
            .is_err()
    );
    // Deferred verification must already bind both claims, before the
    // receiver evaluates either of the two underlying matrices.
    let mut wrong_tensor = proof.clone();
    wrong_tensor.inner.tensor.value.c0 ^= 1;
    assert!(app.verify_deferred(public, &wrong_tensor).is_err());
    let mut wrong_keccak = proof.clone();
    wrong_keccak.inner.keccak_value.c1 ^= 1;
    assert!(app.verify_deferred(public, &wrong_keccak).is_err());
    let mut bad = proof.clone();
    bad.inner.tensor.program_id.0[0] ^= 1;
    assert!(app.verify_deferred(public, &bad).is_err());
    bad = proof;
    bad.proof.pop();
    assert!(app.verify(public, &bad).is_err());

    let mut bad = leaves;
    bad[7].proof.pop();
    assert!(app.prove(&bad).is_err());
    Ok(())
}
