use rcs::dsl::build::{custom::keccak, *};

#[component(wtns_inputs = [1600])]
fn apply(b: &mut Builder) {
    let result = b.keccak_f(id!(keccak), b.wtns_input(0));
    b.wtns_return([result]);
}

#[test]
fn keccak_after_an_entire_opcode_space_uses_its_dense_port() {
    #[component(unconstr_inputs = [1])]
    fn op(b: &mut Builder) {
        b.decide(b.unconstr_input(0));
    }
    let built = component_registry!(op = 0..=255, apply, keccak)
        .target(apply::ID)
        .build(&())
        .unwrap();
    assert_eq!(built.paths(0), [0, 3]);
    assert_eq!(built.component_ids(2).single(), Some(257));
    let image = built.components[built.root]
        .declaration()
        .evaluate(Image::Left, &[0; 50]);
    assert_eq!(&image[..2], &[0, 2]);
}

#[test]
fn dynamic_keccak_id_is_constrained_separately_from_the_dense_port() {
    #[component(wtns_inputs = [64, 1600])]
    fn dynamic(b: &mut Builder) {
        let result = b.keccak_f(b.wtns_input(0), b.wtns_input(1));
        b.wtns_return([result]);
    }
    let built = component_registry!(dynamic, keccak = 258)
        .target(dynamic::ID)
        .build(&())
        .unwrap();
    let c = &built.components[built.root];
    let target = c.witnesses().find(|x| x.expression.bits() == 64).unwrap();
    let mut w = vec![0; c.witness.stride_words];
    let offset = c.witness.offset(target.location) / 64;
    w[offset] = 258;
    assert!(c.satisfies(&w));
    assert_eq!(&c.declaration().evaluate(Image::Left, &w)[..2], &[0, 1]);
    w[offset] = 1;
    assert!(!c.satisfies(&w));
}

#[test]
fn custom_component_has_only_a_boundary_frame() {
    let built = component_registry!(apply, keccak)
        .target(apply::ID)
        .build(&())
        .unwrap();
    let k = &built.components[1];
    assert_eq!(k.custom(), Some(CustomComponent::Keccak));
    assert_eq!(k.frame_words(), 50);
    assert_eq!(k.witnesses().count(), 0);
    assert!(k.boolean.rows.is_empty());
    assert!(k.permutation.iter().all(|side| side.tuples.is_empty()));
    let wg1 = built.emit_wg1::<()>();
    assert!(wg1.contains("wg1_rcs__dsl__build__custom__keccak::visit::<1,"));
    assert!(!wg1.contains("Scheduler"));
    assert!(!built.emit_wg2().contains("evaluate_keccak"));
    assert_eq!(built.lower_vspark().components[1].custom, k.custom());
    for export in [built.emit_matrices(), built.emit_vspark()] {
        assert_eq!(export.matches("CustomComponent::Keccak").count(), 1);
    }
    let p = built.lower_sparse(Default::default()).unwrap();
    assert_eq!(p.components[1].slots, [0, 1]);
    assert_eq!(p.components[1].custom, Some(CustomComponent::Keccak));
    assert!(p.tensor.iter().all(|e| e.component == 0));
    assert_eq!(p.tuple_words, 52);
}

#[test]
#[should_panic(expected = "custom component has DSL witnesses")]
fn custom_relation_cannot_silently_discard_dsl_rows() {
    let mut b = Builder::new(&(), &[1600]);
    let x = b.unconstr_input(0);
    b.to_wtns(x);
    b.custom_return(CustomComponent::Keccak, [x]);
    b.finish();
}

#[test]
#[should_panic(expected = "expected a Keccak input and output")]
fn wrong_frame_shape_is_rejected_when_building() {
    let mut b = Builder::new(&(), &[64]);
    b.custom_return(CustomComponent::Keccak, [b.unconstr_input(0)]);
    b.finish();
}

#[test]
fn mul256_has_a_unique_fixed_boundary_and_requires_bitz() {
    use rcs::dsl::build::custom::mul256;
    let built = component_registry!(mul256 = 302)
        .target(mul256::ID)
        .build(&())
        .unwrap();
    let c = &built.components[0];
    assert_eq!(c.custom(), Some(CustomComponent::Mul256));
    assert_eq!(c.frame_words(), 16);
    assert_eq!(c.witnesses().count(), 0);
    assert!(c.boolean.rows.is_empty() && c.field.rows.is_empty());
    assert!(built.emit_vspark().contains("CustomComponent::Mul256"));
    assert!(!built.emit_wg2().contains("evaluate_mul256"));
    let layout = built.lower_sparse(Default::default());
    assert_eq!(layout.is_ok(), cfg!(feature = "bitz"));
    if let Ok(mut p) = layout {
        assert_eq!((p.input_bits, p.tuple_words), (10, 18));
        p.components.push(p.components[0]);
        assert!(rcs::Protocol::naive(p).is_err());
    }
    assert!(
        component_registry!(mul256 = 302..=303)
            .target(mul256::ID)
            .build(&())
            .is_err()
    );
}

