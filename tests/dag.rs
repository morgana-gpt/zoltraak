use rcs::dsl::build::*;

conformation!(UNCHANGED);

#[component(wtns_inputs = [1, 64, 64], unconstr_inputs = [1])]
fn maybe_swap(b: &mut Builder) {
    let flip = b.wtns_input(0);
    let x = b.wtns_input(1);
    let y = b.wtns_input(2);
    if b.decide(b.unconstr_input(0)) {
        b.share_as(UNCHANGED);
        let zero = b.constant(1, &[0]);
        b.assert_and(flip, flip, zero);
        return b.wtns_return([x, y]);
    }
    if b.branch(flip) {
        return b.wtns_return([y, x]);
    }
    b.share_as(UNCHANGED);
    b.wtns_return([x, y]);
}

#[test]
fn private_hint_is_free_and_both_sides_of_branch_are_constrained() {
    for path in [&[true][..], &[false, true], &[false, false]] {
        let c = component_registry!(maybe_swap)
            .target(maybe_swap::ID)
            .preview(&(), path)
            .unwrap();
        let swap = path == [false, true];
        assert_eq!(c.conformation(), (!swap).then_some(UNCHANGED));
        assert!(
            c.decisions()
                .iter()
                .map(|d| d.taken)
                .eq(path.iter().copied())
        );
        assert_eq!(c.witnesses().count(), 3);
        assert_eq!(c.boolean.rows.len(), 1);
        for flip in [0, 1] {
            for hint in [0, 1] {
                let w = c.reference(&[&[flip], &[42], &[17], &[hint]]);
                assert_eq!(c.satisfies(&w), flip == u64::from(swap));
                let expected = if swap { [17, 42] } else { [42, 17] };
                assert_eq!(c.evaluate_outputs(&w), expected.map(|n| Some(vec![n])));
            }
        }
    }
}

#[test]
fn matching_modes_and_exact_path_length() {
    conformation!(BY_COLS, Witnesses);
    conformation!(BY_ROWS, Targets);
    assert_eq!(UNCHANGED.matching, Matching::Ordered);
    assert_eq!(BY_COLS.matching, Matching::Witnesses);
    assert_eq!(BY_ROWS.matching, Matching::Targets);
    let registry = component_registry!(maybe_swap);
    let target = registry.target(maybe_swap::ID);
    assert!(target.preview(&(), &[true, false]).is_err());
}

#[test]
#[should_panic(expected = "DAG lowering is unavailable")]
fn legacy_build_never_silently_selects_a_path() {
    let _ = component_registry!(maybe_swap)
        .target(maybe_swap::ID)
        .build(&());
}

#[test]
#[should_panic(expected = "DAG decisions require one bit")]
fn reject_wide_hint() {
    #[component(unconstr_inputs = [2])]
    fn bad(b: &mut Builder) {
        b.decide(b.unconstr_input(0));
    }
    let _ = component_registry!(bad)
        .target(bad::ID)
        .preview(&(), &[true]);
}
