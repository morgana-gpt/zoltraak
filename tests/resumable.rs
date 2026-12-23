use zoltraak_witness_runtime::discovery::{
    Deliver, Dispatch, Execution, Lane, Plan, Scheduler, Wake,
};

// A one-input component with one pending child result. The second group
// publishes that result plus one. No Rust recursion on descent or return.
static PLANS: &[Plan] = &[Plan {
    input_words: 1,
    normalize: None,
    outputs: &[64],
    joins: &[],
    advice_words: 1,
    recorded: &[Lane::new(
        0,
        1,
        64,
        &[Wake {
            group: 1,
            counter: None,
        }],
    )],
    entry: 0,
    groups: 2,
}];

fn countdown(state: &mut Execution<'_, (), Scheduler>, _: usize, group: usize, id: usize) {
    if group == 0 {
        let depth = state.dispatcher.inputs(id)[0];
        let dst = state.dispatcher.port(id, 0);
        if depth == 0 {
            state.deliver(&dst.typed(), 0u64);
        } else {
            state.dispatcher.dispatch(0, &[depth - 1], &[dst]);
        }
    } else {
        let value = state.dispatcher.advice(id, 0).unwrap()[0] + 1;
        state.dispatcher.output(id, 0, 0, &[value]);
    }
}

#[test]
fn deep_calls_use_a_bounded_native_stack() {
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(|| {
            let mut output = [0];
            let records = Scheduler::run(
                PLANS,
                &[(); PLANS.len()],
                &mut (),
                0,
                &[20_000],
                &mut output,
                countdown,
            );
            assert_eq!(output, [20_001]);
            assert_eq!(records.len(), 20_001);
            for (i, r) in records.iter().enumerate() {
                assert_eq!(r.inputs(), [20_000 - i as u64]);
                assert_eq!(r.advice(), r.inputs());
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
#[should_panic(expected = "WG1 deadlock")]
fn unresolved_dependency() {
    Scheduler::run(
        PLANS,
        &[(); PLANS.len()],
        &mut (),
        0,
        &[0],
        &mut [0],
        |_, _, _, _| {},
    );
}
fn publish_twice(
    first: u64,
    second: u64,
) -> (Vec<zoltraak_witness_runtime::discovery::Instance>, [u64; 1]) {
    let mut output = [0];
    let records = Scheduler::run(
        PLANS,
        &[()],
        &mut (first, second, 0usize),
        0,
        &[0],
        &mut output,
        |state, _, group, id| {
            state.state.2 += 1;
            if group == 0 {
                let dst = state.dispatcher.port(id, 0).typed();
                let first = state.state.0;
                state.deliver(&dst, first);
                let second = state.state.1;
                state.deliver(&dst, second);
            } else {
                assert_eq!(state.state.2, 2, "consumer must run once");
                let value = state.dispatcher.advice(id, 0).unwrap()[0];
                state.dispatcher.output(id, 0, 0, &[value]);
            }
        },
    );
    (records, output)
}

#[test]
fn equal_publications_wake_once() {
    let (records, output) = publish_twice(7, 7);
    assert_eq!(output, [7]);
    assert_eq!(records[0].advice(), [7]);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "WG1 overwrite changed value")]
fn differing_publications_are_checked_in_debug() {
    publish_twice(1, 2);
}

#[cfg(not(debug_assertions))]
#[test]
fn differing_publications_keep_latest_value_in_release() {
    let (records, output) = publish_twice(1, 2);
    assert_eq!(output, [2]);
    assert_eq!(records[0].advice(), [2]);
}

#[test]
fn all_delivery_paths_share_publication_accounting() {
    let mut output = [0];
    let mut visits = 0;
    let records = Scheduler::run(
        PLANS,
        &[()],
        &mut visits,
        0,
        &[7],
        &mut output,
        |state, _, group, id| {
            *state.state += 1;
            if group == 0 {
                let dst = state.dispatcher.port(id, 0);
                state.deliver(&dst.typed(), 7u64);
                state.dispatcher.record(id, 0, &[7]);
                // Generated offsets and wake edges match PLANS above.
                unsafe {
                    state.dispatcher.record_static(
                        id,
                        0,
                        1,
                        &[7],
                        &[Wake {
                            group: 1,
                            counter: None,
                        }],
                    );
                }
            } else {
                state.dispatcher.output(id, 0, 0, &[7]);
                // Output flag 1 follows the only recorded lane.
                unsafe {
                    state.dispatcher.output_static(id, 0, 1, 0, &[7]);
                }
                state.dispatcher.output_from_frame::<1, 1>(id, 0, 1, 0);
            }
        },
    );
    assert_eq!(visits, 2);
    assert_eq!(output, [7]);
    assert_eq!(records[0].advice(), [7]);
}

#[cfg(not(debug_assertions))]
#[test]
fn later_overwrite_does_not_rerun_consumers_and_records_latest_for_wg2() {
    static PLAN: &[Plan] = &[Plan {
        entry: 0,
        groups: 3,
        recorded: &[Lane::new(
            0,
            1,
            64,
            &[
                Wake {
                    group: 1,
                    counter: None,
                },
                Wake {
                    group: 2,
                    counter: None,
                },
            ],
        )],
        ..PLANS[0]
    }];
    let mut output = [0];
    let mut visits = [0; 3];
    let records = Scheduler::run(
        PLAN,
        &[()],
        &mut visits,
        0,
        &[0],
        &mut output,
        |state, _, group, id| {
            state.state[group] += 1;
            match group {
                0 => state.dispatcher.record(id, 0, &[1]),
                1 => {
                    let value = state.dispatcher.advice(id, 0).unwrap()[0];
                    state.dispatcher.output(id, 0, 0, &[value]);
                }
                2 => state.dispatcher.record(id, 0, &[2]),
                _ => unreachable!(),
            }
        },
    );
    assert_eq!(visits, [1, 1, 1]);
    assert_eq!(output, [1]); // Already-computed WG1 output is not recomputed.
    assert_eq!(records[0].advice(), [2]); // WG2 consumes the latest frame value.
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "WG1 overwrite changed value")]
fn differing_root_outputs_are_checked_in_debug() {
    static PLAN: &[Plan] = &[Plan {
        input_words: 0,
        normalize: None,
        outputs: &[64],
        joins: &[],
        advice_words: 0,
        recorded: &[],
        entry: 0,
        groups: 1,
    }];
    Scheduler::run(PLAN, &[()], &mut (), 0, &[], &mut [0], |state, _, _, id| {
        state.dispatcher.output(id, 0, 0, &[1]);
        state.dispatcher.output(id, 0, 0, &[2]);
    });
}

#[test]
fn reversed_publication_preserves_record_order_and_wakes_each_group_once() {
    static PLAN: &[Plan] = &[Plan {
        input_words: 0,
        normalize: None,
        outputs: &[],
        joins: &[2],
        advice_words: 2,
        recorded: &[
            Lane::new(
                0,
                0,
                64,
                &[
                    Wake {
                        group: 1,
                        counter: None,
                    },
                    Wake {
                        group: 3,
                        counter: Some(0),
                    },
                ],
            ),
            Lane::new(
                1,
                1,
                64,
                &[
                    Wake {
                        group: 2,
                        counter: None,
                    },
                    Wake {
                        group: 3,
                        counter: Some(0),
                    },
                ],
            ),
        ],
        entry: 0,
        groups: 4,
    }];
    let mut trace = Vec::new();
    let records = Scheduler::run(
        PLAN,
        &[(); PLAN.len()],
        &mut trace,
        0,
        &[],
        &mut [],
        |state, _, group, id| {
            state.state.push(group);
            if group == 0 {
                for (k, v) in [(1, 20u64), (0, 10)] {
                    let dst = state.dispatcher.port(id, k).typed();
                    state.deliver(&dst, v);
                    // Republishing must not enable a join or queue a tasklet twice.
                    state.deliver(&dst, v);
                }
            }
        },
    );
    assert_eq!(trace, [0, 2, 1, 3]);
    assert_eq!(records[0].advice(), [10, 20]);
}

#[test]
fn nested_dispatch_checks_limb_count_and_normalizes_narrow_inputs() {
    static MULTI: &[Plan] = &[Plan {
        input_words: 3,
        normalize: Some(|words| words[2] &= 255),
        outputs: &[],
        joins: &[],
        advice_words: 0,
        recorded: &[],
        entry: 0,
        groups: 1,
    }];
    let run = |mut child: &[u64]| {
        Scheduler::run(
            MULTI,
            &[(); MULTI.len()],
            &mut child,
            0,
            &[0, 0, 0],
            &mut [],
            |state, _, _, id| {
                if state.dispatcher.inputs(id)[0] == 0 {
                    state.dispatcher.dispatch(0, state.state, &[]);
                }
            },
        )
    };
    let records = run(&[1, 2, 255]);
    assert_eq!(records[1].inputs(), [1, 2, 255]);
    assert_eq!(run(&[1, 2, 256])[1].inputs(), [1, 2, 0]);
    for bad in [&[1, 2][..], &[1, 2, 3, 4]] {
        assert!(std::panic::catch_unwind(|| run(bad)).is_err());
    }
}

#[test]
fn wide_reply_fans_out_to_multiple_destinations() {
    static PLAN: &[Plan] = &[Plan {
        input_words: 0,
        normalize: None,
        outputs: &[],
        joins: &[],
        advice_words: 4,
        entry: 0,
        groups: 1,
        recorded: &[Lane::new(0, 0, 128, &[]), Lane::new(1, 2, 128, &[])],
    }];
    for mut early in [false, true] {
        let records = Scheduler::run(
            PLAN,
            &[(); PLAN.len()],
            &mut early,
            0,
            &[],
            &mut [],
            |state, _, _, id| {
                let value = (19u128 << 64) | 7;
                let order = if *state.state { [0, 1] } else { [1, 0] };
                for k in order {
                    state.deliver(&state.dispatcher.port(id, k).typed(), value);
                }
            },
        );
        assert_eq!(records[0].advice(), [7, 19, 7, 19]);
    }
}

#[test]
#[should_panic(expected = "foreign WG1 destination")]
fn stale_destination_cannot_write_to_another_run() {
    let mut saved = None;
    for _ in 0..2 {
        Scheduler::run(
            PLANS,
            &[()],
            &mut saved,
            0,
            &[0],
            &mut [0],
            |state, _, group, id| {
                if group == 0 {
                    let dst = *state.state.get_or_insert(state.dispatcher.port(id, 0));
                    state.deliver(&dst.typed(), 42u64);
                } else {
                    state.dispatcher.output(id, 0, 0, &[42]);
                }
            },
        );
    }
}

#[test]
#[should_panic(expected = "wrong destination width")]
fn destination_width_is_checked_before_writing() {
    Scheduler::run(PLANS, &[()], &mut (), 0, &[0], &mut [0], |s, _, _, id| {
        let _ = s.dispatcher.port(id, 0).typed::<u32>();
    });
}

#[test]
#[should_panic(expected = "nonzero WG1 padding")]
fn bad_destination_padding_does_not_release_a_tasklet() {
    static PLAN: &[Plan] = &[Plan {
        input_words: 0,
        normalize: None,
        outputs: &[],
        joins: &[],
        entry: 0,
        groups: 1,
        advice_words: 1,
        recorded: &[Lane::new(0, 0, 8, &[])],
    }];
    Scheduler::run(PLAN, &[()], &mut (), 0, &[], &mut [], |s, _, _, id| {
        let dst = s.dispatcher.port(id, 0);
        s.dispatcher.write(dst, |words| words[0] = 256);
    });
}

#[test]
fn assignment_flags_span_multiple_words() {
    const N: usize = usize::BITS as usize + 1;
    static PLAN: &[Plan] = &[Plan {
        input_words: 0,
        normalize: None,
        outputs: &[64; N],
        joins: &[],
        entry: 0,
        groups: 1,
        advice_words: 0,
        recorded: &[],
    }];
    let mut output = [0; N];
    Scheduler::run(PLAN, &[()], &mut (), 0, &[], &mut output, |s, _, _, id| {
        for i in (0..N).rev() {
            s.dispatcher.output(id, i, i, &[i as u64]);
        }
    });
    assert_eq!(output, std::array::from_fn(|i| i as u64));
}

const WIDE: Plan = Plan {
    input_words: 0,
    normalize: None,
    outputs: &[],
    joins: &[],
    entry: 0,
    groups: 1,
    advice_words: 2,
    recorded: &[Lane::new(0, 0, 128, &[])],
};

#[test]
fn unwinding_a_partial_fill_does_not_publish_or_leak_it() {
    let records = Scheduler::run(&[WIDE], &[()], &mut (), 0, &[], &mut [], |s, _, _, id| {
        let dst = s.dispatcher.port(id, 0);
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            s.dispatcher.write(dst, |words| {
                words[1] = 99;
                panic!("aborted advice");
            });
        }));
        assert!(failed.is_err());
        assert_eq!(s.dispatcher.advice(id, 0), None);
        s.dispatcher.write(dst, |words| words[0] = 42);
        assert_eq!(s.dispatcher.advice(id, 0).unwrap(), [42, 0]);
    });
    assert_eq!(records[0].advice(), [42, 0]);
}

