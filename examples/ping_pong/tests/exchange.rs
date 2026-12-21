use program::{
    Event::*,
    State,
    communication::{Exchange, MESSAGE, call_domain},
};

fn sorted<const N: usize>(words: &[u64]) -> Vec<[u64; N]> {
    let (tuples, padding) = words.as_chunks::<N>();
    assert!(padding.is_empty());
    let mut rows = tuples.to_vec();
    rows.sort_unstable();
    rows
}

#[test]
fn overlapping_delegated_responses() {
    let mut state = State::default();
    let mut results = [0; 2];
    let records = witness::wg1(&mut state, &[5, 7], &mut results);
    let b = witness::id!(program::component_b) as u64;
    let c = witness::id!(program::component_c) as u64;
    assert_eq!(results, [6, 10]);
    assert_eq!(
        state.trace,
        [
            Call(b, vec![5, 1, 2, 3]),
            Accept(b, vec![5, 1, 2, 3]),
            Send(1, 10),
            Call(b, vec![7, 4, 5, 6]),
            Accept(b, vec![7, 4, 5, 6]),
            Send(4, 14),
            Receive(1, 10),
            Send(2, 9),
            Receive(2, 9),
            Call(c, vec![10, 9, 3]),
            Accept(c, vec![10, 9, 3]),
            Send(3, 3),
            Receive(3, 3),
            Receive(4, 14),
            Send(5, 11),
            Receive(5, 11),
            Call(c, vec![14, 11, 6]),
            Accept(c, vec![14, 11, 6]),
            Send(6, 5),
            Receive(6, 5),
        ]
    );
    let [a, b1, b2, c1, c2] = records.as_slice() else {
        panic!("expected one A and two instances each of B and C")
    };
    assert_eq!(a.component, witness::id!(program::component_a));
    assert_eq!(a.inputs, [5, 7]);
    assert_eq!(a.advice, [1, 2, 3, 4, 5, 6, 10, 3, 14, 5]);
    for item in [b1, b2] {
        assert_eq!(item.component, b as usize);
    }
    for item in [c1, c2] {
        assert_eq!(item.component, c as usize);
        assert!(item.advice.is_empty());
    }
    assert_eq!(b1.inputs, [5, 1, 2, 3]);
    assert_eq!(b2.inputs, [7, 4, 5, 6]);
    assert_eq!(b1.advice, [9]);
    assert_eq!(b2.advice, [11]);
    assert_eq!(c1.inputs, [10, 9, 3]);
    assert_eq!(c2.inputs, [14, 11, 6]);
    drop(state);

    let write = |threads| {
        writer::write(writer::allocate(
            &records,
            threads,
            &writer::BalancedStaticScheduler,
        ))
        .images
    };
    let images = write(1);
    assert_eq!(images, write(4));
    assert_eq!(images.witness.len(), 28);
    assert_eq!(writer::DOMAINS, [MESSAGE, call_domain(3), call_domain(4)]);
    let [traffic, call_c, call_b] = &images.permutations;
    for side in call_b {
        assert_eq!(sorted(side), [[b, 5, 1, 2, 3], [b, 7, 4, 5, 6]]);
    }
    for side in call_c {
        assert_eq!(sorted(side), [[c, 10, 9, 3], [c, 14, 11, 6]]);
    }
    for side in traffic {
        assert_eq!(
            sorted(side),
            [[1, 10], [2, 9], [3, 3], [4, 14], [5, 11], [6, 5]]
        );
    }
}

#[test]
fn swapping_delegated_replies_breaks_call_and_message_balance() {
    let (mut records, _) = witness::generate();
    let [_, _, _, first, second] = records.as_mut_slice() else {
        unreachable!()
    };
    std::mem::swap(&mut first.inputs[2], &mut second.inputs[2]);
    let images = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ))
    .images;
    let [traffic, call_c, call_b] = &images.permutations;
    assert_eq!(call_b[0], call_b[1]);
    assert_ne!(sorted::<4>(&call_c[0]), sorted::<4>(&call_c[1]));
    assert_ne!(sorted::<2>(&traffic[0]), sorted::<2>(&traffic[1]));
}

#[test]
fn channel_ids_are_allocated_at_execution() {
    let mut state = State::default();
    let mut results = [0; 2];
    let first = witness::wg1(&mut state, &[5, 7], &mut results);
    let second = witness::wg1(&mut state, &[5, 7], &mut results);
    assert_eq!(first[0].advice[..6], [1, 2, 3, 4, 5, 6]);
    assert_eq!(second[0].advice[..6], [7, 8, 9, 10, 11, 12]);
    assert_eq!(second[1].inputs, [5, 7, 8, 9]);
    assert_eq!(second[2].inputs, [7, 10, 11, 12]);
    assert_eq!(results, [6, 10]);
}

#[test]
fn both_delivery_orders_resolve_once() {
    let mut state = State::default();
    let first = state.allocate_channel();
    let second = state.allocate_channel();
    let waiting = state.subscribe(first);
    assert_eq!(waiting.get(), None);
    state.publish(second, 21);
    assert_eq!(waiting.get(), None);
    let ready = state.subscribe(second);
    assert_eq!(ready.get(), Some(21));
    state.publish(first, 20);
    assert_eq!(waiting.get(), Some(20));
    assert_eq!(
        state.trace,
        [
            Send(second, 21),
            Receive(second, 21),
            Send(first, 20),
            Receive(first, 20)
        ]
    );
}

#[test]
fn call_arity_includes_empty_and_wide_payloads() {
    use program::communication::{Accept, Call, CommunicationExt};
    use rcs::dsl::build::{Builder, Port, SpawnExt, U};

    #[derive(Default)]
    struct Capture(Vec<u64>);
    impl SpawnExt<6> for Capture {
        fn spawn(&mut self, target: U<6>, args: &[u64], outputs: &[Port]) {
            assert!(outputs.is_empty());
            self.0.extend(target.words());
            self.0.extend_from_slice(args);
        }
    }
    fn check<const N: usize>() {
        let mut builder = Builder::new(&(), &[6; N]);
        let tuple = std::array::from_fn::<_, N, _>(|i| builder.input(i));
        builder.call(tuple);
        builder.accept(tuple);
        let component = builder.finish();
        let domain = call_domain(N - 1);
        assert_ne!(domain, MESSAGE);
        assert_eq!(component.permutations[&domain].schema, [6; N]);

        let words = std::array::from_fn::<_, N, _>(|i| [i as u64 + 9]);
        let lanes = words.each_ref().map(|word| word.as_slice());
        let mut capture = Capture::default();
        Call::invoke(&mut capture, lanes, []);
        assert_eq!(capture.0, words.as_flattened());
        let mut state = State::default();
        Accept::invoke(&mut state, lanes, []);
        assert_eq!(
            state.trace,
            [program::Event::Accept(
                capture.0[0],
                capture.0[1..].to_vec()
            )]
        );
    }
    check::<1>();
    check::<2>();
    check::<9>();
}
