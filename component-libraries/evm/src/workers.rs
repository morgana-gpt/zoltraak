//! Variable length work. Each row consumes the incoming cursor and
//! emits its unique successor. These components have no coordinator effects.
use crate::{
    Bits, Context, Table,
    account::PERSISTED_FIELDS,
    bytes::{copy::rotate, write},
    channels::Channel,
    hints,
    hot::Timestamp,
    memory::{Bank, ScratchCell},
    storage::{CURSOR_BITS, JournalEntry, KIND_BITS, Local, SlotState, StorageKey, Undo},
};
use rcs::dsl::build::{
    Builder, Config, Dag, Lanes, component, component_registry,
    helpers::{broadcast, is_zero, join_words, wrapping_sub},
    id,
};

component_registry!(pub RESOURCES: [restore_slot, release_slot, close_scratch, close_transient, copy_chunk, release_fresh, release_deletion]);

#[derive(Lanes)]
pub(crate) struct Restore {
    time: Bits<64>,
    mark: Bits<40>,
    head: Bits<40>,
    undo: Undo,
    current: SlotState,
}

#[component(unconstr_inputs = Restore::widths())]
pub fn restore_slot<C: Config>(b: &mut Builder<C>) {
    let Restore {
        time,
        mark,
        head,
        undo,
        current,
    } = b.bind_private_inputs(0);
    let Timestamp { step, tx } = Timestamp::unpack(b, time);
    let write = Timestamp { tx, step: head }.pack(b);
    let after = step.checked_increment(b);
    let restored_at = Timestamp { tx, step: after }.pack(b);
    mark.assert_lt(b, head);
    undo.next.assert_lt(b, head);
    head.assert_le(b, step);
    Channel::Rewind.receive(
        b,
        &[tx.untyped(), mark.untyped(), step.untyped(), head.untyped()],
    );
    Channel::Undo.receive(b, &JournalEntry { time: write, undo }.into_lanes());
    undo.key.advance(b, current, restored_at, undo.old);
    Channel::Rewind.send(
        b,
        &[
            tx.untyped(),
            mark.untyped(),
            after.untyped(),
            undo.next.untyped(),
        ],
    );
}

#[derive(Lanes)]
pub(crate) struct Release {
    entry: JournalEntry,
    step: Bits<40>,
}

impl Release {
    // Link a decreasing undo cursor to an increasing settlement clock.
    // Ordinary rows pass the clock through. Cleanup advances it once per row.
    fn settle(self, b: &mut Builder<impl Config>, cleanup: bool) -> (StorageKey, Timestamp) {
        let Timestamp { tx, step: head } = Timestamp::unpack(b, self.entry.time);
        let step = self.step;
        let after = if cleanup {
            step.checked_increment(b)
        } else {
            step
        };
        let Undo { next, key, .. } = self.entry.undo;
        next.assert_lt(b, head);
        Channel::Release.receive(b, &[tx.untyped(), head.untyped(), step.untyped()]);
        Channel::Undo.receive(b, &self.entry.into_lanes());
        Channel::Release.send(b, &[tx.untyped(), next.untyped(), after.untyped()]);
        (key, Timestamp { tx, step: after })
    }
}

#[component(unconstr_inputs = Release::widths())]
pub fn release_slot<C: Config>(b: &mut Builder<C>) {
    let (key, clock) = b.bind_private_inputs::<Release>(0).settle(b, false);
    // Worker selection is advice. A generic release must never bypass
    // the deletion check for either special domain.
    let fresh = Table::Fresh.persistent_domain(b);
    let deletion = Local::Deleted.domain(b, clock.tx.untyped());
    let no = b.literal(0);
    for special in [fresh, deletion] {
        key.domain.equals(b, b.typed(special)).assert_equal(b, no);
    }
}

#[derive(Lanes)]
struct DeletionFlag {
    time: Bits<64>,
    deleted: Bits<1>,
}

#[derive(Lanes)]
pub(crate) struct ReleaseFresh {
    release: Release,
    flag: DeletionFlag,
    current: SlotState,
}

