use zoltraak_witness_runtime::discovery::{Dispatch, Execution, Frame, Plan, Scheduler, channel};

// A one-input component with one pending child result. The second group
// publishes that result plus one. No Rust recursion on descent or return.
static PLANS: &[Plan] = &[Plan {
    inputs: &[6],
    outputs: &[6],
    slots: &[6],
    recorded: 1,
    locals: 0,
    groups: &[&[], &[0]],
}];

fn countdown(
    state: &mut Execution<'_, (), Scheduler>,
    _: usize,
    group: usize,
    id: usize,
    frame: &mut Frame,
) {
    if group == 0 {
        let depth = frame.inputs[0];
        let (send, receive) = channel::<u64>();
        if depth == 0 {
            send.send(0);
        } else {
            state.dispatcher.dispatch(0, &[depth - 1], &[send.into()]);
        }
        state.dispatcher.bind(id, frame, 0, receive.into());
    } else {
        frame.outputs[0].send(frame.slots[0].words()[0] + 1);
    }
}

#[test]
fn deep_calls_use_a_bounded_native_stack() {
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(|| {
            let mut output = [0];
            let records = Scheduler::run(PLANS, &mut (), 0, &[20_000], &mut output, countdown);
            assert_eq!(output, [20_001]);
            assert_eq!(records.len(), 20_001);
            for (i, r) in records.iter().enumerate() {
                assert_eq!(r.inputs, [20_000 - i as u64]);
                assert_eq!(r.advice, r.inputs);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
#[should_panic(expected = "WG1 deadlock")]
fn unresolved_dependency() {
    Scheduler::run(PLANS, &mut (), 0, &[0], &mut [0], |_, _, _, _, _| {});
}
#[test]
#[should_panic(expected = "resolved twice")]
fn duplicate_resolution() {
    let (sender, _) = channel::<u64>();
    sender.send(1);
    sender.send(2);
}

#[test]
fn reversed_publication_preserves_record_order_and_wakes_each_group_once() {
    static PLAN: &[Plan] = &[Plan {
        inputs: &[],
        outputs: &[],
        slots: &[6, 6],
        recorded: 2,
        locals: 0,
        groups: &[&[], &[0], &[1], &[0, 1]],
    }];
    let mut trace = Vec::new();
    let records = Scheduler::run(
        PLAN,
        &mut trace,
        0,
        &[],
        &mut [],
        |state, _, group, id, frame| {
            state.state.push(group);
            if group == 0 {
                let (first, x) = channel::<u64>();
                let (second, y) = channel::<u64>();
                state.dispatcher.bind(id, frame, 0, x.into());
                state.dispatcher.bind(id, frame, 1, y.into());
                second.send(20);
                first.send(10);
            }
        },
    );
    assert_eq!(trace, [0, 2, 1, 3]);
    assert_eq!(records[0].advice, [10, 20]);
}

#[test]
fn nested_dispatch_checks_concrete_limb_count_and_padding() {
    static MULTI: &[Plan] = &[Plan {
        inputs: &[7, 3],
        outputs: &[],
        slots: &[],
        recorded: 0,
        locals: 0,
        groups: &[&[]],
    }];
    let run = |mut child: &[u64]| {
        Scheduler::run(
            MULTI,
            &mut child,
            0,
            &[0, 0, 0],
            &mut [],
            |state, _, _, _, frame| {
                if frame.inputs[0] == 0 {
                    state.dispatcher.dispatch(0, state.state, &[]);
                }
            },
        )
    };
    let records = run(&[1, 2, 255]);
    assert_eq!(records[1].inputs, [1, 2, 255]);
    for bad in [&[1, 2][..], &[1, 2, 3, 4], &[1, 2, 256]] {
        assert!(std::panic::catch_unwind(|| run(bad)).is_err());
    }
}
