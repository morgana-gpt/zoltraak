use rcs::{
    E, Protocol,
    protocol::{FoldChild, pack_wg2},
};
use xmss::*;

#[test]
fn known_answer() {
    parallel::set_num_threads(2);
    let input = fixture::known_answer();
    let key = protocol(Default::default()).unwrap();
    let w = witness(std::slice::from_ref(&input), 2);
    let counts = w.components.map(|c| c.count as u32);
    assert_eq!(counts[wg1::id!(rcs::dsl::build::custom::keccak)], 100);
    assert_eq!(counts[wg1::id!(program::verify)], 1);
    assert_eq!(counts[wg1::id!(program::chains)], 8);
    assert_eq!(counts[wg1::id!(program::short_hash)], 60);
    assert_eq!(
        counts[wg1::id!(program::path)] as usize + 1,
        32 / program::PATH_CHUNK
    );
    assert_eq!(counts[wg1::id!(program::check_root)], 1);
    let mut st = statement([input.0], counts.to_vec());
    let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
    let naive = Protocol::naive(key.program().clone()).unwrap();
    assert_ne!(naive.program_id(), key.program_id());
    let reference = naive.prove(&st, &h, &words).unwrap();
    naive.verify(&st, &h, &reference).unwrap();
    let proof = key.prove_wg2(&st, &h, words.clone(), images(&w)).unwrap();
    assert!(
        proof == key.prove(&st, &h, &words).unwrap(),
        "WG2 images must agree with direct reconstruction"
    );
    key.verify(&st, &h, &proof).unwrap();
    #[cfg(feature = "generated-vspark")]
    {
        let loaded = wg2_protocol().unwrap();
        assert_eq!(loaded.program_id(), key.program_id());
        assert_eq!(
            loaded.program_stats().unwrap(),
            key.program_stats().unwrap()
        );
        assert_eq!(
            loaded.channel_stats().unwrap(),
            key.channel_stats().unwrap()
        );
        assert_eq!(
            loaded.matrix().linear_layer_stats(),
            key.matrix().linear_layer_stats()
        );
        loaded.verify(&st, &h, &proof).unwrap();
        let other = loaded
            .prove_wg2(&st, &h, words.clone(), images(&w))
            .unwrap();
        key.verify(&st, &h, &other).unwrap();
        assert_eq!(other, proof);
    }
    assert!(naive.verify(&st, &h, &proof).is_err());
    assert!(key.verify(&st, &h, &reference).is_err());
    // Check a genuine folded point using both representations. This includes
    // the fixed Keccak port in the tensor and leaves the round check intact.
    let child = FoldChild {
        inherited: key.empty_matrix_pair().unwrap(),
        fresh: key.child_obligations(&st, &h, &proof).unwrap(),
    };
    let children = [child];
    let fold = key.prove_child_fold(&children).unwrap();
    assert!(naive.prove_child_fold(&children).is_err());
    let fresh = &children[0].fresh.tensor;
    assert_eq!(naive.matrix().eval_fresh(fresh).unwrap(), fresh.value);
    let pair = key.fold_children(&children, &fold).unwrap();
    key.decide_pair(&pair).unwrap();
    assert!(naive.decide_pair(&pair).is_err());
    assert_eq!(
        naive.matrix().eval(&pair.tensor.point).unwrap(),
        pair.tensor.value
    );
    let mut wrong = pair;
    wrong.tensor.value += E::ONE;
    assert!(key.decide_pair(&wrong).is_err());
    wrong.tensor.value += E::ONE;
    wrong.keccak_value += E::ONE;
    assert!(key.decide_pair(&wrong).is_err());

    st.left[0][2] ^= 1;
    assert!(key.verify(&st, &h, &proof).is_err());
}

// Generate each invalid witness from scratch. A failed native signature check
// is deliberately not a precondition for either proof generation or verification.
#[test]
fn rejects_upstream_vectors() {
    parallel::set_num_threads(2);
    use lean_xmss::{LeanXmssPublicKey, LeanXmssSignature};
    let key = protocol(Default::default()).unwrap();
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
