use rcs::{
    E,
    dsl::build::Program,
    verifier::{FoldChild, VsparkVerifier, pack_wg2},
};
use xmss::*;

#[test]
fn known_answer() {
    parallel::set_num_threads(2);
    let input = fixture::known_answer();
    let key = verifier(Default::default()).unwrap();
    let w = witness(std::slice::from_ref(&input), 2);
    let counts = w.components.map(|c| c.count as u32);
    assert_eq!(counts.last(), Some(&100));
    let mut st = statement([input.0], counts.to_vec());
    let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
    let reference = key.prove(&st, &h, &words).unwrap();
    let proof = key.prove_wg2(&st, &h, words, images(&w)).unwrap();
    assert!(
        proof == reference,
        "WG2 images must agree with the sparse maps"
    );
    key.verify(&st, &h, &proof).unwrap();
    // Check a genuine folded point using both representations. This includes
    // the fixed Keccak port in the tensor and leaves the round check intact.
    let child = FoldChild {
        inherited: key.empty_matrix_pair().unwrap(),
        fresh: key.child_obligations(&st, &h, &proof).unwrap(),
    };
    let children = [child];
    let fold = key.prove_child_fold(&children).unwrap();
    let pair = key.fold_children(&children, &fold).unwrap();
    key.decide_pair(&pair).unwrap();
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let v = VsparkVerifier::new(&built, Default::default(), 3).unwrap();
    v.decide_pair(&pair).unwrap();
    let mut wrong = pair;
    wrong.tensor.value += E::ONE;
    assert!(v.decide_pair(&wrong).is_err());
    wrong.tensor.value += E::ONE;
    wrong.keccak_value += E::ONE;
    assert!(v.decide_pair(&wrong).is_err());

    st.left[0][2] ^= 1;
    assert!(key.verify(&st, &h, &proof).is_err());
}

// Generate each invalid witness from scratch. A failed native signature check
// is deliberately not a precondition for either proof generation or verification.
#[test]
fn rejects_upstream_vectors() {
    parallel::set_num_threads(2);
    use lean_xmss::{LeanXmssPublicKey, LeanXmssSignature};
    let key = verifier(Default::default()).unwrap();
    for line in include_str!("../fixtures/known_answer_rejects.hex").lines() {
        let [name, pk, msg, sig]: [&str; 4] = line
            .split_whitespace()
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let claim = Claim {
            public_key: fixture::unhex(pk),
            message: fixture::unhex(msg),
        };
        let sig = LeanXmssSignature::from_bytes(&fixture::unhex(sig));
        assert!(
            !lean_xmss::verify(
                &LeanXmssPublicKey::from_bytes(&claim.public_key),
                &claim.message,
                &sig
            ),
            "{name}"
        );
        let w = witness(&[(claim.clone(), sig)], 2);
        let st = statement([claim], w.components.map(|c| c.count as u32).to_vec());
        let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
        let proof = key.prove_wg2(&st, &h, words, images(&w)).unwrap();
        assert!(key.verify(&st, &h, &proof).is_err(), "{name}");
    }
}