#[test]
#[should_panic(expected = "incomplete WG1 frame layout")]
fn missing_lane_cannot_publish_an_uninitialized_suffix() {
    static BAD: &[Plan] = &[Plan {
        advice_words: 3,
        ..WIDE
    }];
    Scheduler::run(BAD, &[()], &mut (), 0, &[], &mut [], |s, _, _, id| {
        s.dispatcher.record(id, 0, &[1, 2]);
    });
}

#[test]
#[should_panic(expected = "unpublished WG1 lane")]
fn incorrect_tasklet_accounting_cannot_publish_an_unwritten_lane() {
    Scheduler::run(&[WIDE], &[()], &mut (), 0, &[], &mut [], |s, _, _, _| {
        assert!(s.dispatcher.continue_here());
    });
}

#[test]
#[should_panic(expected = "noncontiguous WG1 lane layout")]
fn overlapping_lanes_cannot_hide_a_hole() {
    static BAD: &[Plan] = &[Plan {
        recorded: &[Lane::new(0, 0, 64, &[]), Lane::new(1, 0, 64, &[])],
        ..WIDE
    }];
    Scheduler::run(BAD, &[()], &mut (), 0, &[], &mut [], |s, _, _, id| {
        s.dispatcher.record(id, 0, &[1]);
        s.dispatcher.record(id, 1, &[2]);
    });
}

