use program::{
    Event::*,
    State,
    communication::{CALL_2, CALL_3, Exchange, MESSAGE},
};

fn messages(words: &[u64]) -> Vec<[u64; 2]> {
    let (tuples, padding) = words.as_chunks::<2>();
    assert!(padding.is_empty());
    let mut sorted = tuples.to_vec();
    sorted.sort_unstable();
    sorted
}

#[test]
fn delegated_response() {
    let mut state = State::default();
    let mut result = [0];
    let records = witness::wg1(&mut state, &[5], &mut result);
    let b_id = witness::id!(program::component_b) as u64;
    let c_id = witness::id!(program::component_c) as u64;
    assert_eq!(
        state.trace,
        [
            Call(b_id, vec![5, 13]),
            Accept(b_id, vec![5, 13]),
            Send(11, 10),
            Receive(11, 10),
            Send(12, 9),
            Receive(12, 9),
            Call(c_id, vec![10, 9, 13]),
            Accept(c_id, vec![10, 9, 13]),
            Send(13, 3),
            Receive(13, 3)
        ]
    );
    assert_eq!(result, [6]);
    let [a, b, c] = records.as_slice() else {
        panic!("expected one instance each of A, B and C")
    };
    assert_eq!(a.component, witness::id!(program::component_a));
    assert_eq!(b.component, witness::id!(program::component_b));
    assert_eq!(c.component, witness::id!(program::component_c));
    assert_eq!(a.inputs, [5]);
    assert_eq!(a.advice, [10, 3]);
    assert_eq!(b.inputs, [5, 13]);
    assert_eq!(c.inputs, [10, 9, 13]);
    assert_eq!(b.advice, [9]);
    assert!(c.advice.is_empty());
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
    // Only ordinary inputs, numeric IDs and resolved advice survive WG1.
    assert_eq!(&*images.witness, &[5, 10, 3, 5, 13, 9, 10, 9, 13]);
    assert_eq!(writer::DOMAINS, [CALL_2, CALL_3, MESSAGE]);
    let [call_b, call_c, traffic] = &images.permutations;
    for side in call_b {
        assert_eq!(&**side, &[b.component as u64, 5, 13]);
    }
    for side in call_c {
        assert_eq!(&**side, &[c.component as u64, 10, 9, 13]);
    }
    for side in traffic {
        assert_eq!(messages(side), [[11, 10], [12, 9], [13, 3]]);
    }
}

#[test]
fn redirecting_the_reply_breaks_both_call_and_message_balance() {
    let (mut records, _) = witness::generate();
    let c = records
        .iter_mut()
        .find(|r| r.component == witness::id!(program::component_c))
        .unwrap();
    c.inputs[2] = 11;
    let images = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ))
    .images;
    let [call_b, call_c, traffic] = &images.permutations;
    assert_eq!(call_b[0], call_b[1]);
    assert_ne!(call_c[0], call_c[1]);
    assert_ne!(messages(&traffic[0]), messages(&traffic[1]));
}

#[test]
fn both_delivery_orders_resolve_once() {
    let mut state = State::default();
    let waiting = state.subscribe(40);
    assert_eq!(waiting.get(), None);
    state.publish(41, 21);
    assert_eq!(waiting.get(), None);
    let ready = state.subscribe(41);
    assert_eq!(ready.get(), Some(21));
    state.publish(40, 20);
    assert_eq!(waiting.get(), Some(20));
    assert_eq!(
        state.trace,
        [Send(41, 21), Receive(41, 21), Send(40, 20), Receive(40, 20)]
    );
}
