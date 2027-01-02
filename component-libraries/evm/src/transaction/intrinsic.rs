//! Osaka intrinsic gas, calldata floor and EIP-2930 access-list effects.
use super::*;
use crate::{
    Bits, Context,
    bytes::stream::{mask, take_word},
};

component_registry!(pub INTRINSIC:[calldata,data_done,accounts,slots,warmed]);

pub struct Gas {
    pub regular: Bits<32>,
    pub floor: Bits<32>,
    pub execution: Bits<32>,
}

fn token_cost(b: &mut Builder<impl Config>, tokens: Bits<32>, rate: u64) -> Bits<32> {
    let rate = b.literal(rate);
    tokens.full_mul::<64>(b, rate).checked_narrow(b)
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
        assert_le(ctx.b, init_code, max);
        let mut tokens = empty;
        let no_data = self.data.empty(ctx.b);
        if !ctx.b.branch(no_data) {
            let Range { image, start, end } = self.data;
            [tokens] = ctx.call_clocked(id!(calldata), &[image, start, end, empty], [32]);
        }
        let mut list_cost = empty;
        let no_access = self.access.empty(ctx.b);
        if !ctx.b.branch(no_access) {
            let [a, c, d] = ctx.hot.registers(ctx.b).wires();
            let Range { image, start, end } = self.access;
            let owner = zero(ctx.b, 160);
            [list_cost] = ctx.call_clocked(
                id!(accounts),
                &[a, c, d, image, start, end, owner, empty],
                [32],
            );
        }
        let b = &mut *ctx.b;
        let tokens = b.typed(tokens);
        let limit = b.typed::<32>(self.gas_limit);
        let base = b.literal(21000);
        let floor_cost = token_cost(b, tokens, 10);
        let floor = base.checked_add(b, floor_cost);
        limit.checked_sub(b, floor);
        let data = token_cost(b, tokens, 4);
        let creation = b.literal(32000);
        let creation = b
            .typed::<1>(self.creation)
            .select(b, creation, b.typed(empty));
        // Initcode has already been bounded by 49,152 bytes.
        let init_code = b.typed::<32>(init_code);
        let words: Bits<27> = crate::bytes::checked_word_count(b, init_code);
        let word_charge = words.pad_low::<28>(b).zero_extend(b);
        let mut regular = base;
        for item in [
            data,
            creation,
            word_charge,
            b.typed(list_cost),
            b.typed(authorization_gas),
        ] {
            regular = regular.checked_add(b, item);
        }
        let execution = limit.checked_sub(b, regular);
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
fn count_tokens(b: &mut Builder, raw: Bits<256>, n: Bits<6>) -> Bits<32> {
    let keep = mask(b, n);
    let mut bytes = b.and(raw.untyped(), keep);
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
    let nonzero = b.typed::<6>(counts[0]);
    let three = crate::opcodes::gas::triple(b, nonzero);
    let n = n.zero_extend::<8>(b);
    n.checked_add(b, three).zero_extend(b)
}

const DATA: [usize; 6] = [32, 32, 32, 32, 64, 40];
#[component(wtns_inputs=DATA)]
pub fn calldata(b: &mut Builder) {
    let [image, pos, end, tokens] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let [raw] = call.call_clocked(id!(rlp::window), &[image, pos, end], [264]);
    let b = &mut *call.b;
    let left = b.typed::<32>(end).checked_sub(b, b.typed(pos));
    let (n, rest) = take_word(b, left);
    let raw = b.apply(split, (raw, 256)).0;
    let amount = count_tokens(b, b.typed(raw), n);
    let total = b.typed(tokens).checked_add(b, amount).untyped();
    let pos = checked_sub(b, end, rest.untyped());
    let last = is_zero(b, rest.untyped());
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
