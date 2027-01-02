//! Variable length work. Each row consumes the incoming cursor and
//! emits its unique successor. These components have no coordinator effects.
use crate::{
    Bits, Context, Table, Wire,
    bytes::{copy::rotate, write},
    channels::Channel,
    hints,
    hot::Timestamp,
    memory::{Bank, ram_value},
    storage::{CURSOR_BITS, DOMAIN_BITS, KIND_BITS, Local},
};
use rcs::dsl::build::{
    Builder, Config, Dag, component, component_registry,
    helpers::{
        assert_equal, assert_le, assert_lt, broadcast, checked_add, checked_increment, checked_sub,
        equals, is_zero, join_words, wrapping_sub, zero,
    },
    id,
    primitives::*,
};

component_registry!(pub RESOURCES: [restore_slot, release_slot, close_scratch, close_transient, copy_chunk, release_fresh, release_deletion]);

#[component(unconstr_inputs = [64,40,40,40,DOMAIN_BITS,160,256,256,64,256])]
pub fn restore_slot<C: Config>(b: &mut Builder<C>) {
    let [
        time,
        mark,
        head,
        next,
        domain,
        account,
        slot,
        old,
        last,
        current,
    ] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let (step, tx) = b.apply(split, (time, 40));
    let write = Timestamp::new(b, tx, head).full(b);
    let after = checked_increment(b, step);
    let restored_at = Timestamp::new(b, tx, after).full(b);
    assert_lt(b, mark, head);
    assert_lt(b, next, head);
    assert_le(b, head, step);
    assert_lt(b, last, restored_at);
    Channel::Rewind.receive(b, &[tx, mark, step, head]);
    Channel::Undo.receive(b, &[write, next, domain, account, slot, old]);
    Channel::Slot.receive(b, &[domain, account, slot, last, current]);
    Channel::Slot.send(b, &[domain, account, slot, restored_at, old]);
    Channel::Rewind.send(b, &[tx, mark, after, next]);
}

// Step joins the decreasing undo cursor to an increasing settlement clock.
// Ordinary rows pass the clock through. Cleanup advances it once per row.
fn release(b: &mut Builder<impl Config>, cleanup: bool) -> [Wire; 5] {
    let [time, next, domain, account, slot, old, step] =
        std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let (head, tx) = b.apply(split, (time, 40));
    let after = if cleanup {
        checked_increment(b, step)
    } else {
        step
    };
    assert_lt(b, next, head);
    Channel::Release.receive(b, &[tx, head, step]);
    Channel::Undo.receive(b, &[time, next, domain, account, slot, old]);
    Channel::Release.send(b, &[tx, next, after]);
    let time = Timestamp::new(b, tx, after).full(b);
    [tx, domain, account, slot, time]
}

#[component(unconstr_inputs = [64,40,DOMAIN_BITS,160,256,256,40])]
pub fn release_slot<C: Config>(b: &mut Builder<C>) {
    let [tx, domain, ..] = release(b, false);
    // The worker selection is advice. A generic release must never be able
    // to bypass the deletion check for either special domain.
    let fresh = Table::Fresh.persistent_domain(b);
    let deletion = Local::Deleted.domain(b, tx);
    let no = zero(b, 1);
    for special in [fresh, deletion] {
        let matched = equals(b, domain, special);
        assert_equal(b, matched, no);
    }
}

fn clear_cell(
    b: &mut Builder<impl Config>,
    offset: usize,
    domain: Wire,
    account: Wire,
    slot: Wire,
    time: Wire,
) {
    let last = b.to_wtns(b.unconstr_input(offset));
    let value = b.to_wtns(b.unconstr_input(offset + 1));
    assert_lt(b, last, time);
    Channel::Slot.receive(b, &[domain, account, slot, last, value]);
    let clear = zero(b, 256);
    Channel::Slot.send(b, &[domain, account, slot, time, clear]);
}

// The fresh trie starts empty. Every surviving fresh write in the deleting
// transaction must pass this check, including repeated writes to one key.
#[component(unconstr_inputs = [64,40,DOMAIN_BITS,160,256,256,40,64,1,64,256])]
pub fn release_fresh<C: Config>(b: &mut Builder<C>) {
    let [tx, domain, account, slot, time] = release(b, true);
    let fresh = Table::Fresh.persistent_domain(b);
    assert_equal(b, domain, fresh);
    let flags = Local::Deleted.domain(b, tx);
    let key = zero(b, 256);
    let last = b.to_wtns(b.unconstr_input(7));
    let deleted = b.to_wtns(b.unconstr_input(8));
    let word = b.apply(zero_ext_high, (deleted, 256));
    assert_lt(b, last, time);
    Channel::Slot.receive(b, &[flags, account, key, last, word]);
    Channel::Slot.send(b, &[flags, account, key, time, word]);
    if b.branch(deleted) {
        clear_cell(b, 9, domain, account, slot, time);
    }
}

#[component(unconstr_inputs = [64,40,DOMAIN_BITS,160,256,256,40,64,256,64,256,64,256,64,256])]
pub fn release_deletion<C: Config>(b: &mut Builder<C>) {
    let [tx, domain, account, slot, time] = release(b, true);
    let deletion = Local::Deleted.domain(b, tx);
    assert_equal(b, domain, deletion);
    let key = zero(b, 256);
    assert_equal(b, slot, key);
    let table = Table::Account.persistent_domain(b);
    // Leave the creation marker in place. Post-deletion reads must still
    // use the emptied fresh trie, including before the next deployment.
    for i in 0..4 {
        let field = b.constant(256, &[i as u64, 0, 0, 0]);
        clear_cell(b, 7 + 2 * i, table, account, field, time);
    }
}

