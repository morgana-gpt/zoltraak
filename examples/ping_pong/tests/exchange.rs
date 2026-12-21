use program::{Event::*, State};
#[test]
fn two_way_exchange() {
    let mut state = State::default();
    let mut result = [0];
    let records = witness::wg1(&mut state, &[5], &mut result);
    assert_eq!(
        state.trace,
        [Spawn(5), ReceivedX(10), SendY(9), ReceivedZ(3), Continue(6)]
    );
    assert_eq!(result, [6]);
    assert_eq!(records.len(), 2);
    let [a, b] = records.as_slice() else {
        unreachable!()
    };
    assert_eq!(a.component, witness::id!(program::component_a));
    assert_eq!(b.component, witness::id!(program::component_b));
    assert_eq!(a.inputs, [5]);
    assert_eq!(a.advice, [10, 3]);
    assert_eq!(b.inputs, [5, 9]);
    assert!(b.advice.is_empty());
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
    assert_eq!(&*images.witness, &[5, 10, 3, 5, 9]);
    let [left, right] = &images.permutations[0];
    assert_eq!(left, right);
    assert_eq!(&**left, &[b.component as u64, 5, 9, 10, 3]);
}
