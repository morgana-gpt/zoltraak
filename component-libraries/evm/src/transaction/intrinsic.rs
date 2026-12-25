//! Osaka intrinsic gas, calldata floor and EIP-2930 access-list effects.
use super::*;
use crate::{
    Context,
    account::narrow,
    bytes::is_zero,
    keccak::{mask, take_word},
};

component_registry!(pub INTRINSIC:[calldata,data_done,accounts,slots,warmed]);

pub struct Gas {
    pub regular: Wire,
    pub floor: Wire,
    pub execution: Wire,
}

impl Envelope {
    /// Seed access-list warmth and charge every occurrence, including
    /// duplicates. Authorization gas comes from the verified list walk.
    pub fn intrinsic(
        &self,
        ctx: &mut Context<impl CallConvention>,
        authorization_gas: Wire,
    ) -> Gas {
        let init = self.data.len(ctx.b);
        let max = ctx.b.constant(32, &[49152]);
        let empty = zero(ctx.b, 32);
        let init_code = select(ctx.b, self.creation, init, empty);
        at_most(ctx.b, init_code, max);
        let mut tokens = empty;
        let no_data = self.data.empty(ctx.b);
        if !ctx.b.branch(no_data) {
            let Range { image, start, end } = self.data;
            [tokens] = ctx.call_clocked(id!(calldata), &[image, start, end, empty], [32]);
        }
        let mut list_cost = empty;
        let no_access = self.access.empty(ctx.b);
        if !ctx.b.branch(no_access) {
            let [_, a, c, d] = ctx.hot.pack(ctx.b);
            let Range { image, start, end } = self.access;
            let owner = zero(ctx.b, 160);
            [list_cost] = ctx.call_clocked(
                id!(accounts),
                &[a, c, d, image, start, end, owner, empty],
                [32],
            );
        }
        let b = &mut *ctx.b;
        let base = b.constant(32, &[21000]);
        let floor_rate = b.constant(32, &[10]);
        let floor_cost = mul(b, tokens, floor_rate);
        let floor_cost = narrow(b, floor_cost, 32);
        let floor = checked_add(b, base, floor_cost);
        at_most(b, floor, self.gas_limit);
        let rate = b.constant(32, &[4]);
        let data = mul(b, tokens, rate);
        let data = narrow(b, data, 32);
        let creation = b.constant(32, &[32000]);
        let creation = select(b, self.creation, creation, empty);
        let bias = b.constant(32, &[31]);
        let rounded = checked_add(b, init_code, bias);
        let words = b.apply(split, (rounded, 5)).1;
        let word_charge = b.apply(zero_ext_low, (words, 28));
        let word_charge = b.apply(zero_ext_high, (word_charge, 32));
        let mut regular = base;
        for item in [data, creation, word_charge, list_cost, authorization_gas] {
            regular = checked_add(b, regular, item);
        }
        let execution = checked_sub(b, self.gas_limit, regular);
        Gas {
            regular,
            floor,
            execution,
        }
    }
}

// A zero byte costs one token. Every other byte adds three tokens.
// Padded bytes contribute no surcharge.
#[scoped]
fn count_tokens(b: &mut Builder, raw: Wire, n: Wire) -> Wire {
    let keep = mask(b, n);
    let mut bytes = b.and(raw, keep);
    let mut counts = Vec::with_capacity(32);
    for i in 0..32 {
        let byte = if i == 31 {
            bytes
        } else {
            let (first, rest) = b.apply(split, (bytes, 8));
            bytes = rest;
            first
        };
        let zero = is_zero(b, byte);
        counts.push(b.apply(not, zero));
    }
    // Each addition needs one more bit, including a completely full word.
    for bits in 2..=6 {
        counts = counts
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                let a = b.apply(zero_ext_high, (pair[0], bits));
                let c = b.apply(zero_ext_high, (pair[1], bits));
                checked_add(b, a, c)
            })
            .collect();
    }
    let nonzero = b.apply(zero_ext_high, (counts[0], 8));
    let two = b.apply(shift_up, (nonzero, 1));
    let three = checked_add(b, two, nonzero);
    let n = b.apply(zero_ext_high, (n, 8));
    let tokens = checked_add(b, n, three);
    b.apply(zero_ext_high, (tokens, 32))
}

const DATA: [usize; 6] = [32, 32, 32, 32, 64, 40];
#[component(wtns_inputs=DATA)]
pub fn calldata(b: &mut Builder) {
    let [image, pos, end, tokens] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let [raw] = call.call_clocked(id!(rlp::window), &[image, pos, end], [264]);
    let b = &mut *call.b;
    let left = checked_sub(b, end, pos);
    let (n, rest) = take_word(b, left);
    let raw = b.apply(split, (raw, 256)).0;
    let amount = count_tokens(b, raw, n);
    let total = checked_add(b, tokens, amount);
    let pos = checked_sub(b, end, rest);
    let last = is_zero(b, rest);
    let again = b.apply(not, last);
    let next = [image, pos, end, total];
    call.finish_loop(again, &next, (id!(data_done), &next), [32]);
}
#[component(wtns_inputs=DATA)]
pub fn data_done(b: &mut Builder) {
    let result = b.wtns_input(3);
    Clocked::receive(b).reply([result]);
}

const ACCESS: [usize; 10] = [64, 64, 59, 32, 32, 32, 160, 32, 64, 40];
#[component(wtns_inputs=ACCESS)]
pub fn accounts(b: &mut Builder) {
    walk(b, false);
}
#[component(wtns_inputs=ACCESS)]
pub fn slots(b: &mut Builder) {
    walk(b, true);
}
#[component(wtns_inputs=ACCESS)]
pub fn warmed(b: &mut Builder) {
    let cost = b.wtns_input(7);
    Clocked::receive(b).reply([cost]);
}

fn walk(b: &mut Builder<impl CallConvention>, slot: bool) {
    let [a, c, d, image, start, end, owner, cost] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let mut list = Range { image, start, end };
    let price = call.b.constant(32, &[if slot { 1900 } else { 2400 }]);
    let mut cost = checked_add(call.b, cost, price);
    if slot {
        let index = list.fixed(&mut call, 32);
        call.with_memory([a, c, d], |ctx| {
            ctx.touch_slot(owner, index);
        });
    } else {
        let mut entry = list.list(&mut call);
        let address = entry.fixed(&mut call, 20);
        let keys = entry.list(&mut call);
        entry.finish(call.b);
        call.with_memory([a, c, d], |ctx| {
            ctx.touch_account(address);
        });
        let empty = keys.empty(call.b);
        if !call.b.branch(empty) {
            [cost] = call.call_clocked(
                id!(slots),
                &[a, c, d, image, keys.start, keys.end, address, cost],
                [32],
            );
        }
    }
    let last = list.empty(call.b);
    let again = call.b.apply(not, last);
    let next = [a, c, d, image, list.start, end, owner, cost];
    call.finish_loop(again, &next, (id!(warmed), &next), [32]);
}
