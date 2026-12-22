//! Sparse lowering from the affine DSL, with no call convention.
use rcs::E;
use rcs::dsl::build::{Builder, component, component_registry};
use rcs::verifier::{Channel, Profile};

#[component(unconstr_inputs = [128, 128])]
fn mixed(b: &mut Builder) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let mask = b.and(x, y);
    let scaled = b.field_scale(x, E::new(3, 5));
    let product = b.field_mul(scaled, y);
    let tag = b.constant(3, &[5]);
    b.right(&[x, y]);
    b.left(&[tag, mask]);
    b.left(&[product]);
}

#[test]
fn sparse_tensor_uses_physical_bit_columns_and_separate_slots() {
    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let p = built.lower_sparse(Profile::default()).unwrap();
    assert_eq!((p.input_bits, p.output_bits, p.tuple_words), (9, 7, 4));
    assert_eq!(p.components[0].slots, [2, 1]);
    assert_eq!(p.components[0].boolean_words, Some(8));
    // The first tuple occupies 131 bits. The second starts at row 4.
    let left = p.tensor.iter().filter(|e| e.channel == Channel::Left);
    assert!(
        left.clone()
            .any(|e| e.row == 0 && e.column.is_none() && e.coefficient == [5, 0])
    );
    assert!(!left.clone().any(|e| e.row == 3));
    assert_eq!(left.filter(|e| e.row == 4).count(), 64);
    assert!(
        built
            .lower_sparse(Profile {
                x_max: 8,
                ..Profile::default()
            })
            .is_err()
    );
}

#[test]
#[cfg(feature = "prover")]
fn prove_mixed_component_with_application_supplied_tuples() {
    use rcs::{Statement, Verifier, verifier::pack_frames};

    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let key = Verifier::new(built.lower_sparse(Profile::default()).unwrap()).unwrap();
    let x = [0x9012_3456_789a_bcde, u64::MAX];
    let y = [u64::MAX, 0xfedc_ba98_7654_3210];
    let witness = built.components[0].reference(&[&x, &y]);
    let (header, words) = pack_frames(key.program(), &[vec![witness]]).unwrap();

    let [lo, hi] = [x[0] & y[0], x[1] & y[1]];
    let product = E::new(3, 5) * E::new(x[0], x[1]) * E::new(y[0], y[1]);
    let mut statement = Statement {
        counts: vec![1],
        left: vec![[x, y].concat()],
        right: vec![
            vec![5 | (lo << 3), (lo >> 61) | (hi << 3), hi >> 61],
            vec![product.c0, product.c1],
        ],
        log_inv_rate: 1,
    };
    let proof = key.prove(&statement, &header, &words).unwrap();
    key.verify(&statement, &header, &proof).unwrap();
    statement.right[0][0] ^= 1;
    let wrong_tag = key.prove(&statement, &header, &words).unwrap();
    assert!(key.verify(&statement, &header, &wrong_tag).is_err());
}
