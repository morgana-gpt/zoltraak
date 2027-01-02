//! Typed adapters called only by the generated WG1 program. All values
//! subsequently used in a relation are checked by the corresponding DSL helper.
use crate::{
    Address, EvmState,
    account::PERSISTED_FIELDS,
    backend::{Cell, Frame, Key, Write},
    memory::Bank,
    storage::{ACCOUNT_DOMAIN, FRESH_DOMAIN, Local, LocalCursor, SlotDomain},
    workers,
};
use rcs::dsl::build::{Lanes, SpawnExt, U, advice};

const TICK_LIMIT: u64 = 1 << 40;
const LOCAL_MASK: u64 = TICK_LIMIT - 1;

#[advice(pure)]
pub fn refund_limit(used: u32) -> U<30> {
    U::from_words([u64::from(used / 5)])
}

#[advice(ordered)]
pub fn dispatch<S: SpawnExt<64>>(
    s: &mut S,
    target: U<64>,
    time: u64,
    location: u64,
    counters: u64,
    identity: U<59>,
) {
    s.spawn(target, &[time, location, counters, identity.words()[0]]);
}

#[advice(ordered)]
pub fn read_scratch<S: EvmState>(
    s: &mut S,
    addr: u32,
    step: U<40>,
    born: U<40>,
) -> (U<40>, U<256>) {
    let cell = s.evm().scratch(addr);
    let old = cell.touch(step.words()[0], born.words()[0]);
    (U::from_words([old.time]), U::from_words(old.word))
}

#[advice(ordered)]
pub fn write_scratch<S: EvmState>(
    s: &mut S,
    addr: u32,
    step: U<40>,
    word: U<256>,
) -> (U<40>, U<256>) {
    let old = s.evm().scratch(addr).replace(step.words()[0], word.words());
    (U::from_words([old.time]), U::from_words(old.word))
}

// Complete a read-modify-write in the same logical access.
#[advice(ordered)]
pub fn patch_scratch<S: EvmState>(s: &mut S, addr: u32, step: U<40>, word: U<256>) {
    let cell = s.evm().scratch(addr);
    assert_eq!(cell.time, step.words()[0]);
    cell.word = word.words();
}

#[advice(ordered)]
pub fn code_word<S: EvmState>(s: &mut S, code: u32, index: u32, time: u64) -> (u64, U<256>) {
    let cell = s.evm().code_cell(code, index);
    let old = cell.replace(time, cell.word);
    (old.time, U::from_words(old.word))
}

#[advice(ordered)]
pub fn read_slot<S: EvmState>(
    s: &mut S,
    domain: SlotDomain,
    account: Address,
    slot: U<256>,
    time: u64,
) -> (u64, U<256>) {
    let old = s
        .evm()
        .access_slot(Key::new(domain, account, slot), |cell| {
            cell.replace(time, cell.word)
        });
    (old.time, U::from_words(old.word))
}

#[advice(ordered)]
pub fn write_slot<S: EvmState>(
    s: &mut S,
    domain: SlotDomain,
    account: Address,
    slot: U<256>,
    time: u64,
    value: U<256>,
) -> (u64, U<256>, U<40>, U<40>) {
    let state = s.evm();
    let at = time & LOCAL_MASK;
    let key = Key::new(domain, account, slot);
    let old = state.access_slot(key, |cell| cell.replace(time, value.words()));
    let (frontier, head) = state.journal.advance(at);
    state.journal.writes.push(Write {
        at,
        key,
        old: old.word,
    });
    (old.time, U::from_words(old.word), frontier, head)
}

// Worker inputs are packed in declaration order. Keep this stack-only,
// including for the many tiny scratch boundaries at transaction settlement.
#[inline(always)]
fn issue<const N: usize>(s: &mut (impl SpawnExt<64> + EvmState), target: U<64>, fields: &[&[u64]]) {
    // The trace has already applied the state transition. Passive workers
    // consume immutable arguments and only produce rows, all regenerated
    // by WG1. Opcode continuations go through dispatch and must still run.
    if s.evm().recording.is_some() {
        return;
    }
    let mut row = [0; N];
    let mut dst = row.as_mut_slice();
    for field in fields {
        let (words, rest) = dst.split_at_mut(field.len());
        words.copy_from_slice(field);
        dst = rest;
    }
    assert!(dst.is_empty(), "incomplete worker arguments");
    s.spawn(target, &row);
}

