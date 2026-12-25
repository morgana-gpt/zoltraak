//! Osaka instruction families. Compose OPCODES with an application's
//! OpcodeRunner and the controller resources. Keep non-opcode IDs above 255.
//! Only unassigned bytes and INVALID enter the shared invalid handler.
//! Bytes awaiting a runner capability stay unregistered.
use crate::{
    Context, Frames, Handoff, Kv, OpcodeRunner, Outcome, Stack, Table, Wire,
    channels::{equal, zero},
    opcode,
};
use rcs::dsl::build::{
    Builder, Config, Dag, component_registry,
    helpers::{broadcast, checked_add, overflowing_sub},
    primitives::{shift_up, split, zero_ext_high},
};

pub mod arithmetic;
pub mod gas;
pub mod word;

component_registry!(pub OPCODES: [
    stop = 0x00,
    arithmetic::binary = 0x01, arithmetic::binary = 0x03,
    arithmetic::binary = 0x10..=0x14, arithmetic::binary = 0x16..=0x18,
    arithmetic::binary = 0x1a..=0x1d,
    arithmetic::signextend = 0x0b,
    arithmetic::unary = 0x15, arithmetic::unary = 0x19,
    arithmetic::clz = 0x1e,
    read = 0x30, read = 0x33..=0x34, read = 0x36, read = 0x3d,
    read = 0x58..=0x5a, read = 0x5f,
    calldata_load = 0x35, pop = 0x50, mload = 0x51, store = 0x52..=0x53,
    jumpdest = 0x5b, tload = 0x5c, tstore = 0x5d,
    dup = 0x80..=0x8f, swap = 0x90..=0x9f,
    finish = 0xf3, finish = 0xfd,
    invalid = 0x0c..=0x0f, invalid = 0x1f, invalid = 0x21..=0x2f,
    invalid = 0x4b..=0x4f, invalid = 0xa5..=0xef, invalid = 0xf6..=0xf9,
    invalid = 0xfb..=0xfc, invalid = 0xfe
]);

fn charge(ctx: &mut Context<impl OpcodeRunner>, gas: u32) -> bool {
    let fee = ctx.b.constant(32, &[gas.into()]);
    ctx.try_charge(fee)
}

// Run common guards before specializing a multi-ID body. A fault needs only
// the family's membership constraint, with no per-opcode relation.
fn ready(ctx: &mut Context<impl OpcodeRunner>, required: u16, gas: u32) -> bool {
    !ctx.stack_underflow(required) && charge(ctx, gas)
}

fn full(ctx: &mut Context<impl Config>) -> Wire {
    ctx.b.apply(broadcast, (ctx.hot().height(), 10, 1))
}

/// Select a success conformation by looking at distinguishing opcode bits.
/// The hints are free. One equality binds the entire instruction byte even
/// if a dishonest generator picks the wrong leaf.
fn instruction(ctx: &mut Context<impl OpcodeRunner>, mut sorted: &[u8]) -> u8 {
    let opcode = ctx.hot().opcode();
    while sorted.len() > 1 {
        let bit = (sorted[0] ^ sorted[sorted.len() - 1]).ilog2() as usize;
        let cut = sorted.partition_point(|x| x & (1 << bit) == 0);
        let hint = ctx.b.apply(broadcast, (opcode, bit, 1));
        sorted = if ctx.b.decide(hint) {
            &sorted[cut..]
        } else {
            &sorted[..cut]
        };
    }
    let selected = ctx.b.constant(8, &[sorted[0].into()]);
    equal(ctx.b, opcode, selected);
    sorted[0]
}

fn stack_word(b: &mut Builder<impl Config>, x: Wire) -> Wire {
    b.apply(zero_ext_high, (x, 256))
}

#[opcode]
pub fn stop(ctx: Context) -> Handoff {
    ctx.exit(Outcome::Success)
}

#[opcode]
pub fn invalid(ctx: Context) -> Handoff {
    ctx.exit(Outcome::Fault)
}

#[opcode]
pub fn jumpdest(mut ctx: Context) -> Handoff {
    if !charge(&mut ctx, 1) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.next()
}

#[opcode]
pub fn pop(mut ctx: Context) -> Handoff {
    if !ready(&mut ctx, 1, 2) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.pop();
    ctx.next()
}

// The low nibble is n - 1 for both DUPn and SWAPn. After popping the top
// for SWAP the other operand is at exactly the same distance as for DUP.
fn stack_operand(ctx: &mut Context<impl Config>, minimum: u64) -> (Wire, Wire) {
    let (n, _) = ctx.b.apply(split, (ctx.hot().opcode(), 4));
    let at = ctx.b.apply(zero_ext_high, (n, 10));
    let n = ctx.b.apply(zero_ext_high, (n, 5));
    let base = ctx.b.constant(5, &[minimum]);
    let required = checked_add(ctx.b, n, base);
    let required = ctx.b.apply(zero_ext_high, (required, 11));
    let (_, short) = overflowing_sub(ctx.b, ctx.hot().height(), required);
    (at, short)
}