#[test]
fn static_frame_reads_survive_dispatch_and_forward_without_local_arrays() {
    let mut output = [99];
    let records = Scheduler::run(
        PLANS,
        &[()],
        &mut (),
        0,
        &[80],
        &mut output,
        |state, _, group, id| {
            if group == 0 {
                let depth = state.dispatcher.read_words::<0, 1>(id)[0];
                let dst = state.dispatcher.port(id, 0);
                if depth == 0 {
                    // A disjoint lane in the same allocation.
                    state.dispatcher.write(dst, |words| words[0] = depth);
                } else {
                    // This grows and reallocates the frame table; the address
                    // still resolves the original instance afterwards.
                    state.dispatcher.dispatch(0, &[depth - 1], &[dst]);
                    assert_eq!(state.dispatcher.read_words::<0, 1>(id), [depth]);
                }
            } else {
                // WGC would prove lane 0 published before this group runs.
                // Non-root instances forward directly into their parent's
                // recorded lane, and the root copies into its final output.
                state.dispatcher.output_from_frame::<1, 1>(id, 0, 1, 0);
            }
        },
    );
    assert_eq!(output, [0]);
    assert_eq!(records.len(), 81);
    assert!(records.iter().all(|frame| frame.advice() == [0]));
}

#[test]
fn two_children_can_publish_to_the_same_destination() {
    static PROGRAM: &[Plan] = &[
        Plan { ..PLANS[0] },
        Plan {
            input_words: 0,
            normalize: None,
            outputs: &[64],
            joins: &[],
            advice_words: 0,
            recorded: &[],
            entry: 0,
            groups: 1,
        },
    ];
    let mut output = [0];
    let mut visits = Vec::new();
    let records = Scheduler::run(
        PROGRAM,
        &[(); 2],
        &mut visits,
        0,
        &[0],
        &mut output,
        |state, component, group, id| {
            state.state.push((component, group));
            if component == 1 {
                state.dispatcher.output(id, 0, 0, &[9]);
            } else if group == 0 {
                let dst = state.dispatcher.port(id, 0);
                state.dispatcher.dispatch(1, &[], &[dst]);
                // Dispatch validates routing, but must accept an alias of dst.
                state.dispatcher.dispatch(1, &[], &[dst]);
            } else {
                let value = state.dispatcher.advice(id, 0).unwrap()[0];
                state.dispatcher.output(id, 0, 0, &[value]);
            }
        },
    );
    assert_eq!(output, [9]);
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].advice(), [9]);
    assert_eq!(visits, [(0, 0), (1, 0), (0, 1), (1, 0)]);
}

