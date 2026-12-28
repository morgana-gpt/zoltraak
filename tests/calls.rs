use rcs::dsl::build::*;

#[component(wtns_inputs = [64, 64], unconstr_inputs = [16, 8])]
fn echo(b: &mut Builder) {
    let hint = b.unconstr_input(0);
    let extra = b.to_wtns(b.unconstr_input(1));
    b.unconstr_return([hint, extra.into()]);
    // Argument 1 belongs to the call even though the computation ignores it.
    b.wtns_return([b.wtns_input(0)]);
}

#[test]
fn mixed_signature_keeps_executor_lanes_out_of_the_tuple() {
    let p = component_registry!(echo)
        .target(echo::ID)
        .build(&())
        .unwrap();
    let c = &p.components[0];
    let w = c.reference(&[&[7], &[11], &[13], &[17]]);
    assert_eq!(w, [7, 11, 17]);
    assert_eq!(
        c.evaluate_outputs(&w),
        [Some(vec![7]), None, Some(vec![17])]
    );
    assert_eq!(c.permutation[1].layout.bits, 64 * 4 + 8);
    assert_eq!(c.declaration().evaluate(Image::Right, &w), [7, 11, 7, 0, 1]);
}

#[cfg(feature = "prover")]
#[test]
fn public_call_can_supply_the_entrypoint() {
    use rcs::{Statement, Verifier, verifier::pack_frames};
    let p = component_registry!(echo)
        .target(echo::ID)
        .build(&())
        .unwrap();
    let key = Verifier::vspark(&p, Default::default()).unwrap();
    let w = p.components[0].reference(&[&[7], &[11], &[13], &[17]]);
    let (header, words) = pack_frames(key.program(), &[vec![w]]).unwrap();
    let mut st = Statement {
        counts: vec![1],
        left: vec![vec![7, 11, 7, 0, 1]],
        right: vec![],
        log_inv_rate: 1,
    };
    let proof = key.prove(&st, &header, &words).unwrap();
    key.verify(&st, &header, &proof).unwrap();
    st.left[0].pop();
    let missing_end = key.prove(&st, &header, &words).unwrap();
    assert!(key.verify(&st, &header, &missing_end).is_err());
}

#[component(wtns_inputs = [])]
fn empty(b: &mut Builder) {
    b.wtns_return([]);
}

#[component]
fn entry<C: CallConvention>(b: &mut Builder<C>) {
    b.constrain_call(id!(empty), &[], &[]);
}

#[test]
fn omitted_and_empty_inputs_are_distinct() {
    let p = component_registry!(empty, entry)
        .target(entry::ID)
        .build(&())
        .unwrap();
    let [callee, caller] = p.components.as_slice() else {
        unreachable!()
    };
    assert!(caller.permutation[1].tuples.is_empty());
    // Even component zero has a nonzero terminator.
    assert_eq!(caller.declaration().evaluate(Image::Left, &[]), [0, 1]);
    assert_eq!(callee.declaration().evaluate(Image::Right, &[]), [0, 1]);
}

#[test]
fn both_sides_use_the_program_encoder() {
    struct Custom;
    impl Config for Custom {
        const WORD_BITS: usize = 64;
        type Metadata = ();
        const COMPONENT_ID_BITS: usize = 8;
        const FIELD_BITS: usize = 128;
    }
    impl CallConvention for Custom {
        fn call_tuple(
            b: &mut Builder<Self>,
            id: AffineUN,
            args: &[AffineUN],
            results: &[AffineUN],
        ) -> Vec<AffineUN> {
            [args, results, &[id, b.constant(8, &[42])]].concat()
        }
    }
    let p = component_registry!(entry, empty)
        .target(entry::ID)
        .build(&Custom)
        .unwrap();
    for (c, image) in p.components.iter().zip([Image::Left, Image::Right]) {
        assert_eq!(c.declaration().evaluate(image, &[]), [1 | (42 << 8)]);
    }
}

#[component(wtns_inputs = [])]
fn missing(_: &mut Builder) {}

#[test]
#[should_panic(expected = "wtns_inputs requires wtns_return")]
fn missing_return_cannot_silently_drop_a_call() {
    component_registry!(missing)
        .target(missing::ID)
        .build(&())
        .unwrap();
}

#[component(wtns_inputs = [8], unconstr_inputs = [8])]
fn wrong_group(b: &mut Builder) {
    b.wtns_return([b.wtns_input(1)]);
}

#[test]
#[should_panic(expected = "index out of bounds")]
fn witness_indices_cannot_reach_executor_inputs() {
    component_registry!(wrong_group)
        .target(wrong_group::ID)
        .build(&())
        .unwrap();
}

