use rcs::dsl::build::{custom::keccak, *};

#[component(wtns_inputs = [1600])]
fn apply(b: &mut Builder) {
    let result = b.keccak_f(id!(keccak), b.wtns_input(0));
    b.wtns_return([result]);
}

#[test]
fn keccak_after_an_entire_opcode_space_uses_its_dense_port() {
    #[component]
    fn op(_: &mut Builder) {}
    let built = component_registry!(op = 0..=255, apply, keccak)
        .target(apply::ID)
        .build(&())
        .unwrap();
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
    assert!(wg1.contains("fn visit_1("));
    assert!(!wg1.contains("Scheduler"));
    assert!(!built.emit_wg2().contains("evaluate_keccak"));
    assert_eq!(built.lower_vspark().components[1].custom, k.custom());
    for export in [built.emit_matrices(), built.emit_vspark()] {
        assert_eq!(export.matches("CustomComponent::Keccak").count(), 1);
    }
    let p = built.lower_sparse(Default::default()).unwrap();
    assert_eq!(p.components[1].slots, [0, 1]);
    assert!(p.components[1].keccak);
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
#[should_panic(expected = "expected a Keccak input state")]
fn wrong_frame_shape_is_rejected_when_building() {
    let mut b = Builder::new(&(), &[64]);
    b.custom_return(CustomComponent::Keccak, [b.unconstr_input(0)]);
    b.finish();
}
