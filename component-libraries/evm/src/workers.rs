//! Variable length work. Each row consumes the incoming cursor and
//! emits its unique successor. These components have no coordinator effects.
use crate::{
    Context, Wire,
    channels::*,
    hints,
    hot::Clock,
    memory::{Bank, ram_value},
    storage::{CURSOR_BITS, DOMAIN_BITS, KIND_BITS},
};
use rcs::dsl::build::{
    Builder, Config, component, component_registry,
    helpers::{checked_add, checked_sub, overflowing_sub, select, shl, shr},
    id,
    primitives::*,
};

component_registry!(pub RESOURCES: [restore_slot, release_slot, close_scratch, close_transient, copy_chunk]);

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
    let write = Clock { tx, step: head }.full(b);
    let after = bump(b, step);
    let restored_at = Clock { tx, step: after }.full(b);
    before(b, mark, head);
    before(b, next, head);
    at_most(b, head, step);
    before(b, last, restored_at);
    Channel::Rewind.receive(b, &[tx, mark, step, head]);
    Channel::Undo.receive(b, &[write, next, domain, account, slot, old]);
    Channel::Slot.receive(b, &[domain, account, slot, last, current]);
    Channel::Slot.send(b, &[domain, account, slot, restored_at, old]);
    Channel::Rewind.send(b, &[tx, mark, after, next]);
}

#[component(unconstr_inputs = [64,40,DOMAIN_BITS,160,256,256])]
pub fn release_slot<C: Config>(b: &mut Builder<C>) {
    let [time, next, domain, account, slot, old] =
        std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let (head, tx) = b.apply(split, (time, 40));
    before(b, next, head);
    Channel::Release.receive(b, &[tx, head]);
    Channel::Undo.receive(b, &[time, next, domain, account, slot, old]);
    Channel::Release.send(b, &[tx, next]);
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
    before(b, previous, cursor);
    at_most(b, last, final_step);
    let start = zero(b, 40);
    before(b, start, last);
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
    before(b, previous, cursor);
    at_most(b, last, end);
    let start = zero(b, 64);
    before(b, start, last);
    let initial = zero(b, 256);
    Channel::TransientBoundary.receive(b, &[end, previous]);
    Channel::Slot.send(b, &[domain, account, slot, start, initial]);
    Channel::Slot.receive(b, &[domain, account, slot, last, value]);
    Channel::TransientBoundary.send(b, &[end, cursor]);
}

fn min(b: &mut Builder<impl Config>, x: Wire, y: Wire) -> Wire {
    let (_, less) = overflowing_sub(b, x, y);
    select(b, less, x, y)
}

impl<C: Config> Context<'_, '_, C> {
    pub(crate) fn copy_return(&mut self, child: Wire, data: Wire, output: Wire) {
        let b = &mut *self.b;
        let (source, len) = b.apply(split, (data, 26));
        let (destination, capacity) = b.apply(split, (output, 26));
        let n = min(b, len, capacity);
        let start = self.hot.clock.full(b);
        let [end] = hints::copy_return::apply(b, [id!(copy_chunk), start, source, destination, n]);
        let end = b.to_wtns(end);
        at_most(b, self.hot.clock.step, end);
        let depth = self.hot.depth;
        let parent = self.hot.born;
        Channel::Copy.send(b, &[start, depth, parent, child, source, destination, n]);
        self.hot.clock.step = end;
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
    let read = bump(b, step);
    let write = bump(b, read);
    let child_depth = bump(b, depth);
    let (i, from) = b.apply(split, (src, 5));
    let (j, to) = b.apply(split, (dst, 5));
    let from = Bank::Ram.address(b, child_depth, from);
    let to = Bank::Ram.address(b, depth, to);
    before(b, a_time, read);
    before(b, b_time, write);
    Channel::Scratch.receive(b, &[tx, from, a_time, a_raw]);
    Channel::Scratch.receive(b, &[tx, to, b_time, b_raw]);
    let source = ram_value(b, a_time, child, a_raw);
    let old = ram_value(b, b_time, parent, b_raw);

    let empty = zero(b, 26);
    before(b, empty, left);
    let size = b.constant(26, &[32]);
    let src_lane = b.apply(zero_ext_high, (i, 26));
    let dst_lane = b.apply(zero_ext_high, (j, 26));
    let src_room = checked_sub(b, size, src_lane);
    let dst_room = checked_sub(b, size, dst_lane);
    let room = min(b, src_room, dst_room);
    let n = min(b, left, room);
    let pad = checked_sub(b, size, n);
    let (pad, _) = b.apply(split, (pad, 5));
    let pad = b.apply(zero_ext_low, (pad, 8));
    let i = b.apply(zero_ext_low, (i, 8));
    let j = b.apply(zero_ext_low, (j, 8));
    let ones = b.constant(256, &[u64::MAX; 4]);
    let mask = shr(b, ones, pad);
    let mask = shl(b, mask, j);
    let bytes = shr(b, source, i);
    let bytes = shl(b, bytes, j);
    let delta = b.apply(xor, (old, bytes));
    let patch = b.and(delta, mask);
    let new = b.apply(xor, (old, patch));
    Channel::Scratch.send(b, &[tx, from, read, source]);
    Channel::Scratch.send(b, &[tx, to, write, new]);
    let next = Clock { tx, step: write }.full(b);
    let src = checked_add(b, src, n);
    let dst = checked_add(b, dst, n);
    let left = checked_sub(b, left, n);
    Channel::Copy.send(b, &[next, depth, parent, child, src, dst, left]);
}
