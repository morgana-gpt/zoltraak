//! Sparse lowering from the affine DSL, with no call convention.
use rcs::E;
use rcs::dsl::build::{Builder, component, component_registry};
use rcs::protocol::{Channel, Profile};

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
    assert_eq!(built.components[0].frame_words(), 8);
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
    use rcs::{Protocol, Statement, protocol::pack_frames};

    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let key = Protocol::vspark(&built, Profile::default()).unwrap();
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
    let sparse = Protocol::naive(built.lower_sparse(Profile::default()).unwrap()).unwrap();
    assert_ne!(sparse.program_id(), key.program_id());
    let reference = sparse.prove(&statement, &header, &words).unwrap();
    assert_ne!(proof, reference);
    sparse.verify(&statement, &header, &reference).unwrap();
    assert!(sparse.verify(&statement, &header, &proof).is_err());
    assert!(key.verify(&statement, &header, &reference).is_err());

    let children = [rcs::protocol::FoldChild {
        inherited: key.empty_matrix_pair().unwrap(),
        fresh: key.child_obligations(&statement, &header, &proof).unwrap(),
    }];
    let fresh = &children[0].fresh.tensor;
    // Same matrix values, but neither fresh nor inherited openings transfer.
    assert_eq!(sparse.matrix().eval_fresh(fresh).unwrap(), fresh.value);
    assert!(sparse.decide_fresh(fresh).is_err());
    let fold = key.prove_child_fold(&children).unwrap();
    let pair = key.fold_children(&children, &fold).unwrap();
    key.decide_pair(&pair).unwrap();
    assert!(sparse.prove_child_fold(&children).is_err());
    assert!(sparse.fold_children(&children, &fold).is_err());
    assert!(sparse.decide_pair(&pair).is_err());
    assert_eq!(
        sparse.matrix().eval(&pair.tensor.point).unwrap(),
        pair.tensor.value
    );
    let other = [rcs::protocol::FoldChild {
        inherited: sparse.empty_matrix_pair().unwrap(),
        fresh: sparse
            .child_obligations(&statement, &header, &reference)
            .unwrap(),
    }];
    let second = sparse.prove_child_fold(&other).unwrap();
    sparse
        .decide_pair(&sparse.fold_children(&other, &second).unwrap())
        .unwrap();
    assert!(sparse.fold_children(&other, &fold).is_err());
    statement.right[0][0] ^= 1;
    let wrong_tag = key.prove(&statement, &header, &words).unwrap();
    assert!(key.verify(&statement, &header, &wrong_tag).is_err());
}

#[test]
#[cfg(feature = "prover")]
fn wg2_field_and_unaligned_tuple_images_match_sparse_reconstruction() {
    use rcs::{
        Protocol, Statement,
        dsl::build::Image,
        protocol::{Wg2, pack_wg2},
    };
    use zoltraak_witness_runtime::allocation::{ComponentRange, Images, Layout};
    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let c = &built.components[0];
    let key = Protocol::vspark(&built, Profile::default()).unwrap();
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
    let make_images = || Images {
        witness: frames.concat().into_boxed_slice(),
        boolean: std::array::from_fn(|j| image(Image::Boolean(j))),
        field: std::array::from_fn(|j| image(Image::Field(j))),
        permutation: [image(Image::Left), image(Image::Right)],
    };
    let mut images = make_images();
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
    // The WG2-only key retains the same matrix and diagnostics but no
    // sparse backing allocation for the ordinary prover.
    let lean = Protocol::vspark_wg2_only(&built, Profile::default()).unwrap();
    assert!(!key.program().tensor.is_empty());
    assert_eq!(lean.program().tensor.capacity(), 0);
    assert_eq!(lean.program_id(), key.program_id());
    assert_eq!(lean.program_stats().unwrap(), key.program_stats().unwrap());
    assert_eq!(lean.channel_stats().unwrap(), key.channel_stats().unwrap());
    let mut workspace = rcs::ProverWorkspace::default();
    for result in [
        lean.prove(&st, &h, &words),
        lean.prove_owned(&st, &h, words.clone()),
        workspace.prove_owned(&lean, &st, &h, words.clone()),
    ] {
        assert!(matches!(
            result,
            Err(rcs::Error::Statement(
                "WG2-only key requires generated images"
            ))
        ));
    }
    assert_eq!(direct, lean.prove_wg2(&st, &h, words.clone(), wg2).unwrap());
    assert_eq!(
        direct,
        workspace
            .prove_wg2(&lean, &st, &h, words.clone(), wg2)
            .unwrap()
    );
    let owned = Wg2 {
        components: &ranges,
        images: make_images(),
        tuple_bits: widths,
    };
    assert_eq!(
        direct,
        lean.prove_wg2_owned(&st, &h, words.clone(), owned, Some(&mut workspace))
            .unwrap()
    );
    lean.verify(&st, &h, &direct).unwrap();
    let children = [rcs::protocol::FoldChild {
        inherited: key.empty_matrix_pair().unwrap(),
        fresh: key.child_obligations(&st, &h, &direct).unwrap(),
    }];
    assert_eq!(
        key.prove_child_fold(&children).unwrap(),
        lean.prove_child_fold(&children).unwrap()
    );

    let wrong = Wg2 {
        tuple_bits: &[[&[131], &[256]]],
        ..wg2
    };
    assert!(key.prove_wg2(&st, &h, words.clone(), wrong).is_err());
    assert!(lean.prove_wg2(&st, &h, words.clone(), wrong).is_err());

    // The verifier derives C from the committed witness and the V-SPARK key,
    // even when the prover takes a shortcut through the generated images.
    images.boolean[2][0] ^= 1;
    let inconsistent = Wg2 {
        components: &ranges,
        images: &images,
        tuple_bits: widths,
    };
    let proof = key.prove_wg2(&st, &h, words.clone(), inconsistent).unwrap();
    let owned = Wg2 {
        components: &ranges,
        images,
        tuple_bits: widths,
    };
    assert_eq!(
        proof,
        key.prove_wg2_owned(&st, &h, words, owned, None).unwrap()
    );
    assert!(key.verify(&st, &h, &proof).is_err());
    assert!(lean.verify(&st, &h, &proof).is_err());
}

