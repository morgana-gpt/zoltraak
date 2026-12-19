//! Complete proofs for arbitrary Boolean-to-field maps in a mixed frame.
use rcs::verifier::{BooleanBackend, Channel, Component, Entry, Profile, SparseProgram, Verifier, View, pack_frames};
use rcs::{E, Statement};
const NONCE: u64 = 0xfedc_ba98_7654_3210;
const CONSTANT: E = E::new(0x7357_9acb_1253_9871, 0x97ae_43bc_fedc_1357);
fn coefficient(bit: usize) -> E {
    let v = (bit as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    E::new(v.rotate_left(11) ^ 0xbce9_7351_2387_ade1, v.rotate_right(17) ^ 0x7317_512e_fdae_1357)
}
fn output(a: u64, b: u64) -> E {
    (0..128).filter(|&bit| (if bit < 64 { a } else { b }) >> (bit % 64) & 1 == 1)
        .fold(CONSTANT, |sum, bit| sum + coefficient(bit))
}
fn key(backend: BooleanBackend) -> Verifier {
    let mut tensor = vec![];
    let mut add = |component, channel, row, column, c: E| tensor.push(Entry { component, channel, row, column, coefficient: [c.c0, c.c1] });
    add(0, Channel::A, 0, None, CONSTANT);
    for bit in 0..128 { add(0, Channel::A, 0, Some(bit), coefficient(bit as usize)); }
    add(0, Channel::B, 0, None, E::ONE);
    add(0, Channel::C, 0, Some(128), E::ONE);
    add(0, Channel::C, 0, Some(129), E::new(0, 1));
    add(1, Channel::Right, 1, None, E::ONE);
    add(1, Channel::Right, 2, Some(0), E::ONE);
    Verifier::from_sparse(SparseProgram {
        profile: Profile { boolean: backend, ..Default::default() }, entry: 1,
        input_bits: 8, output_bits: 6, tuple_words: 3,
        components: vec![
            Component { view: View::Bit, boolean_words: Some(2), keccak: false, mul256: false, slots: [0, 0] },
            Component { view: View::Word, boolean_words: None, keccak: false, mul256: false, slots: [0, 1] },
        ], tensor, subcircuits: vec![],
    }).unwrap()
}
fn accepts(key: &Verifier, st: &Statement, frames: &[Vec<Vec<u64>>]) -> bool {
    let (h, w) = pack_frames(key.program(), frames, vec![]).unwrap();
    let p = key.prove(st, &h, &w).unwrap();
    key.verify(st, &h, &p)
}
fn main() {
    let keys = [BooleanBackend::Rs64, BooleanBackend::Rs64ComponentWords].map(|b| (b, key(b)));
    let mut checks = 0;
    for n in [0usize, 1, 3, 63, 64, 65, 257, 4101] {
        let frames = vec![(0..n).map(|i| {
            let a = (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let b = a.rotate_right(23) ^ 0xfedc_ba98_7654_3210;
            let out = output(a, b);
            vec![a, b, out.c0, out.c1]
        }).collect::<Vec<_>>(), vec![vec![NONCE]]];
        let st = Statement { counts: vec![n as u32, 1], public_input: vec![NONCE],
            initial_ram: vec![], final_ram: vec![], read_once: vec![], log_inv_rate: 1 };
        for (backend, key) in &keys {
            assert!(accepts(key, &st, &frames), "valid {backend:?} n={n}"); checks += 1;
            if n != 0 {
                for word in [2, 0] {
                    let mut corrupt = frames.clone(); corrupt[0][n - 1][word] ^= 1;
                    assert!(!accepts(key, &st, &corrupt), "word={word} {backend:?} n={n}"); checks += 1;
                }
            }
            let mut corrupt = st.clone(); corrupt.public_input[0] ^= 1;
            assert!(!accepts(key, &corrupt, &frames), "nonce {backend:?} n={n}"); checks += 1;
        }
    }
    println!("mixed arbitrary two-block coefficients: {checks} complete proof checks passed");
}
