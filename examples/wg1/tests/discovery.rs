use rcs::dsl::build::{Builder, Image, Instance, Program};
use wg1::{append, double};
type State = <program::Target as Program>::State;

use wg1::branch as renamed_branch;

const BRANCH: usize = witness::id!(renamed_branch);
const LEAF: usize = witness::id!(wg1::leaf);

#[test]
fn nested_calls_and_state_reuse() {
    let (records, outputs) = witness::generate();
    assert_eq!(outputs, [3, 3, 3]);
    assert_eq!(records.len(), 4);
    let mut state = State::default();
    let (actual, out) = witness::wg1(&mut state, &[BRANCH as u64 | (1 << 63), 5]);
    assert_eq!(actual, records);
    assert_eq!(out, outputs);
    assert_eq!(state.log, [10, 10, 3]);
    assert_eq!(
        records,
        [
            Instance::new(
                witness::id!(program::components::root),
                &[BRANCH as u64, 5],
                &[3, 3]
            ),
            Instance::new(BRANCH, &[5], &[1, 2]),
            Instance::new(LEAF, &[10], &[1]),
            Instance::new(LEAF, &[10], &[2]),
        ]
    );
    // Reuse application data while starting a fresh set of discovery records.
    let (records, out) = witness::wg1(&mut state, &[LEAF as u64, 5]);
    assert_eq!(state.log, [10, 10, 3, 5, 4]);
    assert_eq!(records.len(), 2);
    assert_eq!(&out, &[4, 4, 5]);

    let mut state = State::default();
    let x = 0x12345678_9abcdef0_23456789_abcdef12u128;
    let scaled = rcs::E::new(x as u64, (x >> 64) as u64) * rcs::E::new(3, 5);
    let bits = scaled.c0 as u128 | ((scaled.c1 as u128) << 64);
    let v = ((bits << 63) ^ (bits >> 65)).rotate_left(64);
    let (records, result): (_, [u64; 7]) = witness::wg1_at(
        &mut state,
        witness::id!(wg1::arithmetic),
        &[x as u64, (x >> 64) as u64, u64::MAX, 0xffff1234],
    );
    assert_eq!(
        result,
        [v as u64, (v >> 64) as u64, 0, 0, 0, 0x1234 << 48, 0xedcb]
    );
    assert_eq!(&records[0].inputs()[2..], &[1, 0x1234]);
    assert_eq!(records[0].advice(), &result[..3]);
    assert_eq!(state.log, [1, 77]);
}
#[test]
#[should_panic(expected = "advice argument width")]
fn reject_width_mismatch_at_build_time() {
    let mut b = Builder::new(&(), &[16]);
    let x = b.unconstr_input(0);
    double::apply(&mut b, [x]);
}

#[test]
#[should_panic(expected = "foreign component handle")]
fn reject_foreign_input_at_build_time() {
    let mut b = Builder::new(&(), &[]);
    let x = Builder::new(&(), &[64]).unconstr_input(0);
    append::apply(&mut b, [x]);
}

#[test]
fn exported_images_match_sparse_rows() {
    use rcs::dsl::build::matrices::Definition;
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let matrices = &witness::matrices::PROGRAM;
    assert_eq!(matrices.root, built.root);
    assert_eq!(matrices.components.len(), built.components.len());
    assert_eq!(
        matrices
            .definitions
            .iter()
            .filter(|d| matches!(d, Definition::FieldScale([3, 5])))
            .count(),
        1
    );
    assert_eq!(matrices.components[matrices.root].inputs[0].1, 16);
    let arithmetic = &matrices.components[witness::id!(wg1::arithmetic)];
    assert_eq!(arithmetic.field.rows, 1);
    assert_eq!(arithmetic.boolean.rows, 16);
    assert_eq!(
        arithmetic.left.tuples[0]
            .iter()
            .map(|&(_, i)| arithmetic.expressions[i].bits)
            .collect::<Vec<_>>(),
        [1, 128, 16]
    );
    for (id, c) in built.components.iter().enumerate() {
        let d = c.declaration();
        let exported = &matrices.components[id];
        assert_eq!(exported.witness_bits, c.witness.bits);
        for seed in [0, u64::MAX, 0x123456789abcdef0u64] {
            let w: Vec<_> = (0..c.witness.stride_words)
                .map(|i| seed.rotate_left(i as u32 * 11))
                .collect();
            for &image in d.maps.keys() {
                assert_eq!(
                    matrices.evaluate(id, image, &w),
                    d.evaluate(image, &w),
                    "{} {image:?}",
                    exported.symbol
                );
            }
        }
    }
}