#[test]
fn identity_binds_the_layout_and_the_selected_matrix_description() {
    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let profile = Profile::default();
    let key = rcs::Protocol::vspark(&built, profile).unwrap();
    let matrix = key.matrix().matrix_digest();
    let mut bytes = b"RCSkey01".to_vec();
    // Profile, dimensions, component count, then the Keccak flag and slot counts.
    for word in [24u64, 24, 16, 8, 2, 9, 7, 4, 1, 0, 2, 1] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(matrix.0);
    assert_eq!(key.program_id(), rcs::Digest(keccak256::hash(&bytes)));
    // Both the direct prover and the verifier-only build must reproduce this key.
    assert_eq!(
        key.program_id().words(),
        [
            0xb10d_02e4_c203_b45e,
            0x82c8_317f_c260_8a9c,
            0x6efb_a5ac_0f93_8c76,
            0x9fd1_a81a_1cec_c74f,
        ]
    );
    #[cfg(not(feature = "prover"))]
    assert!(key.program().tensor.is_empty());
    let changed = rcs::Protocol::vspark(
        &built,
        Profile {
            y_max: 23,
            ..profile
        },
    )
    .unwrap();
    assert_eq!(changed.matrix().matrix_digest(), matrix);
    assert_ne!(changed.program_id(), key.program_id());

    let mut entries = built.lower_sparse(profile).unwrap();
    let original = rcs::Protocol::naive(entries.clone()).unwrap();
    entries.tensor.pop().unwrap();
    let other = rcs::Protocol::naive(entries).unwrap();
    assert_ne!(original.program_id(), other.program_id());
}

#[test]
fn vspark_decides_the_same_mixed_tensor_including_unaligned_tuples() {
    use rcs::protocol::{Accumulator, VsparkMatrix};
    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let profile = Profile::default();
    let sparse = rcs::Protocol::naive(built.lower_sparse(profile).unwrap()).unwrap();
    let dim = sparse.program().tensor_dimension();
    let id = rcs::Protocol::vspark(&built, profile).unwrap().program_id();
    assert_ne!(id, sparse.program_id());
    for chunk in [1, 3, 8, 16] {
        let v = rcs::Protocol::new(VsparkMatrix::new(&built, profile, chunk).unwrap()).unwrap();
        assert_eq!(v.program_id(), id);
        for point in [
            vec![E::ZERO; dim],
            vec![E::ONE; dim],
            (0..dim as u64)
                .map(|i| E::new(i * 17 + 5, i * i + 2))
                .collect(),
        ] {
            let mut q = Accumulator {
                program_id: id,
                value: v.matrix().eval(&point).unwrap(),
                point,
            };
            assert_eq!(sparse.matrix().eval(&q.point).unwrap(), q.value);
            assert!(sparse.decide_accumulator(&q).is_err());
            v.decide_accumulator(&q).unwrap();
            q.value += E::ONE;
            assert!(v.decide_accumulator(&q).is_err());
            q.value += E::ONE;
            q.program_id.0[0] ^= 1;
            assert!(v.decide_accumulator(&q).is_err());
            q.program_id = id;
            q.point.pop();
            assert!(v.decide_accumulator(&q).is_err());
        }
    }
}

