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
    let proof = key.prove_owned(&st, &h, words).unwrap();
    key.verify(&st, &h, &proof).unwrap();
    st.left[0][2] ^= 1;
    assert!(key.verify(&st, &h, &proof).is_err());
}
