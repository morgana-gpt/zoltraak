use super::{Evm, HOT_WIDTHS, backend::*, hints::*};
use rcs::dsl::build::{Builder, SpawnExt, U, component, component_registry};

#[test]
#[should_panic(expected = "shared EVM dispatch IDs must fit in one byte")]
fn shared_handler_rejects_unreachable_ids() {
    #[component(wtns_inputs = HOT_WIDTHS)]
    fn handler(b: &mut Builder<Evm>) {
        b.wtns_return([]);
    }
    component_registry!(handler = 255..=256)
        .target(handler::ID)
        .build(&Evm)
        .unwrap();
}

#[test]
#[should_panic(expected = "shared EVM handlers require HOT_WIDTHS")]
fn shared_handler_requires_an_authenticated_hot_context() {
    #[component(wtns_inputs = [], unconstr_inputs = HOT_WIDTHS)]
    fn handler(b: &mut Builder<Evm>) {
        b.wtns_return([]);
    }
    component_registry!(handler = 0..=255)
        .target(handler::ID)
        .build(&Evm)
        .unwrap();
}

#[derive(Default)]
struct Recorder {
    state: Coordinator,
    rows: Vec<Vec<u64>>,
}

impl EvmState for Recorder {
    fn evm(&mut self) -> &mut Coordinator {
        &mut self.state
    }
}

impl SpawnExt<64> for Recorder {
    fn spawn(&mut self, _: U<64>, inputs: &[u64]) {
        self.rows.push(inputs.to_vec());
    }
}

fn word(value: u64) -> U<256> {
    U::from_words([value, 0, 0, 0])
}

#[test]
fn frame_fields_keep_independent_predecessors_until_retirement() {
    let mut s = Coordinator::default();
    let born = (1_u64 << 40) | 4;
    let account = U::from_words([77, 1, 0]);
    let caller = U::from_words([88, 2, 0]);
    begin(&mut s, U::from_words([1]));
    open_frame(
        &mut s,
        born,
        account,
        caller,
        word(99),
        U::from_words([0, 0]),
    );
    let mut read = |step, mask| {
        let (a, c, v, addr, from, value) =
            frame_info(&mut s, born, U::from_words([step]), U::from_words([mask]));
        assert_eq!((addr, from, value), (account, caller, word(99)));
        [a, c, v].map(|t| t.words()[0])
    };
    assert_eq!(read(5, 1), [4, 4, 4]);
    assert_eq!(read(6, 4), [5, 4, 4]);
    assert_eq!(read(7, 2), [5, 4, 6]);
    assert_eq!(read(8, 7), [5, 7, 6]);
    assert_eq!(read(9, 1), [8, 8, 8]);
    assert_eq!(read(10, 0), [9, 8, 8]);
    assert!(s.frames.is_empty());
}

#[test]
fn undo_records_follow_mutations_across_domains_and_reads() {
    let mut r = Recorder::default();
    let storage = U::from_words([0]);
    let transient = U::from_words([9]);
    let account = U::from_words([1, 3, 2]);
    let key = word(42);
    let time = 9_u64 << 40;
    begin(&mut r, U::from_words([9]));
    open_slot(&mut r, storage, account, key, word(4));
    write_slot(&mut r, storage, account, key, time + 1, word(5));
    // Child begins at tick 2. Grandchild success retains both undo entries.
    write_slot(&mut r, transient, account, key, time + 3, word(6));
    write_slot(&mut r, storage, account, key, time + 5, word(7));
    assert_eq!(
        read_slot(&mut r, storage, account, key, time + 6).1,
        word(7)
    );
    let target = U::from_words([0]);
    let (_, head, after, restored) = rewind(&mut r, target, U::from_words([7]), U::from_words([2]));
    assert_eq!(
        (head.words(), after.words(), restored.words()),
        ([5], [9], [1])
    );
    assert_eq!(r.rows.len(), 2);
    assert_eq!(
        read_slot(&mut r, storage, account, key, time + 10),
        (time + 8, word(5))
    );
    assert_eq!(
        read_slot(&mut r, transient, account, key, time + 11),
        (time + 9, word(0))
    );
    let (_, _, after, restored) = rewind(&mut r, target, U::from_words([12]), U::from_words([0]));
    assert_eq!((after.words(), restored.words()), ([13], [0]));
    assert_eq!(
        read_slot(&mut r, storage, account, key, time + 14),
        (time + 13, word(4))
    );
}

