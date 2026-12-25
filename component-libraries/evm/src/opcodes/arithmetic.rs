use super::{below_hint, division, instruction, operands, stack_word, word};
use crate::{
    Context, Handoff, Outcome, Stack, Wire,
    channels::{equal, zero},
    opcode,
};
use rcs::dsl::build::{
    Builder, Config, Dag, component,
    custom::mul256,
    helpers::{broadcast, checked_sub},
    id,
    primitives::{not, shift_down, split},
};

pub const BINARY: &[u8] = &[
    0x01, 0x03, 0x10, 0x11, 0x12, 0x13, 0x14, 0x16, 0x17, 0x18, 0x1a, 0x1b, 0x1c, 0x1d,
];

#[opcode]
pub fn binary(mut ctx: Context) -> Handoff {
    let Some([x, y]) = operands(&mut ctx, 3) else {
        return ctx.exit(Outcome::Fault);
    };
    let op = instruction(&mut ctx, BINARY);
    let result = word::binary(ctx.b, op, x, y);
    ctx.push(result);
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
    // clz == 256 exactly for exponent zero. Otherwise 255 − clz is
    // the number of squarings below the leading one.
    let (low, empty) = ctx.b.apply(split, (clz, 8));
    let result = if ctx.b.branch(empty) {
        ctx.b.constant(256, &[1, 0, 0, 0])
    } else {
        let steps = ctx.b.apply(not, low);
        let [value] = ctx.b.call_sync(id!(power), &[base, exponent, steps], [256]);
        value
    };
    ctx.push(result);
    ctx.next()
}

/// One recursive component for every nonzero exponent. The authenticated
/// eight-bit step count strictly decreases on every recursive edge.
#[component(wtns_inputs = [256, 256, 8])]
pub fn power(b: &mut Builder) {
    let [base, exponent, steps] = std::array::from_fn(|i| b.wtns_input(i));
    if below_hint(b, steps, 1) {
        let one = b.constant(256, &[1, 0, 0, 0]);
        equal(b, exponent, one);
        b.wtns_return([base]);
        return;
    }
    let one = b.constant(8, &[1]);
    let next = checked_sub(b, steps, one);
    let half = b.apply(shift_down, (exponent, 1));
    let [child] = b.call_sync(id!(power), &[base, half, next], [256]);
    let bit = b.apply(broadcast, (exponent, 0, 1));
    let odd = b.branch(bit);
    let result = power_step(b, base, child, odd);
    b.wtns_return([result]);
}

/// x^(2k) = (x^k)^2, with one more multiplication for odd powers.
pub fn power_step(b: &mut Builder<impl Config>, base: Wire, child: Wire, odd: bool) -> Wire {
    let square = b.mul256(id!(mul256), child, child).0;
    if odd {
        b.mul256(id!(mul256), square, base).0
    } else {
        square
    }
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