// A worker is passive. Apply the state change here before returning to
// the next tasklet, then hand off the immutable inputs for checking.
#[advice(ordered)]
pub fn rewind<S: EvmState + SpawnExt<64>>(
    s: &mut S,
    target: U<64>,
    start: U<40>,
    mark: U<40>,
) -> (U<40>, U<40>, U<40>, U<40>) {
    let mut step = start.words()[0];
    let mark = mark.words()[0];
    let (frontier, head) = s.evm().journal.advance(step);
    while s.evm().journal.head() > mark {
        let state = s.evm();
        let Write { at, key, old } = state.journal.writes.pop().unwrap();
        let next = state.journal.head();
        let time = (u64::from(state.tx) << 40) | step;
        step += 1;
        assert!(step < TICK_LIMIT, "rollback clock overflow");
        let current = state.access_slot(key, |cell| cell.replace(time + 1, old));
        issue::<{ workers::Restore::INPUT_WORDS }>(
            s,
            target,
            &[
                &[time, mark, at, next, key.domain.into()],
                &key.account,
                &key.slot,
                &old,
                &[current.time],
                &current.word,
            ],
        );
    }
    s.evm().journal.frontier = step;
    (
        frontier,
        head,
        U::from_words([step]),
        U::from_words([s.evm().journal.head()]),
    )
}

#[advice(ordered)]
pub fn release<S: EvmState + SpawnExt<64>>(
    s: &mut S,
    ordinary: U<64>,
    fresh: U<64>,
    deletion: U<64>,
    end: U<40>,
) -> (U<40>, U<40>, U<40>) {
    let mut step = end.words()[0];
    let (frontier, head) = s.evm().journal.advance(step);
    let tx = s.evm().tx;
    let flags = ((Local::Deleted as u32) << 24) | tx;
    while let Some(Write { at, key, old }) = s.evm().journal.writes.pop() {
        let next = s.evm().journal.head();
        let time = (u64::from(tx) << 40) | at;
        let row = [time, next, key.domain.into()];
        let now = [step];
        let common: [&[u64]; 5] = [&row, &key.account, &key.slot, &old, &now];
        if key.domain != flags && key.domain != FRESH_DOMAIN {
            issue::<{ workers::Release::INPUT_WORDS }>(s, ordinary, &common);
            continue;
        }
        step += 1;
        assert!(step < TICK_LIMIT, "settlement clock overflow");
        let stamp = (u64::from(tx) << 40) | step;
        if key.domain == flags {
            let fields = PERSISTED_FIELDS.map(|index| {
                let slot = Key {
                    domain: ACCOUNT_DOMAIN,
                    account: key.account,
                    slot: [index, 0, 0, 0],
                };
                s.evm()
                    .access_slot(slot, |cell| cell.replace(stamp, [0; 4]))
            });
            issue::<{ workers::ReleaseDeletion::INPUT_WORDS }>(
                s,
                deletion,
                &[
                    &row,
                    &key.account,
                    &key.slot,
                    &old,
                    &now,
                    &[fields[0].time],
                    &fields[0].word,
                    &[fields[1].time],
                    &fields[1].word,
                    &[fields[2].time],
                    &fields[2].word,
                    &[fields[3].time],
                    &fields[3].word,
                ],
            );
        } else {
            let marker = Key {
                domain: flags,
                account: key.account,
                slot: [0; 4],
            };
            let prior = s
                .evm()
                .access_slot(marker, |cell| cell.replace(stamp, cell.word));
            let deleted = prior.word[0];
            let cell = if deleted == 1 {
                s.evm().access_slot(key, |cell| cell.replace(stamp, [0; 4]))
            } else {
                Cell::default()
            };
            issue::<{ workers::ReleaseFresh::INPUT_WORDS }>(
                s,
                fresh,
                &[
                    &row,
                    &key.account,
                    &key.slot,
                    &old,
                    &now,
                    &[prior.time, deleted, cell.time],
                    &cell.word,
                ],
            );
        }
    }
    (frontier, head, U::from_words([step]))
}

#[advice(ordered)]
pub fn begin<S: EvmState>(s: &mut S, tx: U<24>) {
    s.evm().begin(tx.words()[0] as u32);
}