#[component(wtns_inputs = [1])]
fn repeat_once(b: &mut Builder) {
    let again = b.wtns_input(0);
    let stop = b.constant(1, &[0]);
    let data = b.constant(65, &[9, 1]);
    b.finish_loop(again, &[stop], (id!(exit_wide), &[data]));
}

#[component(wtns_inputs = [65])]
fn exit_wide(b: &mut Builder) {
    b.wtns_return([]);
}

#[test]
fn loop_pads_after_encoding_and_selects_literal_payloads_affinely() {
    let p = component_registry!(repeat_once, exit_wide)
        .target(repeat_once::ID)
        .build(&())
        .unwrap();
    let [step, exit] = p.components.as_slice() else {
        unreachable!()
    };
    assert_eq!(step.permutation[0].tuples.len(), 1);
    assert!(step.boolean.rows.is_empty());
    let start = step.reference(&[&[1]]);
    let last = step.reference(&[&[0]]);
    let done = exit.reference(&[&[9, 1]]);
    let mut repeat = step.declaration().evaluate(Image::Right, &last);
    repeat.resize(3, 0);
    assert_eq!(step.declaration().evaluate(Image::Left, &start), repeat);
    assert_eq!(
        step.declaration().evaluate(Image::Left, &last),
        exit.declaration().evaluate(Image::Right, &done)
    );
    #[cfg(feature = "prover")]
    {
        use rcs::{Statement, Verifier, verifier::pack_frames};
        let key = Verifier::vspark(&p, Default::default()).unwrap();
        let st = Statement {
            counts: vec![2, 1],
            left: vec![step.declaration().evaluate(Image::Right, &start)],
            right: vec![],
            log_inv_rate: 1,
        };
        for (second, valid) in [(last, true), (start.clone(), false)] {
            let frames = [vec![start.clone(), second], vec![done.clone()]];
            let (header, words) = pack_frames(key.program(), &frames).unwrap();
            let proof = key.prove(&st, &header, &words).unwrap();
            assert_eq!(key.verify(&st, &header, &proof).is_ok(), valid);
        }
    }
}

#[test]
#[should_panic(expected = "selection requires a single bit")]
fn selection_rejects_a_word_even_for_identical_arms() {
    let mut b = Builder::new(&(), &[]);
    let word = b.constant(2, &[1]);
    helpers::select(&mut b, word, word, word);
}

#[component(wtns_inputs = [1])]
fn bad_context(b: &mut Builder) {
    let wide = b.constant(2, &[0]);
    b.finish_loop(b.wtns_input(0), &[wide], (id!(empty), &[]));
}

#[test]
#[should_panic(expected = "width mismatch")]
fn loop_context_must_match_even_when_the_exit_is_different() {
    component_registry!(bad_context, empty)
        .target(bad_context::ID)
        .build(&())
        .unwrap();
}

#[test]
fn acceptance_precedes_the_body_and_supplies_the_receipt() {
    use std::cell::Cell;
    struct Opcode(Cell<usize>);
    impl Config for Opcode {
        type Metadata = ();
        const WORD_BITS: usize = 64;
        const COMPONENT_ID_BITS: usize = 64;
        const FIELD_BITS: usize = 128;
    }
    impl CallConvention for Opcode {
        fn accept(b: &mut Builder<Self>, ids: ComponentIds<'_>, args: &[AffineUN]) -> AffineUN {
            assert_eq!(b.config().0.replace(1), 0);
            let [opcode] = args else {
                panic!("executor-only input leaked into accept")
            };
            let expected = b.constant(64, &[ids.single().unwrap() as u64]);
            b.assert_and(*opcode, *opcode, expected);
            *opcode
        }
    }
    #[component(wtns_inputs = [64], unconstr_inputs = [8])]
    fn op(b: &mut Builder<Opcode>) {
        assert_eq!(b.config().0.replace(2), 1);
        assert_eq!(b.component_id(), b.wtns_input(0));
        b.wtns_return([b.component_id()]);
    }
    let config = Opcode(Cell::new(0));
    let program = component_registry!(op, op = 0, op = 0)
        .target(op::ID)
        .build(&config)
        .unwrap();
    assert_eq!(config.0.get(), 2);
    let c = &program.components[0];
    assert!(c.satisfies(&[0]));
    assert!(!c.satisfies(&[1]));
    assert_eq!(c.declaration().evaluate(Image::Right, &[1]), [1, 1, 1, 1]);
}
