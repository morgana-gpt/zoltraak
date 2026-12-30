use super::{division, instruction, operands, prepare, stack_word, word};
use crate::{
    Clock, Context, Handoff, Outcome, Stack, TailOnly, Wire,
    bytes::is_zero,
    channels::{equal, zero},
    opcode,
};
use rcs::dsl::build::{
    Builder, CallConvention, Dag, component,
    custom::mul256,
    helpers::{broadcast, checked_sub, select, shl},
    id,
    primitives::{not, shift_up, split, zero_ext_low},
};

pub const BINARY: &[u8] = &[
    0x01, 0x03, 0x10, 0x11, 0x12, 0x13, 0x14, 0x16, 0x17, 0x18, 0x1a, 0x1b, 0x1c, 0x1d,
];

#[opcode]
pub fn binary(mut ctx: Context) -> Handoff {
    if !prepare(&mut ctx, 2, 3) {
        return ctx.exit(Outcome::Fault);
    }
    let x = ctx.pop();
    // The result replaces the second operand. No intervening stack access
    // is needed, so close its original read with the computed value.
    let replaced = ctx.update_top(|ctx, y| {
        let op = instruction(ctx, BINARY);
        Some(word::binary(ctx.b, op, x, y))
    });
    assert!(replaced);
    ctx.next()
}

#[opcode]
pub fn product(mut ctx: Context) -> Handoff {
    let Some([x, y]) = operands(&mut ctx, 5) else {
        return ctx.exit(Outcome::Fault);
    };
    let op = instruction(&mut ctx, &[0x02, 0x04, 0x05, 0x06, 0x07]);
    let result = match op {
        0x02 => ctx.b.mul256(id!(mul256), x, y).0,
        _ if division::zero_result(ctx.b, op, y) => zero(ctx.b, 256),
        0x04 => division::div_rem(ctx.b, x, y).0,
        0x06 => division::div_rem(ctx.b, x, y).1,
        0x05 | 0x07 => division::signed_nonzero(ctx.b, op, x, y),
        _ => unreachable!(),
    };
    ctx.push(result);
    ctx.next()
}

#[opcode]
pub fn modular(mut ctx: Context) -> Handoff {
    let Some([x, y, d]) = operands(&mut ctx, 8) else {
        return ctx.exit(Outcome::Fault);
    };
    // ADDMOD and MULMOD share the zero and one modulus path.
    let result = if division::zero_result(ctx.b, 0x08, d) {
        zero(ctx.b, 256)
    } else {
        let mul = ctx.b.apply(broadcast, (ctx.hot().opcode(), 0, 1));
        if ctx.b.branch(mul) {
            let (lo, hi) = ctx.b.mul256(id!(mul256), x, y);
            let [reduce] = division::reduce_high::apply(ctx.b, [hi, d]);
            let reduce = ctx.b.decide(reduce);
            division::wide_rem(ctx.b, lo, hi, d, reduce)
        } else {
            division::addmod_nontrivial(ctx.b, x, y, d)
        }
    };
    ctx.push(result);
    ctx.next()
}

#[opcode]
pub fn exp(mut ctx: Context) -> Handoff {
    let Some([base, exponent]) = operands(&mut ctx, 0) else {
        return ctx.exit(Outcome::Fault);
    };
    let (clz, gas) = word::leading_zeros_and_exp_cost(ctx.b, exponent);
    if !ctx.try_charge(gas) {
        return ctx.exit(Outcome::Fault);
    }
    let result = exponentiate(&mut ctx, base, exponent, clz);
    ctx.push(result);
    ctx.next()
}

// The exit accepts the same state as a step. Only the target ID changes
// at the loop boundary, so forwarding the payload needs no selection gates.
pub const POWER_INPUTS: [usize; 5] = [256, 256, 255, 9, 64];

/// Use the constrained leading-zero count from EXP gas accounting. Exponent
/// zero seeds 1 (including 0^0). Zero and one both go straight to the exit.
pub fn exponentiate(
    ctx: &mut Context<impl CallConvention>,
    base: Wire,
    exponent: Wire,
    clz: Wire,
) -> Wire {
    let b = &mut *ctx.b;
    let (shift, empty) = b.apply(split, (clz, 8));
    let one = b.constant(256, &[1, 0, 0, 0]);
    let acc = select(b, empty, one, base);
    let aligned = shl(b, exponent, shift);
    let (bits, _) = b.apply(split, (aligned, 255));
    let squares = b.apply(not, shift);
    let none = zero(b, 8);
    let squares = select(b, empty, none, squares);
    let work = b.apply(zero_ext_low, (squares, 9));
    let done = is_zero(b, squares);
    let target = select(b, done, id!(power_done), id!(power));
    let [value] = ctx.call_tail_only(target, &[acc, base, bits, work], [256]);
    value
}

/// Read the remaining bits from most to least significant. The counter is
/// twice the remaining squares plus one if the last square needs a multiply.
/// Each iteration spends exactly one BitZ call and strictly decreases it.
#[component(wtns_inputs = POWER_INPUTS)]
pub fn power(b: &mut Builder) {
    let [acc, base, bits, work] = std::array::from_fn(|i| b.wtns_input(i));
    let (pending, _) = b.apply(split, (work, 1));
    let factor = select(b, pending, base, acc);
    let result = b.mul256(id!(mul256), acc, factor).0;

    // A square consumes a bit. For a zero bit it skips the multiply too.
    let bit = b.apply(broadcast, (bits, 254, 1));
    let shifted = b.apply(shift_up, (bits, 1));
    let bits = select(b, pending, bits, shifted);
    let square = b.apply(not, pending);
    let clear = b.apply(not, bit);
    let skip = b.and(square, clear);
    let one = b.constant(9, &[1]);
    let two = b.constant(9, &[2]);
    let cost = select(b, skip, two, one);
    let left = checked_sub(b, work, cost);
    let done = is_zero(b, left);
    let again = b.apply(not, done);
    let next = [result, base, bits, left];
    TailOnly::receive(b).finish_loop(again, &next, (id!(power_done), &next), [256]);
}

#[component(wtns_inputs = POWER_INPUTS)]
pub fn power_done(b: &mut Builder) {
    let result = b.wtns_input(0);
    let work = b.wtns_input(3);
    let clear = zero(b, 9);
    equal(b, work, clear);
    TailOnly::receive(b).reply([result]);
}

#[opcode]
pub fn unary(mut ctx: Context) -> Handoff {
    let Some([x]) = operands(&mut ctx, 3) else {
        return ctx.exit(Outcome::Fault);
    };
    let op = instruction(&mut ctx, &[0x15, 0x19]);
    let result = word::unary(ctx.b, op, x);
    ctx.push(result);
    ctx.next()
}

#[opcode]
pub fn signextend(mut ctx: Context) -> Handoff {
    let Some([index, value]) = operands(&mut ctx, 5) else {
        return ctx.exit(Outcome::Fault);
    };
    let result = word::signextend(ctx.b, index, value);
    ctx.push(result);
    ctx.next()
}

#[opcode]
pub fn clz(mut ctx: Context) -> Handoff {
    let Some([x]) = operands(&mut ctx, 5) else {
        return ctx.exit(Outcome::Fault);
    };
    let (count, _) = word::leading_zeros_and_exp_cost(ctx.b, x);
    let result = stack_word(ctx.b, count);
    ctx.push(result);
    ctx.next()
}