// The fresh trie starts empty. Every surviving fresh write in the deleting
// transaction must pass this check, including repeated writes to one key.
#[component(unconstr_inputs = ReleaseFresh::widths())]
pub fn release_fresh<C: Config>(b: &mut Builder<C>) {
    let (key, clock) = b.bind_private_inputs::<Release>(0).settle(b, true);
    let time = clock.pack(b);
    let fresh = Table::Fresh.persistent_domain(b);
    key.domain.assert_equal(b, b.typed(fresh));
    let flags = Local::Deleted.domain(b, clock.tx.untyped());
    let marker = StorageKey {
        domain: b.typed(flags),
        account: key.account,
        index: b.literal(0),
    };
    let flag: DeletionFlag = b.bind_private_inputs(Release::COUNT);
    let value = flag.deleted.zero_extend(b);
    marker.advance(
        b,
        SlotState {
            time: flag.time,
            value,
        },
        time,
        value,
    );
    if flag.deleted.branch(b) {
        // This suffix is unused when the account survives.
        let current = b.bind_private_inputs(Release::COUNT + DeletionFlag::COUNT);
        let clear = b.literal(0);
        key.advance(b, current, time, clear);
    }
}

#[derive(Lanes)]
pub(crate) struct ReleaseDeletion {
    release: Release,
    fields: [SlotState; PERSISTED_FIELDS.len()],
}

#[component(unconstr_inputs = ReleaseDeletion::widths())]
pub fn release_deletion<C: Config>(b: &mut Builder<C>) {
    let (key, clock) = b.bind_private_inputs::<Release>(0).settle(b, true);
    let time = clock.pack(b);
    let deletion = Local::Deleted.domain(b, clock.tx.untyped());
    key.domain.assert_equal(b, b.typed(deletion));
    let clear = b.literal(0);
    key.index.assert_equal(b, clear);
    let table = Table::Account.persistent_domain(b);
    for (i, field) in PERSISTED_FIELDS.into_iter().enumerate() {
        let field = StorageKey {
            domain: b.typed(table),
            account: key.account,
            index: b.literal(field),
        };
        let current = b.bind_private_inputs(Release::COUNT + i * SlotState::COUNT);
        field.advance(b, current, time, clear);
    }
}

#[derive(Lanes)]
pub(crate) struct CloseScratch {
    end: Bits<64>,
    previous: Bits<33>,
    address: Bits<32>,
    cell: ScratchCell,
}

// Prefix occupied keys with a high one. This leaves a zero sentinel even
// when the first address is zero and avoids overflowing at the last address.
#[component(unconstr_inputs = CloseScratch::widths())]
pub fn close_scratch<C: Config>(b: &mut Builder<C>) {
    let CloseScratch {
        end,
        previous,
        address,
        cell,
    } = b.bind_private_inputs(0);
    let clock = Timestamp::unpack(b, end);
    let one = b.literal::<1>(1);
    let cursor = address.join(b, one);
    previous.assert_lt(b, cursor);
    cell.step.assert_le(b, clock.step);
    let start = b.literal(0);
    start.assert_lt(b, cell.step);
    let initial = ScratchCell {
        step: start,
        word: b.literal(0),
    };
    Channel::ScratchBoundary.receive(b, &[end.untyped(), previous.untyped()]);
    Channel::Scratch.send(b, &initial.at(clock.tx, address));
    Channel::Scratch.receive(b, &cell.at(clock.tx, address));
    Channel::ScratchBoundary.send(b, &[end.untyped(), cursor.untyped()]);
}

#[derive(Lanes)]
pub(crate) struct CloseTransient {
    end: Bits<64>,
    previous: Bits<CURSOR_BITS>,
    account: Bits<160>,
    index: Bits<256>,
    state: SlotState,
    kind: Bits<KIND_BITS>,
}

#[component(unconstr_inputs = CloseTransient::widths())]
pub fn close_transient<C: Config>(b: &mut Builder<C>) {
    let CloseTransient {
        end,
        previous,
        account,
        index,
        state,
        kind,
    } = b.bind_private_inputs(0);
    let clock = Timestamp::unpack(b, end);
    let key = StorageKey {
        domain: clock.tx.join(b, kind),
        account,
        index,
    };
    let one = b.literal::<1>(1);
    let cursor = join_words(
        b,
        &[
            index.untyped(),
            account.untyped(),
            kind.untyped(),
            one.untyped(),
        ],
    );
    let cursor = b.typed(cursor);
    previous.assert_lt(b, cursor);
    state.time.assert_le(b, end);
    let start = b.literal(0);
    start.assert_lt(b, state.time);
    let initial = b.literal(0);
    Channel::TransientBoundary.receive(b, &[end.untyped(), previous.untyped()]);
    key.open(b, initial);
    key.consume(b, state);
    Channel::TransientBoundary.send(b, &[end.untyped(), cursor.untyped()]);
}

