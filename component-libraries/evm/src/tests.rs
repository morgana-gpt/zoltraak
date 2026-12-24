use super::{Evm, HOT_WIDTHS, backend::*, hints::*};
use rcs::dsl::build::{Builder, Port, SpawnExt, U, component, component_registry};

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
    fn spawn(&mut self, _: U<64>, inputs: &[u64], outputs: &[Port]) {
        assert!(outputs.is_empty());
        self.rows.push(inputs.to_vec());
    }
}

fn word(value: u64) -> U<256> {
    U::from_words([value, 0, 0, 0])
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