#[test]
fn typed_and_raw_specializations() {
    let mut state = State::default();
    let x = 0xfedcba9876543210u64;
    let (records, out): (_, [u64; 1]) =
        witness::wg1_at(&mut state, witness::id!(wg1::widths), &[x, 0xff4532, 0xfa]);
    assert_eq!(records[0].inputs(), [x, 0x4532, 0xa]);
    assert_eq!(&out, &[((x ^ 0x4532 ^ 0xa) << 4).swap_bytes()]);
}

#[test]
fn configured_id_lanes_encode_registry_indices() {
    for &(_, index) in &witness::COMPONENT_IDS {
        assert_eq!(witness::target(index).words(), [index as u64]);
    }
}

#[test]
fn generated_call_images_match_the_receiving_instances() {
    let matrices = &witness::matrices::PROGRAM;
    let root = witness::id!(program::components::root);
    let (records, _) = witness::generate();
    let [entry, branch, first, second] = records.as_slice() else {
        panic!("expected four visits")
    };
    // The witness still packs the 64-bit words before the 16-bit target.
    let [target, x] = program::Target::inputs();
    let entry_w = [x, x, entry.advice()[0], target];
    let branch_w = [x, 2 * x, branch.advice()[0], branch.advice()[1]];
    let call = &matrices.components[root];
    assert_eq!(
        call.left.tuples[0]
            .iter()
            .map(|&(_, i)| call.expressions[i].bits)
            .collect::<Vec<_>>(),
        [64, 64, 16, 8]
    );
    let (left, right) = (Image::Left, Image::Right);
    let outgoing = matrices.evaluate(root, left, &entry_w);
    assert_eq!(outgoing, [x, 3, BRANCH as u64 | (1 << 16)]);
    assert_eq!(outgoing, matrices.evaluate(BRANCH, right, &branch_w));
    let leaves = matrices.evaluate(BRANCH, left, &branch_w);
    // Two consecutive 152-bit calls share the middle word.
    let calls = [
        [leaves[0], leaves[1], leaves[2] & 0xff_ffff],
        [
            (leaves[2] >> 24) | (leaves[3] << 40),
            (leaves[3] >> 24) | (leaves[4] << 40),
            leaves[4] >> 24,
        ],
    ];
    for (sent, record) in calls.into_iter().zip([first, second]) {
        let received = matrices.evaluate(LEAF, right, &[record.inputs()[0], record.advice()[0]]);
        assert_eq!(sent, [10, record.advice()[0], LEAF as u64 | (1 << 16)]);
        assert_eq!(sent.as_slice(), received);
    }
}

#[test]
fn pure_dynamic_dispatch_checks_input_and_output_lengths() {
    for n in [2, 4] {
        assert!(
            std::panic::catch_unwind(|| witness::wg1_at::<1>(
                &mut State::default(),
                witness::id!(wg1::widths),
                &[0; 4][..n]
            ))
            .is_err()
        );
    }
    assert!(
        std::panic::catch_unwind(|| witness::wg1_at::<0>(
            &mut State::default(),
            witness::id!(wg1::widths),
            &[0; 3]
        ))
        .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| witness::wg1_at::<2>(
            &mut State::default(),
            witness::id!(wg1::widths),
            &[0; 3]
        ))
        .is_err()
    );
}