#[test]
fn settlement_sorts_transient_keys_and_keeps_the_dense_allocations() {
    let mut r = Recorder::default();
    begin(&mut r, U::from_words([1]));
    let time = 1_u64 << 40;
    let domain = U::from_words([1]);
    let target = U::from_words([0]);
    let large = U::from_words([1, 0, 1]);
    let small = U::from_words([u64::MAX, 0, 0]);
    for (i, account) in [large, small, large].into_iter().enumerate() {
        read_slot(&mut r, domain, account, word(0), time + i as u64 + 1);
    }
    r.state.levels.push(Default::default());
    write_scratch(&mut r, 0, U::from_words([4]), word(123));
    let ram = (1 << 21) + 17;
    write_scratch(&mut r, ram, U::from_words([5]), word(77));
    let capacity = r.state.levels[0].ram.capacity();
    close_local(&mut r, time + 6, target, target);
    assert_eq!(r.rows.len(), 4);
    assert_eq!(&r.rows[2][8..11], &small.words());
    assert_eq!(&r.rows[3][8..11], &large.words());
    assert!(r.state.slots.is_empty());
    assert_eq!(r.state.levels[0].ram.capacity(), capacity);
    begin(&mut r, U::from_words([2]));
    assert_eq!(
        read_scratch(&mut r, ram, U::from_words([1]), U::from_words([0])).1,
        word(0)
    );
}

#[test]
fn reusing_a_depth_zeroes_only_the_first_observation() {
    let mut r = Coordinator::default();
    r.levels.push(Default::default());
    let addr = 1 << 21;
    write_scratch(&mut r, addr, U::from_words([1]), word(77));
    let birth = U::from_words([2]);
    // The first record retains the prior raw word so the history balances.
    let prior = read_scratch(&mut r, addr, U::from_words([3]), birth);
    assert_eq!(prior.1, word(77));
    assert_eq!(r.scratch(addr).word, [0; 4]);
    patch_scratch(&mut r, addr, U::from_words([3]), word(3));
    assert_eq!(
        read_scratch(&mut r, addr, U::from_words([4]), birth).1,
        word(3)
    );
}

#[test]
#[should_panic(expected = "publish consecutive images in order")]
fn cannot_return_to_an_earlier_image() {
    let mut state = Coordinator::default();
    publish(&mut state, 1, 0, word(1));
    publish(&mut state, 2, 0, word(2));
    publish(&mut state, 1, 1, word(3));
}

#[test]
#[should_panic(expected = "publish consecutive images in order")]
fn cannot_skip_an_image() {
    publish(&mut Coordinator::default(), 2, 0, word(1));
}

#[test]
#[should_panic(expected = "start each image at word zero")]
fn cannot_skip_the_start_of_an_image() {
    publish(&mut Coordinator::default(), 1, 1, word(1));
}

#[test]
#[should_panic(expected = "publish consecutive words exactly once")]
fn a_second_publication_cannot_replace_code() {
    let mut state = Coordinator::default();
    publish(&mut state, 1, 0, word(1));
    publish(&mut state, 1, 0, word(2));
}