#[test]
#[should_panic(expected = "expected a Mul256 input and output")]
fn mul256_requires_both_halves() {
    let mut b = Builder::new(&(), &[512]);
    let half = b.constant(256, &[0; 4]).into();
    b.custom_return(CustomComponent::Mul256, [half]);
    b.finish();
}

#[test]
fn frame_order_and_relation_checks_are_shared_by_source_and_dsl() {
    use rcs::CustomComponent::{Keccak, Mul256};
    use rcs::dsl::build::custom::mul256;
    let built = component_registry!(keccak, mul256)
        .target(keccak::ID)
        .build(&())
        .unwrap();
    let input = [17; 25];
    let mut output = input;
    keccak256::keccak_f(&mut output);
    let permutation = [output, input].concat();
    let mut product = vec![0; 16];
    product[0] = 7;
    product[4] = 11;
    product[8] = 77;
    for (id, (kind, mut frame)) in [(Keccak, permutation), (Mul256, product)]
        .into_iter()
        .enumerate()
    {
        let component = &built.components[id];
        assert_eq!(component.custom(), Some(kind));
        assert!(component.satisfies(&frame));
        let (input, output) = kind.split_frame(&frame).unwrap();
        let source = kind.callable(id);
        let tuple: Vec<_> = source.right[0].iter().map(|x| x.evaluate(&frame)).collect();
        assert_eq!(tuple, [&[0, id as u64][..], input, output].concat());
        assert_eq!(tuple.len(), kind.tuple_words());
        assert!(!component.satisfies(&frame[1..]));
        frame[0] ^= 1;
        assert!(!component.satisfies(&frame));
    }
}

#[test]
fn layout_encoding_keeps_exactly_one_relation() {
    use rcs::protocol::Component;
    use serde_json::json;
    for (custom, json) in [
        (None, json!({"keccak":false, "slots":[0,1]})),
        (
            Some(CustomComponent::Keccak),
            json!({"keccak":true, "slots":[0,1]}),
        ),
        (
            Some(CustomComponent::Mul256),
            json!({"keccak":false, "mul256":true, "slots":[0,1]}),
        ),
    ] {
        let c = Component {
            custom,
            slots: [0, 1],
        };
        assert_eq!(serde_json::to_value(c).unwrap(), json);
        assert_eq!(serde_json::from_value::<Component>(json).unwrap(), c);
    }
    for invalid in [
        json!({"keccak":true, "mul256":true, "slots":[0,1]}),
        json!({"keccak":false, "extra":true, "slots":[0,1]}),
    ] {
        assert!(serde_json::from_value::<Component>(invalid).is_err());
    }
}

#[test]
fn statement_counts_include_zero_width_calls_and_reject_overflow() {
    use zoltraak_witness_runtime::allocation::{ComponentRange, Layout, Witness};

    let empty = ComponentRange {
        count: 0,
        base: Layout::ZERO,
        stride: Layout::ZERO,
    };
    let mut witness = Witness {
        components: [
            empty,
            ComponentRange {
                count: u32::MAX as usize,
                ..empty
            },
        ],
        images: Default::default(),
    };
    assert_eq!(witness.counts().unwrap(), [0, u32::MAX]);
    if let Some(over_limit) = (u32::MAX as usize).checked_add(1) {
        witness.components[1].count = over_limit;
        assert!(witness.counts().is_err());
    }
}

#[test]
fn fixture_checks_require_a_valid_relation_and_matching_calls() {
    use zoltraak_witness_runtime::allocation::{ComponentRange, Images, Layout, Witness};

    let built = component_registry!(keccak)
        .target(keccak::ID)
        .build(&())
        .unwrap();
    let input = [11; 25];
    let mut output = input;
    keccak256::keccak_f(&mut output);
    let mut witness = Witness {
        components: [ComponentRange {
            count: 1,
            base: Layout::ZERO,
            stride: Layout {
                witness: 50,
                ..Layout::ZERO
            },
        }],
        images: Images {
            witness: [output, input].concat().into_boxed_slice(),
            ..Default::default()
        },
    };
    let call = [&[0, 0][..], &input, &output].concat();
    assert_eq!(
        witness.retained_bytes(),
        std::mem::size_of_val(&witness) + 50 * 8
    );
    assert!(built.check_witness(&witness, [vec![call.clone()], vec![]]));
    assert!(!built.check_witness(&witness, [vec![], vec![]]));
    assert!(!built.check_witness(&witness, [vec![call.clone(), call.clone()], vec![]]));
    // Both sides agree, but the declared output is wrong.
    let mut wrong = call;
    wrong[27] ^= 1;
    witness.images.witness[0] ^= 1;
    assert!(!built.check_witness(&witness, [vec![wrong], vec![]]));
}
