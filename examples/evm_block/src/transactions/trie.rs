//! Independent visits under the final state root, all at the same depth.
//! The parent still runs the generated fork and reads all sixteen kinds.
use super::*;
use std::collections::VecDeque;

const VISITS: [usize; 6] = [
    witness::id!(evm::trie::keep),
    witness::id!(evm::trie::storage),
    witness::id!(evm::trie::account),
    witness::id!(evm::trie::sibling),
    witness::id!(evm::trie::fork),
    witness::id!(evm::trie::extension),
];

struct Child {
    target: usize,
    args: [u64; 11],
    result: [u64; 10],
    rows: writer::SparseRecords,
}

// During tests check the actual detached account and storage walks, as
// well as synthetic forks. A queued row belongs to the parent's FIFO.
#[cfg(test)]
struct Synchronous<R>(Option<R>);

#[cfg(test)]
impl<R: RecordSink> RecordSink for Synchronous<R> {
    fn record(&mut self, id: usize, inputs: &[u64], advice: &[u64]) {
        self.0
            .as_mut()
            .expect("unexpected queued trie work")
            .record(id, inputs, advice);
    }
    fn root_complete(&mut self) {
        self.0 = None;
    }
}

fn child_sink(rows: &mut writer::SparseRecords) -> impl RecordSink + '_ {
    let sink = rows.sink();
    #[cfg(test)]
    let sink = Synchronous(Some(sink));
    sink
}

impl Child {
    fn visit(kind: u8, mut child: Coordinator, first: [u64; 11], digit: usize) -> Self {
        let target = VISITS[usize::from(kind)];
        // The address, depth and both starts are common. The low nibble
        // of the prefix selects the child in the parent's generated loop.
        let mut args = first;
        args[5] |= digit as u64;
        let mut rows = writer::SparseRecords::default();
        let result = witness::wg1_at_into(&mut child, target, &args, &mut child_sink(&mut rows));
        assert!(child.trie_complete(), "unfinished state subtree");
        Self {
            target,
            args,
            result,
            rows,
        }
    }
}

pub(super) struct Split {
    phase: usize,
    rows: Vec<writer::SparseRecords>,
}

impl Split {
    // The head has moved in front of the preceding transaction's tail.
    // The other two phases remain in their original positions.
    pub(super) fn insert(self, groups: &mut Vec<writer::SparseRecords>) {
        let first = groups.len() - 3;
        let after = if self.phase == 0 {
            first
        } else {
            first + self.phase + 1
        };
        groups.splice(after..after, self.rows);
    }
}

pub(super) fn finish(
    state: &mut Coordinator,
    args: &[u64],
    groups: &mut [writer::SparseRecords; 3],
) -> Option<Split> {
    let mut suffix = writer::SparseRecords::default();
    let mut replies = VecDeque::new();
    let mut split = None;
    {
        let [head, body, tail] = groups;
        let mut sink = Segment {
            groups: &mut [head.sink(), body.sink(), tail.sink(), suffix.sink()],
            phase: 0,
            next: None,
        };
        let [] = witness::wg1_batched(
            state,
            NEXT,
            args,
            &mut sink,
            |state, sink, id, args, out| {
                if replies.is_empty() {
                    if split.is_some() || !state.trie_ready() || !VISITS.contains(&id) {
                        return false;
                    }
                    let first: [u64; 11] = args.try_into().unwrap();
                    assert_eq!(first[0], 0, "expected account trie");
                    assert_eq!(first[5] & 15, 0, "expected child zero");
                    let children = state.take_trie_children().unwrap();
                    let batch: Vec<_> = children
                        .into_par_iter()
                        .enumerate()
                        .map(|(i, (kind, child))| Child::visit(kind, child, first, i))
                        .collect();
                    replies = batch.into();
                    // The next parent row follows the children. Preserve the
                    // prefix and move only stream owners into the ordered list.
                    split = Some(Split {
                        phase: sink.phase,
                        rows: Vec::with_capacity(17),
                    });
                    sink.groups.swap(sink.phase, 3);
                }
                let child = replies.pop_front().unwrap();
                assert_eq!(id, child.target);
                assert_eq!(args, child.args);
                out.copy_from_slice(&child.result);
                split.as_mut().unwrap().rows.push(child.rows);
                true
            },
        );
        assert!(sink.next.is_none(), "extra transaction");
    }
    assert!(replies.is_empty() && state.trie_complete());
    if let Some(ref mut group) = split {
        group.rows.push(suffix);
    }
    split
}