#[cfg(feature = "prover")]
#[test]
fn key_producer_controls_every_tensor_operation() {
    use rcs::{
        Protocol, Result, Statement,
        protocol::{
            F128, FoldChild, Matrix, Program, ProgramMatrix, TemplateClaim, VsparkMatrix,
            pack_frames,
        },
    };
    use std::sync::{Arc, Mutex};
    struct Traced {
        inner: VsparkMatrix,
        calls: Arc<Mutex<Vec<&'static str>>>,
    }
    impl ProgramMatrix for Traced {
        fn program(&self) -> &Program {
            self.inner.program()
        }
        fn matrix_digest(&self) -> rcs::Digest {
            self.inner.matrix_digest()
        }
        fn eval_fresh(&self, q: &TemplateClaim) -> Result<E> {
            self.calls.lock().unwrap().push("fresh");
            self.inner.eval_fresh(q)
        }
    }
    impl Matrix for Traced {
        fn support(&self) -> (&[u128], &[u128]) {
            self.inner.support()
        }
        fn eval(&self, point: &[E]) -> Result<E> {
            self.calls.lock().unwrap().push("point");
            self.inner.eval(point)
        }
        fn forward(&self, columns: &[F128]) -> Vec<F128> {
            self.calls.lock().unwrap().push("forward");
            self.inner.forward(columns)
        }
        fn backward(&self, rows: &[F128]) -> Vec<F128> {
            self.calls.lock().unwrap().push("backward");
            self.inner.backward(rows)
        }
    }
    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let key = Protocol::new(Traced {
        inner: VsparkMatrix::new(&built, Profile::default(), 3).unwrap(),
        calls: calls.clone(),
    })
    .unwrap();
    let frame = built.components[0].reference(&[&[0, 0], &[0, 0]]);
    let (header, words) = pack_frames(key.program(), &[vec![frame]]).unwrap();
    let st = Statement {
        counts: vec![1],
        left: vec![vec![0; 4]],
        right: vec![vec![5, 0, 0], vec![0, 0]],
        log_inv_rate: 1,
    };
    let proof = key.prove(&st, &header, &words).unwrap();
    key.verify(&st, &header, &proof).unwrap();
    assert_eq!(*calls.lock().unwrap(), ["backward", "fresh"]);
    calls.lock().unwrap().clear();
    let children = [FoldChild {
        inherited: key.empty_matrix_pair().unwrap(),
        fresh: key.child_obligations(&st, &header, &proof).unwrap(),
    }];
    let folded = key.prove_child_fold(&children).unwrap();
    // The traced wrapper uses explicit weights. The same key evaluated
    // through the DAG must produce the identical transcript.
    let dag = Protocol::vspark(&built, Profile::default()).unwrap();
    assert_eq!(dag.prove_child_fold(&children).unwrap(), folded);
    assert_eq!(dag.profile_child_fold(&children).unwrap().0, folded);
    let pair = key.fold_children(&children, &folded).unwrap();
    key.decide_pair(&pair).unwrap();
    assert_eq!(
        *calls.lock().unwrap(),
        ["forward", "forward", "backward", "point"]
    );
}

#[cfg(feature = "prover")]
#[component(unconstr_inputs = [128, 4224])]
fn dense_scales(b: &mut Builder) {
    let x = b.to_wtns(b.unconstr_input(0));
    let scaled = b.field_scale(x, E::new(u64::MAX - 1, 0x9ab3_7fc2_d701_8e6b));
    let v = b.field_mul(x, scaled);
    let prefix = b.constant(13, &[39]);
    b.left(&[prefix, scaled]);
    b.left(&[scaled, v]);
    b.right(&[v, x]);
    // The affine constant takes one slot in the sorted live support.
    // A word in this repeated input then straddles column 4096.
    let wide = b.to_wtns(b.unconstr_input(1));
    b.left(&[wide]);
    b.right(&[wide]);
    b.left(&[prefix, wide]);
}