#[test]
fn typed_delivery_across_publication_words() {
    const N: usize = usize::BITS as usize + 1;
    static LANES: [Lane; N] = {
        let mut lanes = [const { Lane::new(0, 0, 64, &[]) }; N];
        let mut i = 0;
        while i < N {
            lanes[i] = Lane::new(i, i + 1, 64, &[]);
            i += 1;
        }
        lanes
    };
    static PLAN: &[Plan] = &[Plan {
        input_words: 1,
        advice_words: N,
        recorded: &LANES,
        ..WIDE
    }];
    let records = Scheduler::run(PLAN, &[()], &mut (), 0, &[99], &mut [], |s, _, _, id| {
        for i in (0..N).rev() {
            let dst = s.dispatcher.port_static(id, &LANES[i]);
            s.deliver(&dst.typed(), i as u64);
            assert_eq!(s.dispatcher.advice(id, i), Some(&[i as u64][..]));
        }
    });
    assert_eq!(records[0].inputs(), &[99]);
    assert_eq!(
        records[0].advice(),
        std::array::from_fn::<_, N, _>(|i| i as u64)
    );
}

#[test]
fn partial_typed_encoder_receives_zeroed_words_after_failed_fill() {
    struct LowWord(u64);
    impl zoltraak_witness_runtime::discovery::AdviceValue for LowWord {
        const BITS: usize = 128;
        fn decode(words: &[u64]) -> Self {
            Self(words[0])
        }
        fn encode(self, words: &mut [u64]) {
            assert_eq!(words, &[0, 0]);
            words[0] = self.0;
        }
    }
    let records = Scheduler::run(&[WIDE], &[()], &mut (), 0, &[], &mut [], |s, _, _, id| {
        let dst = s.dispatcher.port(id, 0);
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            s.dispatcher.write(dst, |words| {
                words[1] = 99;
                panic!("aborted");
            });
        }));
        assert!(failed.is_err());
        s.deliver(&dst.typed(), LowWord(42));
    });
    assert_eq!(records[0].advice(), [42, 0]);
}

