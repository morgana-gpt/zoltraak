use program::{State, communication::Exchange};

// Decode the emitted tuple boundaries independently of the packing code.
fn rows(result: &writer::Witness) -> [Vec<Vec<u64>>; 2] {
    let mut rows = [Vec::new(), Vec::new()];
    for (component, range) in witness::matrices::PROGRAM
        .components
        .iter()
        .zip(result.components)
    {
        for (side, layout) in [&component.left, &component.right].into_iter().enumerate() {
            for j in 0..range.count {
                let start = range.base.permutation[side] + j * range.stride.permutation[side];
                for tuple in layout.tuples {
                    rows[side].push(
                        tuple
                            .iter()
                            .map(|&(bit, i)| {
                                assert_eq!(component.expressions[i].bits, 64);
                                assert_eq!(bit % 64, 0);
                                result.images.permutation[side][start + bit / 64]
                            })
                            .collect(),
                    );
                }
            }
        }
    }
    for side in &mut rows {
        side.sort();
    }
    rows
}

#[test]
fn overlapping_delegated_responses() {
    let mut state = State::default();
    let (records, results) = witness::wg1(&mut state, &[5, 7]);
    let b = witness::id!(program::component_b) as u64;
    let c = witness::id!(program::component_c) as u64;
    assert_eq!(results, [6, 10]);

    let [a, b1, b2, c1, c2] = records.as_slice() else {
        panic!("expected one A and two instances each of B and C")
    };
    assert_eq!(a.component, witness::id!(program::component_a));
    assert_eq!(a.inputs(), [5, 7]);
    assert_eq!(a.advice(), [1, 2, 3, 4, 5, 6, 10, 3, 14, 5]);
    for item in [b1, b2] {
        assert_eq!(item.component, b as usize);
    }
    for item in [c1, c2] {
        assert_eq!(item.component, c as usize);
        assert!(item.advice().is_empty());
    }
    assert_eq!(b1.inputs(), [5, 1, 2, 3]);
    assert_eq!(b2.inputs(), [7, 4, 5, 6]);
    assert_eq!(b1.advice(), [9]);
    assert_eq!(b2.advice(), [11]);
    assert_eq!(c1.inputs(), [10, 9, 3]);
    assert_eq!(c2.inputs(), [14, 11, 6]);
    drop(state);

    let write = |threads| {
        writer::write(writer::allocate(
            &records,
            threads,
            &writer::BalancedStaticScheduler,
        ))
    };
    let result = write(1);
    assert_eq!(result.images, write(4).images);
    assert_eq!(result.images.witness.len(), 28);
    let [left, right] = rows(&result);
    assert_eq!(left, right);
    let m = (1u64 << 63) | ((a.component as u64) << 2);
    assert_eq!(
        left,
        [
            vec![4, c, 10, 9, 3],
            vec![4, c, 14, 11, 6],
            vec![5, b, 5, 1, 2, 3],
            vec![5, b, 7, 4, 5, 6],
            vec![m, 1, 10],
            vec![m, 4, 14],
            vec![m + 1, 2, 9],
            vec![m + 1, 5, 11],
            vec![m + 2, 3, 3],
            vec![m + 2, 6, 5],
        ]
    );
}

#[test]
fn swapping_delegated_replies_breaks_call_and_message_balance() {
    let (mut records, _) = witness::generate();
    let [_, _, _, first, second] = records.as_mut_slice() else {
        unreachable!()
    };
    std::mem::swap(&mut first.inputs_mut()[2], &mut second.inputs_mut()[2]);
    let result = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ));
    let [left, right] = rows(&result);
    assert_ne!(&left[..2], &right[..2]);
    assert_eq!(&left[2..4], &right[2..4]);
    assert_ne!(&left[4..], &right[4..]);
}

#[test]
fn metadata_counts_creation_sites_only() {
    let counts = &witness::METADATA;
    assert_eq!(counts[witness::id!(program::component_a)].channels, 6);
    assert_eq!(counts[witness::id!(program::component_b)].channels, 0);
    assert_eq!(counts[witness::id!(program::component_c)].channels, 0);
}