#[cfg(feature = "prover")]
#[test]
fn projected_dense_scales_match_sparse_in_both_directions() {
    use rcs::{Protocol, protocol::F128};
    let built = component_registry!(dense_scales)
        .target(dense_scales::ID)
        .build(&())
        .unwrap();
    let dag = Protocol::vspark(&built, Profile::default()).unwrap();
    let direct = Protocol::naive(dag.program().clone()).unwrap();
    let (a, b) = (dag.matrix(), direct.matrix());
    assert_eq!(a.support(), b.support());
    let vector = |axis: &[u128]| {
        axis.iter()
            .enumerate()
            .map(|(i, &v)| F128::new((v as u64).wrapping_mul(113), 17 + i as u64))
            .collect::<Vec<_>>()
    };
    let (rows, cols) = a.support();
    assert!(a.forward(&vector(cols)) == b.forward(&vector(cols)));
    assert!(a.backward(&vector(rows)) == b.backward(&vector(rows)));
}

#[cfg(feature = "prover")]
#[test]
fn dag_products_match_explicit_equality_weights() {
    use rcs::{Protocol, protocol::F128};
    // Include affine selectors, packed field operations, bit rows, tuple
    // boundaries, repeated placements and more than one component.
    let built = component_registry!(dense_scales, mixed)
        .target(dense_scales::ID)
        .build(&())
        .unwrap();
    let key = Protocol::vspark(&built, Profile::default()).unwrap();
    let p = key.program();
    let sparse = Protocol::naive(p.clone()).unwrap();
    let (m, reference) = (key.matrix(), sparse.matrix());
    assert_eq!(m.support(), reference.support());
    let (rows, cols) = m.support();
    let eq = |point: &[F128], index: u128| {
        point.iter().enumerate().fold(F128::ONE, |v, (i, &r)| {
            v * if (index >> i) & 1 == 0 {
                F128::ONE + r
            } else {
                r
            }
        })
    };
    let dim = p.tensor_dimension();
    let row_bits = 3 + p.output_bits as usize;
    let z = dim - row_bits - 1 - p.input_bits as usize;
    assert_eq!(z, 1);
    for point in [
        vec![F128::ZERO; dim],
        vec![F128::ONE; dim],
        (0..dim as u64)
            .map(|i| F128::new(37 * i + 17, 11 + i * i))
            .collect(),
    ] {
        let (r, c) = point.split_at(row_bits);
        let row = rows.iter().map(|&i| eq(r, i)).collect::<Vec<_>>();
        assert_eq!(m.backward_eq(r), reference.backward(&row));
        for suffix in [&[][..], &[F128::new(3, 9)][..]] {
            let weights = cols
                .iter()
                .map(|&i| eq(c, i) * eq(suffix, i >> (c.len() - suffix.len())))
                .collect::<Vec<_>>();
            assert_eq!(m.forward_eq(c, suffix), reference.forward(&weights));
        }
    }
}

#[cfg(all(feature = "generated-vspark", feature = "prover"))]
#[test]
fn prepared_keys_bind_program_and_version() {
    use rcs::Protocol;
    let built = component_registry!(mixed)
        .target(mixed::ID)
        .build(&())
        .unwrap();
    let profile = Profile::default();
    let (common, extra) = Protocol::prepare_vspark(&built, profile).unwrap();
    // Production borrows embedded data from include_bytes!.
    let common: &'static [u8] = common.leak();
    let extra: &'static [u8] = extra.leak();
    let (loaded, paths) = Protocol::load_vspark(common, extra).unwrap();
    let reference = Protocol::vspark_wg2_only(&built, profile).unwrap();
    assert_eq!(paths, built.paths(built.root));
    assert_eq!(loaded.program_id(), reference.program_id());
    assert_eq!(
        loaded.program_stats().unwrap(),
        reference.program_stats().unwrap()
    );
    assert_eq!(
        loaded.channel_stats().unwrap(),
        reference.channel_stats().unwrap()
    );
    assert_eq!(
        loaded.matrix().linear_layer_stats(),
        reference.matrix().linear_layer_stats()
    );
    assert!(Protocol::load_vspark(extra, common).is_err());
    assert!(Protocol::load_vspark(common, &extra[..extra.len() - 1]).is_err());
    for offset in [8, 12, 16] {
        let mut wrong = common.to_vec();
        wrong[offset] ^= 1;
        assert!(Protocol::load_vspark(wrong.leak(), extra).is_err());
    }
    let (_, other) = Protocol::prepare_vspark(
        &built,
        Profile {
            x_max: 23,
            ..profile
        },
    )
    .unwrap();
    assert!(Protocol::load_vspark(common, other.leak()).is_err());
}
