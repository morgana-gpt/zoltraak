//! Account inspection reads the stored code, including a delegation
//! indicator verbatim. Only message entry follows that indicator.
use super::*;
use crate::{bytes::is_zero, code::SealedImage};
use rcs::dsl::build::helpers::select;

component_registry!(pub ACCOUNTS: [
    inspect = 0x31, inspect = 0x3b, inspect = 0x3f,
    extcodecopy = 0x3c, selfbalance = 0x47,
]);

fn pop_address(ctx: &mut Context<impl OpcodeRunner>) -> Wire {
    let word = ctx.pop();
    ctx.b.apply(split, (word, 160)).0
}

fn code(ctx: &mut Context<impl OpcodeRunner>, address: Wire) -> Option<SealedImage> {
    let (hash, empty) = ctx.stored_code(address);
    if ctx.b.branch(empty) {
        return None;
    }
    Some(ctx.load_advised_code(hash))
}

// BALANCE, EXTCODESIZE and EXTCODEHASH have the same stack and access
// checks. Only the success conformation needs to distinguish the bytes.
#[opcode]
pub fn inspect(mut ctx: Context) -> Handoff {
    if ctx.stack_underflow(1) {
        return ctx.exit(Outcome::Fault);
    }
    let address = pop_address(&mut ctx);
    if !ctx.charge_access(address) {
        return ctx.exit(Outcome::Fault);
    }
    let result = match instruction(&mut ctx, &[0x31, 0x3b, 0x3f]) {
        0x31 => ctx.field(address, 2),
        0x3b => match code(&mut ctx, address) {
            Some(image) => stack_word(ctx.b, image.byte_len),
            None => zero(ctx.b, 256),
        },
        0x3f => {
            // EIP-1052 distinguishes a dead account from a live one with
            // no code. The latter returns Keccak of the empty byte string.
            let account = ctx.account(address);
            let dead = account.dead(ctx.b);
            let none = zero(ctx.b, 256);
            select(ctx.b, dead, none, account.code_hash)
        }
        _ => unreachable!(),
    };
    ctx.push(result);
    ctx.next()
}

#[opcode]
pub fn selfbalance(mut ctx: Context) -> Handoff {
    let overflow = full(&mut ctx);
    if ctx.b.branch(overflow) || !charge(&mut ctx, 5) {
        return ctx.exit(Outcome::Fault);
    }
    let owner = ctx.frame_info().account;
    let balance = ctx.field(owner, 2);
    ctx.push(balance);
    ctx.next()
}

#[opcode]
pub fn extcodecopy(mut ctx: Context) -> Handoff {
    if ctx.stack_underflow(4) {
        return ctx.exit(Outcome::Fault);
    }
    let address = pop_address(&mut ctx);
    let [dst, src, len] = std::array::from_fn(|_| ctx.pop());
    if !ctx.charge_access(address) || !ctx.try_charge_words(len, 3) {
        return ctx.exit(Outcome::Fault);
    }
    let Some(range) = ctx.try_memory_range(dst, len) else {
        return ctx.exit(Outcome::Fault);
    };
    // A zero-length copy still warms the account, but needs no code advice.
    let empty = is_zero(ctx.b, len);
    if !ctx.b.branch(empty) {
        let image = code(&mut ctx, address);
        ctx.copy_external_code(range, src, image);
    }
    ctx.next()
}

#[opcode]
pub fn selfdestruct(mut ctx: Context) -> Handoff {
    if ctx.b.branch(ctx.hot().read_only()) || ctx.stack_underflow(1) {
        return ctx.exit(Outcome::Fault);
    }
    let beneficiary = pop_address(&mut ctx);
    if !ctx.selfdestruct(beneficiary) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.exit(Outcome::Success)
}