#[test]
fn channel_ids_are_allocated_at_execution() {
    let mut state = State::default();
    let (first, _) = witness::wg1(&mut state, &[5, 7]);
    let (second, results) = witness::wg1(&mut state, &[5, 7]);
    assert_eq!(first[0].advice()[..6], [1, 2, 3, 4, 5, 6]);
    assert_eq!(second[0].advice()[..6], [7, 8, 9, 10, 11, 12]);
    assert_eq!(second[1].inputs(), [5, 7, 8, 9]);
    assert_eq!(second[2].inputs(), [7, 10, 11, 12]);
    assert_eq!(results, [6, 10]);
}

#[test]
fn both_delivery_orders_resolve_once() {
    use program::communication::{publish, subscribe};
    use rcs::dsl::build::Scheduler;
    use rcs::dsl::build::{Lane, Plan};
    static PLAN: &[Plan] = &[Plan {
        input_words: 0,
        normalize: None,
        outputs: &[],
        recorded: &[
            Lane {
                bits: 64,
                offset: 0,
                wake: &[],
            },
            Lane {
                bits: 64,
                offset: 1,
                wake: &[],
            },
        ],
        advice_words: 2,
        joins: &[],
        groups: 1,
    }];
    let mut state = State::default();
    state.reserve_channels(&program::ComponentMetadata { channels: 2 });

    let records = Scheduler::run(PLAN, &[()], &mut state, 0, &[], &mut [], |s, _, _, id| {
        let first = s.allocate_channel();
        let second = s.allocate_channel();
        let a = s.dispatcher.port(id, 0).typed();
        let b = s.dispatcher.port(id, 1).typed();
        subscribe(s, first, a);
        publish(s, second, 21);
        assert_eq!(s.dispatcher.advice(id, 0), None);
        assert_eq!(s.dispatcher.advice(id, 1), None);
        subscribe(s, second, b);
        assert_eq!(s.dispatcher.advice(id, 0), None);
        assert_eq!(s.dispatcher.advice(id, 1).unwrap(), [21]);
        publish(s, first, 20);
    });
    assert_eq!(records[0].advice(), [20, 21]);
}

#[test]
fn call_arity_includes_empty_and_wide_payloads() {
    use program::communication::{Call, CommunicationExt};
    use rcs::dsl::build::{Builder, Port, SpawnExt, U};

    #[derive(Default)]
    struct Capture(Vec<u64>);
    impl SpawnExt<64> for Capture {
        fn spawn(&mut self, target: U<64>, args: &[u64], outputs: &[Port]) {
            assert!(outputs.is_empty());
            self.0.extend(target.words());
            self.0.extend_from_slice(args);
        }
    }
    fn check<const N: usize>() {
        let mut builder = Builder::new(&program::ProgramConfig, &[64; N]);
        let tuple = std::array::from_fn::<_, N, _>(|i| builder.to_wtns(builder.unconstr_input(i)));
        builder.call(tuple);
        builder.accept(tuple);
        let component = builder.finish();
        for side in &component.permutation {
            assert_eq!(side.tuples.len(), 1);
            assert_eq!(side.tuples[0].len(), N + 1);
        }

        let words = std::array::from_fn::<_, N, _>(|i| [i as u64 + 9]);
        let lanes = words.each_ref().map(|word| word.as_slice());
        let mut capture = Capture::default();
        Call::invoke(&mut capture, lanes, []);
        assert_eq!(capture.0, words.as_flattened());
    }
    check::<1>();
    check::<2>();
    check::<9>();
}

#[test]
fn spawn_reserves_the_routed_components_channels() {
    use rcs::dsl::build::{Dispatch, Port, Spawn};
    struct Backend;
    impl Dispatch for Backend {
        fn write(&mut self, _: Port, _: impl FnOnce(&mut [u64])) {
            unreachable!()
        }
        type Metadata = program::ComponentMetadata;
        fn metadata(&self, component: usize) -> &'static Self::Metadata {
            &witness::METADATA[component]
        }
        fn dispatch(&mut self, component: usize, _: &[u64], _: &[Port]) {
            assert_eq!(component, witness::id!(program::component_a));
        }
    }
    let mut state = State::default();
    let target = witness::target(witness::id!(program::component_a));
    state.spawn(target, &[5, 7], &[], &mut Backend);
    for id in 1..=6 {
        assert_eq!(state.allocate_channel(), id);
    }
}

#[test]
#[should_panic(expected = "channel budget exhausted")]
fn forwarding_does_not_reserve_channels() {
    let mut state = State::default();
    state.reserve_channels(&witness::METADATA[witness::id!(program::component_b)]);
    state.allocate_channel();
}
