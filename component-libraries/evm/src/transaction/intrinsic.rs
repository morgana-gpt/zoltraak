//! Osaka intrinsic gas, calldata floor and EIP-2930 access-list effects.
use super::*;
use crate::Context;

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
        authorization_gas: Bits<32>,
    ) -> Gas {
        let data = self.data();
        let init = data.end.checked_sub(ctx.b, data.start);
        let max = ctx.b.literal(49152);
        let empty = ctx.b.literal(0);
        let init_code = self.fields.creation.select(ctx.b, init, empty);
        init_code.assert_le(ctx.b, max);
        let no_data = data.empty(ctx.b);
        let tokens = if ctx.b.branch(no_data) {
            empty
        } else {
            ctx.call_record(
                id!(calldata),
                Calldata {
                    data,
                    tokens: empty,
                },
            )
        };
        let items = self.access();
        let no_access = items.empty(ctx.b);
        let list_cost = if ctx.b.branch(no_access) {
            empty
        } else {
            let input = Access {
                frame: ctx.hot.registers(ctx.b),
                items,
                owner: ctx.b.literal(0),
                cost: empty,
            };
            ctx.call_record(id!(accounts), input)
        };
        let b = &mut *ctx.b;
        let limit = self.fields.gas_limit;
        let base = b.literal(21000);
        let floor_cost = token_cost(b, tokens, 10);
        let floor = base.checked_add(b, floor_cost);
        limit.checked_sub(b, floor);
        let data = token_cost(b, tokens, 4);
        let creation = b.literal(32000);
        let creation = self.fields.creation.select(b, creation, empty);
        // Initcode has already been bounded by 49,152 bytes.
        let words: Bits<27> = crate::bytes::checked_word_count(b, init_code);
        let word_charge = words.pad_low::<28>(b).zero_extend(b);
        let mut regular = base;
        for item in [data, creation, word_charge, list_cost, authorization_gas] {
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
fn count_tokens(b: &mut Builder, padded: Bits<256>, n: Bits<6>) -> Bits<32> {
    let mut bytes = padded.untyped();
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

#[derive(Lanes)]
struct Calldata {
    data: Range,
    tokens: Bits<32>,
}

#[component(wtns_inputs=clocked::<Calldata>())]
pub fn calldata(b: &mut Builder) {
    let (mut call, mut input) = Clocked::receive_record::<Calldata>(b);
    let (chunk, rest) = input.data.take_chunk(&mut call);
    let amount = count_tokens(call.b, chunk.word, chunk.len);
    input.tokens = input.tokens.checked_add(call.b, amount);
    let again = rest.is_zero(call.b).not(call.b);
    call.finish_record::<Bits<32>>(again, input, id!(data_done));
}

#[component(wtns_inputs=clocked::<Calldata>())]
pub fn data_done(b: &mut Builder) {
    let (call, input) = Clocked::receive_record::<Calldata>(b);
    call.reply_record(input.tokens);
}

#[derive(Lanes)]
struct Access {
    frame: Registers,
    items: Range,
    owner: Bits<160>,
    cost: Bits<32>,
}

enum Entry {
    Account,
    Slot,
}

#[component(wtns_inputs=clocked::<Access>())]
pub fn accounts(b: &mut Builder) {
    walk(b, Entry::Account);
}
#[component(wtns_inputs=clocked::<Access>())]
pub fn slots(b: &mut Builder) {
    walk(b, Entry::Slot);
}
#[component(wtns_inputs=clocked::<Access>())]
pub fn warmed(b: &mut Builder) {
    let (call, input) = Clocked::receive_record::<Access>(b);
    call.reply_record(input.cost);
}

fn walk(b: &mut Builder<impl CallConvention>, entry: Entry) {
    let (mut call, mut input) = Clocked::receive_record::<Access>(b);
    let price = call.b.literal(match entry {
        Entry::Account => 2400,
        Entry::Slot => 1900,
    });
    input.cost = input.cost.checked_add(call.b, price);
    match entry {
        Entry::Slot => {
            let index = input.items.fixed::<256, _>(&mut call);
            call.with_memory(input.frame, |ctx| {
                ctx.touch_slot(input.owner.untyped(), index.untyped());
            });
        }
        Entry::Account => {
            let mut entry = input.items.list(&mut call);
            let owner = entry.fixed::<160, _>(&mut call);
            let keys = entry.list(&mut call);
            entry.finish(call.b);
            call.with_memory(input.frame, |ctx| {
                ctx.touch_account(owner.untyped());
            });
            let empty = keys.empty(call.b);
            if !call.b.branch(empty) {
                let request = Access {
                    frame: input.frame,
                    items: keys,
                    owner,
                    cost: input.cost,
                };
                input.cost = call.call_record(id!(slots), request);
            }
        }
    }
    let last = input.items.empty(call.b);
    let again = call.b.typed::<1>(last).not(call.b);
    call.finish_record::<Bits<32>>(again, input, id!(warmed));
}
