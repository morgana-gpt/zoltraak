//! Variable length work. Each row consumes the incoming cursor and
//! emits its unique successor. These components have no coordinator effects.
use crate::{channels::*, hot::Clock};
use rcs::dsl::build::{Builder, Config, component, component_registry, primitives::*};

component_registry!(pub RESOURCES: [restore_slot, release_slot, close_scratch, close_transient]);

#[component(unconstr_inputs = [64,40,40,40,25,160,256,256,64,256])]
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

#[component(unconstr_inputs = [64,40,25,160,256,256])]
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

#[component(unconstr_inputs = [64,417,160,256,64,256])]
pub fn close_transient<C: Config>(b: &mut Builder<C>) {
    let [end, previous, account, slot, last, value] =
        std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let (_, tx) = b.apply(split, (end, 40));
    let domain = b.apply(zero_ext_high, (tx, 25));
    let one = b.constant(1, &[1]);
    let cursor = join_words(b, &[slot, account, one]);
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