// Prefix occupied keys with a high one. This leaves a zero sentinel even
// when the first address is zero and avoids overflowing at the last address.
#[component(unconstr_inputs = [64,33,32,40,256])]
pub fn close_scratch<C: Config>(b: &mut Builder<C>) {
    let [end, previous, addr, last, value] =
        std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let (final_step, tx) = b.apply(split, (end, 40));
    let one = b.constant(1, &[1]);
    let cursor = b.apply(join, (addr, one));
    assert_lt(b, previous, cursor);
    assert_le(b, last, final_step);
    let start = zero(b, 40);
    assert_lt(b, start, last);
    let initial = zero(b, 256);
    Channel::ScratchBoundary.receive(b, &[end, previous]);
    Channel::Scratch.send(b, &[tx, addr, start, initial]);
    Channel::Scratch.receive(b, &[tx, addr, last, value]);
    Channel::ScratchBoundary.send(b, &[end, cursor]);
}

#[component(unconstr_inputs = [64,CURSOR_BITS,160,256,64,256,KIND_BITS])]
pub fn close_transient<C: Config>(b: &mut Builder<C>) {
    let [end, previous, account, slot, last, value, kind] =
        std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let (_, tx) = b.apply(split, (end, 40));
    let domain = b.apply(join, (tx, kind));
    let one = b.constant(1, &[1]);
    let cursor = join_words(b, &[slot, account, kind, one]);
    assert_lt(b, previous, cursor);
    assert_le(b, last, end);
    let start = zero(b, 64);
    assert_lt(b, start, last);
    let initial = zero(b, 256);
    Channel::TransientBoundary.receive(b, &[end, previous]);
    Channel::Slot.send(b, &[domain, account, slot, start, initial]);
    Channel::Slot.receive(b, &[domain, account, slot, last, value]);
    Channel::TransientBoundary.send(b, &[end, cursor]);
}

impl<C: Config> Context<'_, '_, C> {
    pub(crate) fn copy_return(&mut self, child: Bits<40>, data: Bits<52>, output: Bits<52>) {
        let b = &mut *self.b;
        let (source, len) = data.split::<26, 26>(b);
        let (destination, capacity) = output.split::<26, 26>(b);
        let n = len.unsigned_min(b, capacity).untyped();
        let (source, destination, child) =
            (source.untyped(), destination.untyped(), child.untyped());
        let start = self.hot.clock.full(b);
        let [end] = hints::copy_return::apply(b, [id!(copy_chunk), start, source, destination, n]);
        let end = b.to_wtns(end);
        assert_le(b, self.hot.step(), end);
        let depth = self.hot.depth();
        let parent = self.hot.frame_start();
        Channel::Copy.send(b, &[start, depth, parent, child, source, destination, n]);
        self.hot.clock.step = b.typed(end);
        let finish = self.hot.clock.full(b);
        let src_end = checked_add(b, source, n);
        let dst_end = checked_add(b, destination, n);
        let done = zero(b, 26);
        Channel::Copy.receive(b, &[finish, depth, parent, child, src_end, dst_end, done]);
    }
}

// One row reaches the next source or destination word boundary, or finishes.
// Both endpoints are inside ranges paid for by their respective frames.
#[component(unconstr_inputs = [64,10,40,40,26,26,26,40,256,40,256])]
pub fn copy_chunk<C: Config>(b: &mut Builder<C>) {
    let [
        time,
        depth,
        parent,
        child,
        src,
        dst,
        left,
        a_time,
        a_raw,
        b_time,
        b_raw,
    ] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    Channel::Copy.receive(b, &[time, depth, parent, child, src, dst, left]);
    let (step, tx) = b.apply(split, (time, 40));
    let read = checked_increment(b, step);
    let write = checked_increment(b, read);
    let child_depth = checked_increment(b, depth);
    let (i, from) = b.apply(split, (src, 5));
    let (j, to) = b.apply(split, (dst, 5));
    let from = Bank::Ram.address(b, child_depth, from);
    let to = Bank::Ram.address(b, depth, to);
    assert_lt(b, a_time, read);
    assert_lt(b, b_time, write);
    Channel::Scratch.receive(b, &[tx, from, a_time, a_raw]);
    Channel::Scratch.receive(b, &[tx, to, b_time, b_raw]);
    let source = ram_value(b, a_time, child, a_raw);

    // n is in 1..=32 and neither span crosses a word. Compute n - 1
    // directly, since the inclusive ends fit in five bits.
    let one = b.constant(26, &[1]);
    let remaining = checked_sub(b, left, one);
    let src_room = b.apply(not, i);
    let dst_room = b.apply(not, j);
    let room = b.typed::<5>(src_room).unsigned_min(b, b.typed(dst_room));
    let room = room.zero_extend::<26>(b);
    let last = b.typed(remaining).unsigned_min(b, room).untyped();
    let n = checked_increment(b, last);
    let whole = b.apply(broadcast, (n, 5, 1));
    let new = if b.branch(whole) {
        // Both lanes are zero and the entire old word is overwritten.
        source
    } else {
        let shift = wrapping_sub(b, i, j);
        let same = is_zero(b, shift);
        let bytes = if b.branch(same) {
            source
        } else {
            rotate(b, source, shift)
        };
        let last = b.apply(split, (last, 5)).0;
        let mask = write::span(b, j, last);
        let old = ram_value(b, b_time, parent, b_raw);
        write::blend(b, old, bytes, mask)
    };
    Channel::Scratch.send(b, &[tx, from, read, source]);
    Channel::Scratch.send(b, &[tx, to, write, new]);
    let next = Timestamp::new(b, tx, write).full(b);
    let src = checked_add(b, src, n);
    let dst = checked_add(b, dst, n);
    let left = checked_sub(b, left, n);
    Channel::Copy.send(b, &[next, depth, parent, child, src, dst, left]);
}