#[test]
fn signed_transactions_replay_independently_in_reverse_order() {
    use crate::{
        transaction::buffer::{input_len, input_word},
        trie::ordered::plan,
    };

    fn run(r: &mut Recorder, i: u32) -> ([(u64, U<256>); 4], Vec<Vec<u64>>) {
        let tx = 4 + u64::from(i);
        let t = tx << 40;
        let image = 4 + i;
        let owner = U::from_words([tx, 0, 0]);
        let account = U::from_words([1, 0, 0]);
        let aux = U::from_words([3 << 24]);
        let storage = U::from_words([0]);
        // Progress::save opens these before the transaction's begin hint.
        open_slot(r, aux, owner, word(2), word(tx));
        begin(r, U::from_words([tx]));
        open_frame(r, t + 1, owner, account, word(0), U::from_words([0, 0]));
        assert_eq!(input_len(r, image), 33);
        for index in 0..2 {
            let data = input_word(r, image, index);
            publish(r, image, index, data);
        }
        let prior = code_word(r, 1, 0, t + 2);
        assert_eq!(code_word(r, 1, 0, t + 3).0, t + 2);
        assert_eq!(code_word(r, image, 1, t + 4), (0, word(tx)));
        let (stamp, old, _, _) = write_slot(r, storage, account, word(42), t + 5, word(tx));
        write_slot(r, U::from_words([tx]), account, word(0), t + 6, word(9));
        write_slot(r, storage, account, word(42), t + 7, word(99));
        let target = U::from_words([0]);
        rewind(r, target, U::from_words([8]), U::from_words([6]));
        let restored = read_slot(r, storage, account, word(42), t + 10);
        assert_eq!(restored, (t + 9, word(tx)));
        assert_eq!(
            write_scratch(r, 0, U::from_words([11]), word(tx)),
            (U::from_words([0]), word(0))
        );
        frame_info(r, t + 1, U::from_words([12]), U::from_words([0]));
        for tree in [0, 1] {
            plan::record(r, tree, i, word(tx), 32);
        }
        assert_eq!(close_slot(r, aux, owner, word(2)), (0, word(tx)));
        let last = close_code(r, image, 1);
        release(r, target, target, target, U::from_words([13]));
        close_local(r, t + 14, target, target);
        (
            [prior, (stamp, old), restored, last],
            std::mem::take(&mut r.rows),
        )
    }

    fn initial() -> Recorder {
        let mut serial = Recorder::default();
        begin(&mut serial, U::from_words([3]));
        // Three header images precede the envelopes. Another input follows.
        for image in 1..=6 {
            let id = serial
                .state
                .supply_input(vec![image; if image < 4 { 1 } else { 33 }]);
            if image < 4 {
                publish(&mut serial, id, 0, word(u64::from(image)));
            }
        }
        for key in [42, 43] {
            open_slot(
                &mut serial,
                U::from_words([0]),
                U::from_words([1, 0, 0]),
                word(key),
                word(3),
            );
        }
        serial
    }
    let mut serial = initial();
    let mut trace = initial();
    let mut jobs = Vec::new();
    for i in 0..2 {
        let expected = run(&mut serial, i);
        assert!(!expected.1.is_empty());
        trace.state.begin_recording();
        let (reads, jobs_issued) = run(&mut trace, i);
        let seed = trace.state.finish_recording();
        assert_eq!(expected.0, reads);
        assert!(jobs_issued.is_empty());
        assert_eq!(seed.slots.len(), 1);
        assert_eq!(seed.prior_code.len(), 1);
        assert!(seed.code.is_empty() && seed.levels.is_empty());
        assert_eq!(seed.buffers, [vec![4 + i as u8; 33]]);
        jobs.push((i, seed, expected));
    }
    for (i, state, expected) in jobs.into_iter().rev() {
        let mut replay = Recorder {
            state,
            rows: vec![],
        };
        assert_eq!(run(&mut replay, i), expected);
    }
}

#[test]
fn signed_transaction_records_lazy_slots_after_resolution() {
    use crate::{
        storage::{ACCOUNT_DOMAIN, FRESH_DOMAIN},
        trie::raw::Witness,
    };
    let mut serial = Coordinator {
        prestate: Some(Witness::new(keccak256::hash(&[0x80]), vec![])),
        ..Default::default()
    };
    let run = |s: &mut Coordinator| {
        let owner = U::from_words([1, 2, 0]);
        begin(s, U::from_words([4]));
        for (domain, key, step) in [(0, 5, 1), (ACCOUNT_DOMAIN, 4, 2), (FRESH_DOMAIN, 5, 3)] {
            let t = (4 << 40) + step;
            let observed = read_slot(s, U::from_words([domain.into()]), owner, word(key), t);
            assert_eq!(observed, (0, word(0)));
        }
    };
    serial.begin_recording();
    run(&mut serial);
    let mut seed = serial.finish_recording();
    assert!(serial.prestate.is_some() && seed.prestate.is_none());
    assert_eq!(seed.slots.len(), 3);
    run(&mut seed);
}

#[test]
fn recording_keeps_slot_values_before_begin_and_after_repeated_reads() {
    let owner = U::from_words([7, 0, 0]);
    let storage = U::from_words([0]);
    let (previous, now) = (3u64 << 40, 4u64 << 40);
    let mut serial = Coordinator::default();
    begin(&mut serial, U::from_words([3]));
    for i in 1..=2 {
        open_slot(&mut serial, storage, owner, word(i), word(11 * i));
        read_slot(&mut serial, storage, owner, word(i), previous + i);
    }
    let run = |s: &mut Coordinator| {
        // The first key is needed only before the transaction's begin hint.
        assert_eq!(
            close_slot(s, storage, owner, word(1)),
            (previous + 1, word(11))
        );
        begin(s, U::from_words([4]));
        let mut last = previous + 2;
        for t in now + 1..=now + 8 {
            assert_eq!(read_slot(s, storage, owner, word(2), t), (last, word(22)));
            last = t;
        }
        assert_eq!(close_slot(s, storage, owner, word(2)), (last, word(22)));
    };
    serial.begin_recording();
    run(&mut serial);
    let mut replay = serial.finish_recording();
    assert_eq!(replay.slots.len(), 2);
    run(&mut replay);
    assert_eq!(serial.slots, replay.slots);
}

#[test]
#[should_panic(expected = "undeclared persistent key")]
fn missing_persistent_slot_still_requires_a_witness() {
    close_slot(
        &mut Coordinator::default(),
        U::from_words([0]),
        U::from_words([1, 0, 0]),
        word(0),
    );
}
