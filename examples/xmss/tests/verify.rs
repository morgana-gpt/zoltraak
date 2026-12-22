use rcs::verifier::pack_wg2;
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
    assert_eq!(
        proof, reference,
        "WG2 images must agree with the sparse maps"
    );
    key.verify(&st, &h, &proof).unwrap();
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