#[test]
fn splice_places_children_and_suffix_in_the_active_phase() {
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(|| {
            // With two segments the ordinary swaps give H0 B0 H1 T0 B1 T1.
            // Use distinct rows of the same component so their order is visible.
            let marker = |tag| {
                let mut state = Coordinator::default();
                evm::trie::Proof::Opaque {
                    len: 32,
                    bytes: [tag; 4],
                }
                .seed(&mut state);
                let mut rows = writer::SparseRecords::default();
                let _: [u64; 10] =
                    witness::wg1_at_into(&mut state, VISITS[0], &[0; 11], &mut rows.sink());
                rows
            };
            let write = |groups: &[writer::SparseRecords]| {
                writer::write_sparse_groups(groups, None, |jobs| {
                    for job in jobs {
                        job.run();
                    }
                })
            };
            for (phase, order) in [(0, [0, 1, 2, 6, 7, 3, 4, 5]), (1, [0, 1, 2, 3, 4, 6, 7, 5])] {
                let mut groups = (0..6).map(marker).collect();
                Split {
                    phase,
                    rows: vec![marker(6), marker(7)],
                }
                .insert(&mut groups);
                let expected = write(&order.map(marker));
                let actual = write(&groups);
                assert!(actual.components == expected.components);
                assert!(actual.images == expected.images, "phase {phase}");
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[cfg(test)]
fn requests() -> (Coordinator, [u64; 3]) {
    let witness = crate::decode_witness(include_bytes!("../../tests/data/requests.json")).unwrap();
    crate::Input::from_rlp(include_bytes!("../../tests/data/requests.rlp"), witness)
        .unwrap()
        .seed()
        .unwrap()
}

#[test]
fn generated_postlude_really_splits_the_state_root() {
    // Witness equality alone cannot tell whether the batch hook ran.
    rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .stack_size(128 << 20)
        .build_scoped(
            |thread| thread.run(),
            |pool| {
                pool.install(|| {
                    let (mut state, args) = requests();
                    let mut memo = CallMemo::new(usize::MAX);
                    let ([], first) = trace(&mut state, RUN, &args, &mut memo);
                    let mut start = first.unwrap();
                    for _ in 0..args[0] {
                        state.begin_recording();
                        let ([], next) = trace(&mut state, NEXT, &start, &mut memo);
                        drop(state.finish_recording());
                        start = next.unwrap();
                    }

                    let mut groups = std::array::from_fn(|_| writer::SparseRecords::default());
                    let split = finish(&mut state, &start, &mut groups)
                        .expect("expected a state-root fork");
                    assert_eq!(split.phase, 1, "the final system call ran from the queue");
                    assert_eq!(split.rows.len(), 17, "sixteen visits and the parent suffix");
                    assert!(state.trie_complete());
                })
            },
        )
        .unwrap();
}

#[test]
fn generated_child_arguments_keep_a_long_prefix() {
    use evm::trie::Proof;

    // The first 61 nibbles are common. Digit 15 changes only bits 8..12
    // of the full key, or bits 0..4 of the child's 62-nibble prefix.
    let prefix = [0xabc0_1234_5678_9000, 0x1234, 0x5678, 0xabcd_1234_5678_9012];
    let child = move |i| match i {
        0 => Proof::Sibling {
            path: prefix,
            payload: vec![1],
        },
        15 => {
            let mut path = prefix;
            path[0] |= 15 << 8;
            Proof::Extension {
                path,
                end: 63,
                child: [42; 4],
            }
        }
        _ => Proof::Empty,
    };
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(move || {
            for scope in [0, 1] {
                let mut state = Coordinator::default();
                Proof::Split {
                    path: prefix,
                    depth: 61,
                    children: Box::new(std::array::from_fn(child)),
                }
                .seed(&mut state);
                let mut calls = Vec::new();
                let root = [scope, scope, 0, 0, 0, 0, 0, 0, 0, 0, 0];
                let _: [u64; 10] = witness::wg1_batched(
                    &mut state,
                    VISITS[4],
                    &root,
                    &mut Synchronous(Some(Discard)),
                    |_, _, id, args, _| {
                        if VISITS.contains(&id) {
                            calls.push((id, <[u64; 11]>::try_from(args).unwrap()));
                        }
                        false
                    },
                );
                assert!(state.trie_complete());
                assert_eq!(calls.len(), 16);
                let first = calls[0].1;
                assert_eq!(first[4], 62);
                assert_ne!(first[8], 0);
                for (i, (target, args)) in calls.into_iter().enumerate() {
                    let mut state = Coordinator::default();
                    child(i).seed(&mut state);
                    let kind = match i {
                        0 => 3,
                        15 => 5,
                        _ => 0,
                    };
                    let visit = Child::visit(kind, state, first, i);
                    assert_eq!((visit.target, visit.args), (target, args));
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn declining_a_ready_fork_preserves_the_entire_serial_stream() {
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(|| {
            let (mut serial, args) = requests();
            let (expected, []) = witness::wg1(&mut serial, &args);
            let (mut state, args) = requests();
            let mut actual = Vec::<witness::Instance>::new();
            let mut offered = 0;
            let [] = witness::wg1_batched(
                &mut state,
                RUN,
                &args,
                &mut actual,
                |state, _, id, inputs, _| {
                    if state.trie_ready() {
                        assert!(VISITS.contains(&id));
                        assert_eq!(inputs[0], 0);
                        assert_eq!(inputs[5] & 15, 0);
                        offered += 1;
                    }
                    // Let the first child consume its proof on the parent.
                    // No later sibling or nested storage fork may rearm it.
                    false
                },
            );
            assert_eq!(offered, 1);
            assert!(state.trie_complete());
            assert_eq!(actual.len(), expected.len());
            for (index, (a, b)) in actual.iter().zip(&expected).enumerate() {
                assert_eq!(a, b, "WG1 record {index}");
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