#[derive(Clone, Copy, Lanes)]
struct CopyCursor {
    time: Bits<64>,
    depth: Bits<10>,
    parent: Bits<40>,
    child: Bits<40>,
    src: Bits<26>,
    dst: Bits<26>,
    left: Bits<26>,
}

impl<C: Config> Context<'_, '_, C> {
    pub(crate) fn copy_return(&mut self, child: Bits<40>, data: Bits<52>, output: Bits<52>) {
        let b = &mut *self.b;
        let (src, len) = data.split::<26, 26>(b);
        let (dst, capacity) = output.split::<26, 26>(b);
        let left = len.unsigned_min(b, capacity);
        let time = self.hot.clock.pack(b);
        let [end] = hints::copy_return::apply(
            b,
            [
                id!(copy_chunk),
                time.untyped(),
                src.untyped(),
                dst.untyped(),
                left.untyped(),
            ],
        );
        let end = b.to_wtns(end);
        let end = b.typed(end);
        self.hot.clock.step.assert_le(b, end);
        let start = CopyCursor {
            time,
            depth: self.hot.depth,
            parent: self.hot.born,
            child,
            src,
            dst,
            left,
        };
        Channel::Copy.send(b, &start.into_lanes());
        self.hot.clock.step = end;
        let finish = CopyCursor {
            time: self.hot.clock.pack(b),
            src: src.checked_add(b, left),
            dst: dst.checked_add(b, left),
            left: b.literal(0),
            ..start
        };
        Channel::Copy.receive(b, &finish.into_lanes());
    }
}

#[derive(Lanes)]
pub(crate) struct CopyChunk {
    cursor: CopyCursor,
    source: ScratchCell,
    destination: ScratchCell,
}

// One row reaches the next source or destination word boundary, or finishes.
// Both endpoints are inside ranges paid for by their respective frames.
#[component(unconstr_inputs = CopyChunk::widths())]
pub fn copy_chunk<C: Config>(b: &mut Builder<C>) {
    let CopyChunk {
        cursor,
        source,
        destination,
    } = b.bind_private_inputs(0);
    Channel::Copy.receive(b, &cursor.into_lanes());
    let Timestamp { step, tx } = Timestamp::unpack(b, cursor.time);
    let read = step.checked_increment(b);
    let write = read.checked_increment(b);
    let child_depth = cursor.depth.checked_increment(b);
    let (i, from) = cursor.src.split::<5, 21>(b);
    let (j, to) = cursor.dst.split::<5, 21>(b);
    let from = Bank::Ram.address(b, child_depth, from.untyped());
    let to = Bank::Ram.address(b, cursor.depth, to.untyped());
    source.consume(b, tx, from, read);
    destination.consume(b, tx, to, write);
    let source = source.ram_value(b, cursor.child);

    // n is in 1..=32 and neither span crosses a word. Compute n - 1
    // directly, since the inclusive ends fit in five bits.
    let one = b.literal(1);
    let remaining = cursor.left.checked_sub(b, one);
    let src_room = i.not(b);
    let dst_room = j.not(b);
    let room = src_room.unsigned_min(b, dst_room).zero_extend(b);
    let last = remaining.unsigned_min(b, room);
    let n = last.checked_increment(b);
    let whole = b.apply(broadcast, (n.untyped(), 5, 1));
    let new = if b.branch(whole) {
        // Both lanes are zero and the entire old word is overwritten.
        source
    } else {
        let shift = wrapping_sub(b, i.untyped(), j.untyped());
        let same = is_zero(b, shift);
        let bytes = if b.branch(same) {
            source.untyped()
        } else {
            rotate(b, source.untyped(), shift)
        };
        let last = last.low::<5>(b);
        let mask = write::span(b, j.untyped(), last.untyped());
        let old = destination.ram_value(b, cursor.parent);
        let patched = write::blend(b, old.untyped(), bytes, mask);
        b.typed(patched)
    };
    Channel::Scratch.send(
        b,
        &ScratchCell {
            step: read,
            word: source,
        }
        .at(tx, from),
    );
    Channel::Scratch.send(
        b,
        &ScratchCell {
            step: write,
            word: new,
        }
        .at(tx, to),
    );
    let next = CopyCursor {
        time: Timestamp { tx, step: write }.pack(b),
        src: cursor.src.checked_add(b, n),
        dst: cursor.dst.checked_add(b, n),
        left: cursor.left.checked_sub(b, n),
        ..cursor
    };
    Channel::Copy.send(b, &next.into_lanes());
}