#[advice(ordered)]
pub fn open_frame<S: EvmState>(
    s: &mut S,
    born: u64,
    account: Address,
    caller: Address,
    value: U<256>,
    parent_memory: U<113>,
) {
    let state = s.evm();
    assert!(state.frames.len() < 1024, "call depth exceeded");
    if state.frames.len() == state.levels.len() {
        state.levels.push(Default::default());
    }
    state.frames.push(Frame {
        born,
        accessed: [born & LOCAL_MASK; 3],
        parent_accessed: born & LOCAL_MASK,
        child_accessed: born & LOCAL_MASK,
        account,
        caller,
        value: value.words(),
        parent_memory,
        child_memory: U::from_words([0, 0]),
    });
}

#[advice(ordered)]
pub fn frame_info<S: EvmState>(
    s: &mut S,
    born: u64,
    step: U<40>,
    fields: U<3>,
) -> (U<40>, U<40>, U<40>, Address, Address, U<256>) {
    // A zero mask retires all three histories. Otherwise update just
    // the fields observed by this read, preserving the other predecessors.
    let frames = &mut s.evm().frames;
    let frame = if fields.words()[0] == 0 {
        frames.pop().unwrap()
    } else {
        let last = frames.last_mut().unwrap();
        let old = *last;
        for (i, time) in last.accessed.iter_mut().enumerate() {
            if fields.bit(i) {
                *time = step.words()[0];
            }
        }
        old
    };
    assert_eq!(born, frame.born);
    let [account, caller, value] = frame.accessed.map(|t| U::from_words([t]));
    (
        account,
        caller,
        value,
        frame.account,
        frame.caller,
        U::from_words(frame.value),
    )
}

#[advice(ordered)]
pub fn frame_memory<S: EvmState>(
    s: &mut S,
    born: u64,
    step: U<40>,
    output: bool,
) -> (U<40>, U<113>) {
    let frame = s.evm().frames.last_mut().unwrap();
    assert_eq!(born, frame.born);
    let (accessed, view) = if output {
        (&mut frame.child_accessed, frame.child_memory)
    } else {
        (&mut frame.parent_accessed, frame.parent_memory)
    };
    let previous = std::mem::replace(accessed, step.words()[0]);
    (U::from_words([previous]), view)
}

#[advice(ordered)]
pub fn returned<S: EvmState>(s: &mut S, child_memory: U<113>) {
    s.evm().frames.last_mut().unwrap().child_memory = child_memory;
}

#[advice(ordered)]
pub fn suspend<S: EvmState>(
    s: &mut S,
    birth: u64,
    location: u64,
    counters: u64,
    identity: U<59>,
    continuation: U<54>,
) {
    s.evm().parents.push((
        [birth, location, counters, identity.words()[0]],
        continuation,
    ));
}

#[advice(ordered)]
pub fn resume<S: EvmState>(s: &mut S, birth: u64) -> (u64, u64, U<59>, U<54>) {
    let ([at, location, counters, identity], continuation) =
        s.evm().parents.pop().expect("cannot resume outside a call");
    assert_eq!(at, birth);
    (location, counters, U::from_words([identity]), continuation)
}

#[advice(ordered)]
pub fn copy_return<S: EvmState + SpawnExt<64>>(
    s: &mut S,
    target: U<64>,
    time: u64,
    source: U<26>,
    destination: U<26>,
    count: U<26>,
) -> U<40> {
    use rcs::dsl::build::uint::{from_bytes, to_bytes};
    let frames = &s.evm().frames;
    let depth = frames.len() - 1;
    let parent = frames[depth].born & LOCAL_MASK;
    let child = frames[depth].child_memory.words()[0] & LOCAL_MASK;
    let mut step = time & LOCAL_MASK;
    let mut src = source.words()[0] as usize;
    let mut dst = destination.words()[0] as usize;
    let mut left = count.words()[0] as usize;
    while left != 0 {
        assert!(step + 2 < TICK_LIMIT, "copy clock overflow");
        let (i, j) = (src % 32, dst % 32);
        let n = left.min(32 - i).min(32 - j);
        let read = s.evm().scratch(Bank::Ram.pack(depth + 1, src / 32) as u32);
        let a = read.touch(step + 1, child);
        let bytes = to_bytes::<32>(&read.word);
        let write = s.evm().scratch(Bank::Ram.pack(depth, dst / 32) as u32);
        let b = write.touch(step + 2, parent);
        let mut word = to_bytes::<32>(&write.word);
        word[j..j + n].copy_from_slice(&bytes[i..i + n]);
        write.word = from_bytes(&word);
        let now = (time & !LOCAL_MASK) | step;
        issue::<{ workers::CopyChunk::INPUT_WORDS }>(
            s,
            target,
            &[
                &[
                    now,
                    depth as u64,
                    parent,
                    child,
                    src as u64,
                    dst as u64,
                    left as u64,
                ],
                &[a.time],
                &a.word,
                &[b.time],
                &b.word,
            ],
        );
        step += 2;
        src += n;
        dst += n;
        left -= n;
    }
    U::from_words([step])
}