#[test]
#[should_panic(expected = "nonzero advice padding")]
fn typed_delivery_rejects_noncanonical_padding() {
    struct Invalid;
    impl zoltraak_witness_runtime::discovery::AdviceValue for Invalid {
        const BITS: usize = 65;
        const WRITES_ALL: bool = true;
        fn decode(_: &[u64]) -> Self {
            Self
        }
        fn encode(self, words: &mut [u64]) {
            words.copy_from_slice(&[0, 2]);
        }
    }
    static PLAN: &[Plan] = &[Plan {
        recorded: &[Lane::new(0, 0, 65, &[])],
        ..WIDE
    }];
    Scheduler::run(PLAN, &[()], &mut (), 0, &[], &mut [], |s, _, _, id| {
        s.deliver(&s.dispatcher.port(id, 0).typed(), Invalid);
    });
}

#[test]
fn waiting_destination_can_be_borrowed_in_place_and_reused() {
    use zoltraak_witness_runtime::discovery::{Destination, SplitDelivery};

    let mut waiting: Option<Destination<u64>> = None;
    let mut output = [0];
    let records = Scheduler::run(
        PLANS,
        &[()],
        &mut waiting,
        0,
        &[0],
        &mut output,
        |s, _, group, id| {
            if group == 0 {
                *s.state = Some(s.dispatcher.port(id, 0).typed());
                let (slot, delivery) = s.split_delivery();
                let dst = slot.as_ref().unwrap();
                delivery.deliver(dst, 37);
                delivery.deliver(dst, 37);
            } else {
                assert!(s.state.take().is_some(), "consumer woke twice");
                s.dispatcher.output_from_frame::<1, 1>(id, 0, 1, 0);
            }
        },
    );
    assert_eq!(output, [37]);
    assert_eq!(records[0].advice(), [37]);
    assert!(waiting.is_none());
}
