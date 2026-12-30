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
pub fn blockhash(mut ctx: Context) -> Handoff {
    let Some([n]) = operands(&mut ctx, 20) else {
        return ctx.exit(Outcome::Fault);
    };
    let hash = ctx.block_hash(n);
    ctx.push(hash);
    ctx.next()
}

#[opcode]
pub fn blobhash(mut ctx: Context) -> Handoff {
    let Some([i]) = operands(&mut ctx, 3) else {
        return ctx.exit(Outcome::Fault);
    };
    let hash = ctx.blob_hash(i);
    ctx.push(hash);
    ctx.next()
}
