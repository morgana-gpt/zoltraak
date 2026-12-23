#![cfg(feature = "prover")]
//! Check component packs on the same logical frames as the historical prover.
#[path = "../examples/support/boolean.rs"]
mod boolean;
use rcs::{
    Program, Statement, Verifier,
    verifier::{self, BooleanBackend, Profile, pack_frames},
};

#[test]
fn partial_local_groups_and_ragged_instance_blocks() {
    parallel::set_num_threads(4);
    let source = Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![
            boolean::entry(),
            boolean::mixer(2, false, true),
            boolean::mixer(3, false, true),
        ],
    };
    // Each mixer has one final group with just one active row. The last
    // instance is beyond a 4096-instance parallel block and a 128-pack block.
    let mut frames = vec![vec![vec![0]], vec![], vec![]];
    let mut public = vec![vec![0, 0]];
    for (i, n) in [3, 4101].into_iter().enumerate() {
        for j in 0..n {
            let addr = public.len() - 1;
            let value = (j as u64 + 3).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            public.push(vec![2, addr as u64, value]);
            frames[1 + i].push(boolean::frame(i + 2, addr, value, true));
        }
    }
    let st = Statement {
        counts: vec![1, 3, 4101],
        left: public,
        right: vec![],
        log_inv_rate: 1,
    };
    let key =
        Verifier::naive(verifier::Program::from_rcs(&source, Profile::default()).unwrap()).unwrap();
    let (h, words) = pack_frames(key.program(), &frames).unwrap();
    let proof = key.prove_owned(&st, &h, words).unwrap();
    key.verify(&st, &h, &proof).unwrap();
    // Alter only the last partial group's product bit, keeping the public bus.
    frames[2][4100][5] ^= 1;
    let (h, words) = pack_frames(key.program(), &frames).unwrap();
    let broken = key.prove_owned(&st, &h, words).unwrap();
    assert!(key.verify(&st, &h, &broken).is_err());
}

#[test]
fn rs64_needs_six_local_coordinates_even_for_one_gate() {
    let source = Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![boolean::entry()],
    };
    let mut program = verifier::Program::from_rcs(&source, Profile::default()).unwrap();
    assert_eq!(program.profile.boolean, BooleanBackend::Rs64Component);
    assert_eq!(program.output_bits, 6);
    program.tensor.truncate(1);
    program.output_bits = 5;
    assert!(Verifier::naive(program).is_err());
}
