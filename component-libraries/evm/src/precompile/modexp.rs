//! Osaka modular exponentiation, EIPs 198, 7823 and 7883.
//! The precompile accepts 0..=1024 bytes per integer. Read and price the
//! header first. Operand reads and writes each walk just their own range.
use super::*;
use crate::{Bits, Clock, Clocked, bytes::swap_bytes};
use rcs::dsl::build::{
    CallConvention, Dag, component_registry,
    helpers::{assert_equal, checked_narrow, is_zero, zero},
    id,
};

pub mod arithmetic;
mod gas;

const MAX_BITS: usize = 8192;

component_registry!(pub MODEXP: [
    modexp, piece, read, read_done, write, write_done, ...arithmetic::ARITHMETIC
]);

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn modexp<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b));
    b.wtns_return([]);
}

fn run<C: OpcodeRunner>(mut ctx: Context<C>) {
    let [_, a, c, d] = ctx.hot.pack(ctx.b);
    let full = ctx.b.constant(11, &[32]);
    let lengths = [0, 32, 64].map(|i| {
        let start = ctx.b.constant(12, &[i]);
        let [length] = ctx.call_clocked(id!(piece), &[a, c, d, start, full], [256]);
        ctx.b.typed(length)
    });
    let valid = gas::valid_lengths(ctx.b, lengths);
    if !ctx.b.branch(valid.untyped()) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let [base_len, exp_len, mod_len] = lengths.map(|len| len.checked_narrow::<11>(ctx.b));
    let base_start = ctx.b.literal::<12>(96);
    let base_size = base_len.zero_extend(ctx.b);
    let exp_start = base_start.checked_add(ctx.b, base_size);
    let exp_size = exp_len.zero_extend(ctx.b);
    let mod_start = exp_start.checked_add(ctx.b, exp_size);
    let head_len = gas::head_size(ctx.b, exp_len);
    let [head] = ctx.call_clocked(
        id!(piece),
        &[a, c, d, exp_start.untyped(), head_len.untyped()],
        [256],
    );
    let head = ctx.b.typed(head);
    let cost = gas::cost(ctx.b, base_len, exp_len, mod_len, head);
    if !ctx.try_charge(cost.untyped()) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let empty = mod_len.is_zero(ctx.b);
    if ctx.b.branch(empty.untyped()) {
        return C::exit(ctx, Outcome::Success, None);
    }
    let clear = zero(ctx.b, MAX_BITS);
    let [base, exp, p] = [
        (base_start, base_len),
        (exp_start, exp_len),
        (mod_start, mod_len),
    ]
    .map(|(start, n)| {
        ctx.call_clocked(
            id!(read),
            &[a, c, d, start.untyped(), n.untyped(), clear],
            [MAX_BITS],
        )[0]
    });
    let [result] = ctx.call_clocked(id!(arithmetic::power), &[base, exp, p], [MAX_BITS]);
    // Put the least significant word at the high end of the reservation.
    // The memory view then skips the unused prefix of the first word.
    let length = mod_len.zero_extend::<26>(ctx.b).untyped();
    let _window = ctx.precompile_output(length);
    let words = ctx.hot.words;
    let end = ctx.b.apply(zero_ext_low, (words, 26));
    let off = checked_sub(ctx.b, end, length);
    let output = ctx.paid_range(off, length);
    let [_, a, c, d] = ctx.hot.pack(ctx.b);
    ctx.call_clocked(id!(write), &[a, c, d, words, result], []);
    C::exit(ctx, Outcome::Success, Some(output));
}

// The offset is at most 96+3*1024 bytes. Only the first n<=32 bytes belong
// to this integer. Drop all following bytes (even when calldata continues).
#[component(wtns_inputs=[64,64,59,12,11,64,40])]
pub fn piece<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    let [a, c, d, start, n] = std::array::from_fn(|i| b.wtns_input(i));
    let offset = b.apply(zero_ext_high, (start, 256));
    let full = b.constant(11, &[32]);
    let unwanted = checked_sub(b, full, n);
    let bytes = checked_narrow(b, unwanted, 6);
    let shift = b.apply(zero_ext_low, (bytes, 9));
    let mut word = zero(b, 256);
    let mut call = Clocked::receive(b);
    call.with_memory([a, c, d], |ctx| word = ctx.calldata().load_padded(offset));
    let value = shr(call.b, word, shift);
    call.reply([value]);
}

#[component(wtns_inputs=[64,64,59,12,11,8192,64,40])]
pub fn read(b: &mut Builder) {
    let [a, c, d, start, n, acc] = std::array::from_fn(|i| b.wtns_input(i));
    // A partial word (if any) comes first. Every subsequent shift is
    // constant and the declared length bounds the number of live bits.
    let rem = b.apply(split, (n, 5)).0;
    let partial = b.apply(zero_ext_high, (rem, 11));
    let aligned = is_zero(b, rem);
    let empty = is_zero(b, n);
    let any = b.apply(not, empty);
    let full = b.and(aligned, any);
    let word = b.constant(11, &[32]);
    let bytes = select(b, full, word, partial);
    let next = b.apply(zero_ext_high, (bytes, 12));
    let next = checked_add(b, start, next);
    let left = checked_sub(b, n, bytes);
    let done = is_zero(b, left);
    let mut call = Clocked::receive(b);
    let [lo] = call.call_clocked(id!(piece), &[a, c, d, start, bytes], [256]);
    let high = call.b.apply(split, (acc, MAX_BITS - 256)).0;
    let result = call.b.apply(join, (lo, high));
    let more = call.b.apply(not, done);
    let next = [a, c, d, next, left, result];
    call.finish_loop(more, &next, (id!(read_done), &next), [MAX_BITS]);
}

#[component(wtns_inputs=[64,64,59,12,11,8192,64,40])]
pub fn read_done(b: &mut Builder) {
    let value = b.wtns_input(5);
    Clocked::receive(b).reply([value]);
}

#[component(wtns_inputs=[64,64,59,21,8192,64,40])]
pub fn write(b: &mut Builder) {
    let [a, c, d, n, result] = std::array::from_fn(|i| b.wtns_input(i));
    let one = b.constant(21, &[1]);
    let index = checked_sub(b, n, one);
    let (lo, rest) = b.apply(split, (result, 256));
    let raw = b.apply(swap_bytes, lo);
    let mut call = Clocked::receive(b);
    call.with_memory([a, c, d], |ctx| ctx.store(index, raw));
    let done = is_zero(call.b, index);
    let more = call.b.apply(not, done);
    let rest = call.b.apply(zero_ext_high, (rest, MAX_BITS));
    let next = [a, c, d, index, rest];
    call.finish_loop(more, &next, (id!(write_done), &next), []);
}

#[component(wtns_inputs=[64,64,59,21,8192,64,40])]
pub fn write_done(b: &mut Builder) {
    let rest = b.wtns_input(4);
    let z = zero(b, MAX_BITS);
    assert_equal(b, rest, z);
    Clocked::receive(b).reply([]);
}
