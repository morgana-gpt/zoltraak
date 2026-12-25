use super::{instruction, operands, stack_word, word};
use crate::{Context, Handoff, Outcome, Stack, opcode};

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
