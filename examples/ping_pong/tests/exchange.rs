use program::{CALL_B, CALL_C, Event::*, MESSAGE, State};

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
    assert_eq!(
        state.trace,
        [
            SpawnB(5),
            ReceivedX(10),
            SendY(9),
            DelegateToC {
                x: 10,
                y: 9,
                channel: 13
            },
            ReceivedZ(3),
            Continue(6)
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
    assert_eq!(b.inputs, [5, 9, 13]);
    assert_eq!(c.inputs, [10, 9, 13]);
    assert!(b.advice.is_empty() && c.advice.is_empty());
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
    assert_eq!(&*images.witness, &[5, 10, 3, 5, 9, 13, 10, 9, 13]);
    assert_eq!(writer::DOMAINS, [CALL_B, CALL_C, MESSAGE]);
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
