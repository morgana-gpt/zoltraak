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

#[test]
#[cfg(feature = "prover")]
fn wg2_field_and_unaligned_tuple_images_match_sparse_reconstruction() {
    use rcs::{
        Statement, Verifier,
        dsl::build::Image,
        verifier::{Wg2, pack_wg2},
    };
    use zoltraak_witness_runtime::allocation::{ComponentRange, Images, Layout};
    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let c = &built.components[0];
    let key = Verifier::new(built.lower_sparse(Profile::default()).unwrap()).unwrap();
    let mut st = Statement {
        counts: vec![3],
        left: vec![],
        right: vec![],
        log_inv_rate: 1,
    };
    let mut frames = vec![];
    for i in 1..=3 {
        let x = [u64::MAX - i, i];
        let y = [0x1234_5678_90ab_cdef, u64::MAX];
        let w = c.reference(&[&x, &y]);
        let [lo, hi] = [x[0] & y[0], x[1] & y[1]];
        let product = E::new(3, 5) * E::new(x[0], x[1]) * E::new(y[0], y[1]);
        st.left.push([x, y].concat());
        st.right
            .push(vec![5 | (lo << 3), (lo >> 61) | (hi << 3), hi >> 61]);
        st.right.push(vec![product.c0, product.c1]);
        frames.push(w);
    }
    let image = |kind| {
        frames
            .iter()
            .flat_map(|w| c.declaration().evaluate(kind, w))
            .collect::<Box<[_]>>()
    };
    let mut images = Images {
        witness: frames.concat().into_boxed_slice(),
        boolean: std::array::from_fn(|j| image(Image::Boolean(j))),
        field: std::array::from_fn(|j| image(Image::Field(j))),
        permutation: [image(Image::Left), image(Image::Right)],
    };
    let ranges = [ComponentRange {
        count: 3,
        base: Layout::ZERO,
        stride: Layout {
            witness: 8,
            boolean: 2,
            field: 2,
            permutation: [5, 4],
        },
    }];
    let (h, words) = pack_wg2(key.program(), &ranges, &images.witness).unwrap();
    let widths: &[[&[usize]; 2]] = &[[&[131, 128], &[256]]];
    let wg2 = Wg2 {
        components: &ranges,
        images: &images,
        tuple_bits: widths,
    };
    let direct = key.prove_wg2(&st, &h, words.clone(), wg2).unwrap();
    key.verify(&st, &h, &direct).unwrap();
    assert!(direct == key.prove(&st, &h, &words).unwrap());
    let wrong = Wg2 {
        tuple_bits: &[[&[131], &[256]]],
        ..wg2
    };
    assert!(key.prove_wg2(&st, &h, words.clone(), wrong).is_err());

    // The verifier derives C from the committed witness and the sparse key,
    // even when the prover takes a shortcut through the generated images.
    images.boolean[2][0] ^= 1;
    let inconsistent = Wg2 {
        components: &ranges,
        images: &images,
        tuple_bits: widths,
    };
    let proof = key.prove_wg2(&st, &h, words, inconsistent).unwrap();
    assert!(key.verify(&st, &h, &proof).is_err());
}

#[test]
fn vspark_decides_the_same_mixed_tensor_including_unaligned_tuples() {
    use rcs::verifier::{Accumulator, VsparkVerifier};
    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let profile = Profile::default();
    let sparse = rcs::Verifier::new(built.lower_sparse(profile).unwrap()).unwrap();
    let dim = sparse.program().tensor_dimension();
    for chunk in [1, 3, 8, 16] {
        let v = VsparkVerifier::new(&built, profile, chunk).unwrap();
        for point in [
            vec![E::ZERO; dim],
            vec![E::ONE; dim],
            (0..dim as u64)
                .map(|i| E::new(i * 17 + 5, i * i + 2))
                .collect(),
        ] {
            let mut q = Accumulator {
                program_id: sparse.program_id(),
                value: v.evaluate(&point).unwrap(),
                point,
            };
            sparse.decide_accumulator(&q).unwrap();
            v.decide_accumulator(&q).unwrap();
            q.value += E::ONE;
            assert!(v.decide_accumulator(&q).is_err());
            q.value += E::ONE;
            q.program_id.0[0] ^= 1;
            assert!(v.decide_accumulator(&q).is_err());
            q.program_id = sparse.program_id();
            q.point.pop();
            assert!(v.decide_accumulator(&q).is_err());
        }
    }
}