/// DUP1 through DUP16. Return the peek distance, underflow and overflow.
pub fn dup_operand(ctx: &mut Context<impl Config>) -> (Wire, Wire, Wire) {
    let (at, short) = stack_operand(ctx, 1);
    (at, short, full(ctx))
}

/// SWAP1 through SWAP16. Return the peek distance after popping and underflow.
pub fn swap_operand(ctx: &mut Context<impl Config>) -> (Wire, Wire) {
    stack_operand(ctx, 2)
}

#[opcode]
pub fn dup(mut ctx: Context) -> Handoff {
    let (at, short, overflow) = dup_operand(&mut ctx);
    if ctx.b.branch(short) || ctx.b.branch(overflow) || !charge(&mut ctx, 3) {
        return ctx.exit(Outcome::Fault);
    }
    let value = ctx.peek(at);
    ctx.push(value);
    ctx.next()
}

#[opcode]
pub fn swap(mut ctx: Context) -> Handoff {
    let (at, short) = swap_operand(&mut ctx);
    if ctx.b.branch(short) || !charge(&mut ctx, 3) {
        return ctx.exit(Outcome::Fault);
    }
    let top = ctx.pop();
    let other = ctx.peek(at);
    ctx.replace(at, top);
    ctx.push(other);
    ctx.next()
}

/// All cost two gas, take no inputs and grow the stack by one.
#[opcode]
pub fn read(mut ctx: Context) -> Handoff {
    let overflow = full(&mut ctx);
    if ctx.b.branch(overflow) || !charge(&mut ctx, 2) {
        return ctx.exit(Outcome::Fault);
    }
    let value = match instruction(
        &mut ctx,
        &[0x30, 0x33, 0x34, 0x36, 0x3d, 0x58, 0x59, 0x5a, 0x5f],
    ) {
        0x30 => ctx.frame_info().account,
        0x33 => ctx.frame_info().caller,
        0x34 => ctx.frame_info().value,
        0x36 => ctx.calldata().byte_len(),
        0x3d => ctx.returndata().byte_len(),
        0x58 => ctx.hot().pc(),
        0x59 => {
            let words = ctx.hot().memory_words();
            let count = ctx.b.apply(zero_ext_high, (words, 26));
            ctx.b.apply(shift_up, (count, 5))
        }
        0x5a => ctx.hot().gas(), // remaining after paying for GAS
        0x5f => zero(ctx.b, 256),
        _ => unreachable!(),
    };
    let value = stack_word(ctx.b, value);
    ctx.push(value);
    ctx.next()
}

#[opcode]
pub fn calldata_load(mut ctx: Context) -> Handoff {
    if !ready(&mut ctx, 1, 3) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let word = ctx.calldata().load_padded(offset);
    ctx.push(word);
    ctx.next()
}

#[opcode]
pub fn mload(mut ctx: Context) -> Handoff {
    if !ready(&mut ctx, 1, 3) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let Some(word) = ctx.try_mload(offset) else {
        return ctx.exit(Outcome::Fault);
    };
    ctx.push(word);
    ctx.next()
}

#[opcode]
pub fn store(mut ctx: Context) -> Handoff {
    if !ready(&mut ctx, 2, 3) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let value = ctx.pop();
    let byte = ctx.b.apply(broadcast, (ctx.hot().opcode(), 0, 1));
    let ok = if ctx.b.branch(byte) {
        ctx.try_mstore8(offset, value)
    } else {
        ctx.try_mstore(offset, value)
    };
    if !ok {
        return ctx.exit(Outcome::Fault);
    }
    ctx.next()
}

#[opcode]
pub fn tload(mut ctx: Context) -> Handoff {
    if !ready(&mut ctx, 1, 100) {
        return ctx.exit(Outcome::Fault);
    }
    let key = ctx.pop();
    let slot = Table::Transient.at(ctx.frame_info().account, key);
    let value = ctx.get(slot);
    ctx.push(value);
    ctx.next()
}

#[opcode]
pub fn tstore(mut ctx: Context) -> Handoff {
    if !ready(&mut ctx, 2, 100) || ctx.b.branch(ctx.hot().read_only()) {
        return ctx.exit(Outcome::Fault);
    }
    let key = ctx.pop();
    let value = ctx.pop();
    let slot = Table::Transient.at(ctx.frame_info().account, key);
    ctx.set(slot, value);
    ctx.next()
}

#[opcode]
pub fn finish(mut ctx: Context) -> Handoff {
    if ctx.stack_underflow(2) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let size = ctx.pop();
    let revert = ctx.b.apply(broadcast, (ctx.hot().opcode(), 3, 1));
    if ctx.b.branch(revert) {
        ctx.revert(offset, size)
    } else {
        ctx.return_bytes(offset, size)
    }
}
