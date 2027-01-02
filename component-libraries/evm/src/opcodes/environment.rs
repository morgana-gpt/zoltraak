//! Fixed fields cost two gas. The two indexed operations replace the
//! operand on the stack and only access their vector on an in-range path.
use super::*;

component_registry!(pub ENVIRONMENT: [
    scalar = 0x32, scalar = 0x3a, scalar = 0x41..=0x46, scalar = 0x48, scalar = 0x4a,
    blockhash = 0x40, blobhash = 0x49,
]);

#[opcode]
pub fn scalar(mut ctx: Context) -> Handoff {
    let overflow = full(&mut ctx);
    if ctx.b.branch(overflow) || !charge(&mut ctx, 2) {
        return ctx.exit(Outcome::Fault);
    }
    let value = ctx.environment_word();
    ctx.push_at_current_step(value);
    ctx.next()
}

#[opcode]
pub fn blockhash(ctx: Context) -> Handoff {
    stack_result(ctx, 20, |ctx, [], n| {
        Some(ctx.block_hash(ctx.b.typed(n)).untyped())
    })
}

#[opcode]
pub fn blobhash(ctx: Context) -> Handoff {
    stack_result(ctx, 3, |ctx, [], i| {
        Some(ctx.blob_hash(ctx.b.typed(i)).untyped())
    })
}