#[advice(ordered)]
pub fn publish<S: EvmState>(s: &mut S, image: u32, index: u32, word: U<256>) {
    let state = s.evm();
    let image = image as usize - state.code_origin;
    let code = &mut state.code;
    if code.is_empty() {
        code.push(vec![]);
    }
    assert_ne!(image, 0, "code ID zero is reserved");
    if image == code.len() {
        assert_eq!(index, 0, "start each image at word zero");
        code.push(vec![]);
    } else {
        assert_eq!(image, code.len() - 1, "publish consecutive images in order");
    }
    let words = &mut code[image];
    assert_eq!(
        index as usize,
        words.len(),
        "publish consecutive words exactly once"
    );
    words.push(Cell {
        time: 0,
        word: word.words(),
    });
}

#[advice(ordered)]
pub fn close_code<S: EvmState>(s: &mut S, image: u32, index: u32) -> (u64, U<256>) {
    let cell = s.evm().code_cell(image, index);
    (cell.time, U::from_words(cell.word))
}

#[advice(ordered)]
pub fn open_slot<S: EvmState>(
    s: &mut S,
    domain: SlotDomain,
    account: Address,
    slot: U<256>,
    value: U<256>,
) {
    s.evm().open_slot(
        Key::new(domain, account, slot),
        Cell {
            time: 0,
            word: value.words(),
        },
    );
}

#[advice(ordered)]
pub fn close_slot<S: EvmState>(
    s: &mut S,
    domain: SlotDomain,
    account: Address,
    slot: U<256>,
) -> (u64, U<256>) {
    let state = s.evm();
    let key = Key::new(domain, account, slot);
    let cell = if let Some(slots) = &state.trie_slots
        && !key.transient()
    {
        *slots.get(&key).expect("undeclared persistent key")
    } else {
        state.access_slot(key, |cell| *cell)
    };
    (cell.time, U::from_words(cell.word))
}

#[advice(ordered)]
pub fn close_local<S: EvmState + SpawnExt<64>>(
    s: &mut S,
    end: u64,
    scratch: U<64>,
    transient: U<64>,
) -> (U<33>, LocalCursor) {
    let mut levels = std::mem::take(&mut s.evm().levels);
    let mut previous = 0;
    for (depth, level) in levels.iter_mut().enumerate() {
        for (bank, cells) in [(Bank::Stack, &mut level.stack), (Bank::Ram, &mut level.ram)] {
            for (index, cell) in cells.iter().enumerate() {
                if cell.time == 0 {
                    continue;
                }
                let address = bank.pack(depth, index);
                issue::<{ workers::CloseScratch::INPUT_WORDS }>(
                    s,
                    scratch,
                    &[&[end, previous, address, cell.time], &cell.word],
                );
                previous = (1 << 32) | address;
            }
            cells.clear();
        }
    }
    s.evm().levels = levels;
    let mut keys = std::mem::take(&mut s.evm().transient);
    keys.sort_unstable_by_key(|key| {
        let mut words = key.cursor().words();
        words.reverse();
        words
    });
    let mut cursor = LocalCursor::from_words([0; 7]);
    for key in keys.drain(..) {
        let cell = s.evm().slots.remove(&key).unwrap();
        issue::<{ workers::CloseTransient::INPUT_WORDS }>(
            s,
            transient,
            &[
                &[end],
                &cursor.words(),
                &key.account,
                &key.slot,
                &[cell.time],
                &cell.word,
                &[(key.domain >> 24).into()],
            ],
        );
        cursor = key.cursor();
    }
    s.evm().transient = keys;
    (U::from_words([previous]), cursor)
}
