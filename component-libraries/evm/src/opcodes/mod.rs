//! Osaka instruction families. Compose OPCODES with an application's
//! OpcodeRunner and the controller resources. Keep non-opcode IDs above 255.
//! Only unassigned bytes and INVALID enter the shared invalid handler.
use crate::{
    Context, DataKind, Frames, Handoff, Kv, OpcodeRunner, Outcome, Table, Wire,
    channels::{equal, zero},
    opcode,
};
use rcs::dsl::build::{
    Builder, Config, Dag, U, advice, component_registry,
    helpers::{broadcast, checked_add, overflowing_sub},
    primitives::{shift_up, split, zero_ext_high},
};

pub mod arithmetic;
pub mod creation;
pub mod division;
pub mod environment;
pub mod external;
pub mod gas;
pub mod message;
pub mod word;

component_registry!(pub OPCODES: [
    ...external::ACCOUNTS,
    external::selfdestruct = 0xff,
    ...environment::ENVIRONMENT,
    stop = 0x00,
    arithmetic::binary = 0x01, arithmetic::binary = 0x03,
    arithmetic::product = 0x02, arithmetic::product = 0x04..=0x07,
    arithmetic::modular = 0x08..=0x09,
    arithmetic::exp = 0x0a,
    arithmetic::binary = 0x10..=0x14, arithmetic::binary = 0x16..=0x18,
    arithmetic::binary = 0x1a..=0x1d,
    arithmetic::signextend = 0x0b,
    arithmetic::unary = 0x15, arithmetic::unary = 0x19,
    arithmetic::clz = 0x1e,
    keccak256 = 0x20,
    read = 0x30, read = 0x33..=0x34, read = 0x36, read = 0x38, read = 0x3d,
    read = 0x58..=0x5a, read = 0x5f,
    calldata_load = 0x35, copy = 0x37, copy = 0x39, copy = 0x3e, copy = 0x5e,
    pop = 0x50, mload = 0x51, store = 0x52..=0x53,
    sload = 0x54, sstore = 0x55, jump = 0x56, jumpi = 0x57,
    jumpdest = 0x5b, tload = 0x5c, tstore = 0x5d,
    push = 0x60..=0x7f,
    dup = 0x80..=0x8f, swap = 0x90..=0x9f,
    log = 0xa0..=0xa4,
    creation::create = 0xf0, creation::create2 = 0xf5,
    message::call = 0xf1, message::callcode = 0xf2, message::delegatecall = 0xf4, message::staticcall = 0xfa,
    finish = 0xf3, finish = 0xfd,
    invalid = 0x0c..=0x0f, invalid = 0x1f, invalid = 0x21..=0x2f,
    invalid = 0x4b..=0x4f, invalid = 0xa5..=0xef, invalid = 0xf6..=0xf9,
    invalid = 0xfb..=0xfc, invalid = 0xfe
]);

fn charge(ctx: &mut Context<impl OpcodeRunner>, gas: u32) -> bool {
    let fee = ctx.b.constant(32, &[gas.into()]);
    ctx.try_charge(fee)
}

impl<C: OpcodeRunner> Context<'_, '_, C> {
    fn charge_access(&mut self, address: Wire) -> bool {
        let warm = self.touch_account(address);
        let fee = gas::access(self.b, warm);
        self.try_charge(fee)
    }
}

#[doc(hidden)]
#[advice(pure)]
pub fn below<const N: usize>(x: U<N>, bound: U<32>) -> U<1> {
    let limbs = x.words();
    let words = limbs.as_ref();
    let short = words[0] < bound.words()[0] && words[1..].iter().all(|&w| w == 0);
    U::<1>::from_words([u64::from(short)])
}

// The short path proves that all bits above the bound vanish. For three
// operands the low two bits must also differ from 11. The other path must
// establish its own preconditions.
fn below_hint(b: &mut Builder<impl Config>, x: Wire, bound: usize) -> bool {
    let limit = b.constant(32, &[bound as u64]);
    let [short] = below::apply(b, [x, limit]);
    if !b.decide(short) {
        return false;
    }
    let high = match bound {
        1 => x,
        2 => b.apply(split, (x, 1)).1,
        3 => {
            let (low, high) = b.apply(split, (x, 2));
            let (bit0, bit1) = b.apply(split, (low, 1));
            let clear = zero(b, 1);
            b.assert_and(bit0, bit1, clear);
            high
        }
        _ => unreachable!("expected one to three operands"),
    };
    let clear = zero(b, high.bits());
    equal(b, high, clear);
    true
}

// The actual pops still prove the decrements. A gas fault suffices
// independently, even if both checks would fail.
fn prepare(ctx: &mut Context<impl OpcodeRunner>, count: usize, gas: u32) -> bool {
    !below_hint(ctx.b, ctx.hot().height(), count) && (gas == 0 || charge(ctx, gas))
}

fn operands<const N: usize>(ctx: &mut Context<impl OpcodeRunner>, gas: u32) -> Option<[Wire; N]> {
    prepare(ctx, N, gas).then(|| ctx.pop_at_dispatch())
}

// Consume N + 1 operands and write the result to the deepest one's slot.
// A failed computation still pops it and closes the read unchanged.
fn stack_result<C: OpcodeRunner, const N: usize>(
    mut ctx: Context<C>,
    gas: u32,
    compute: impl FnOnce(&mut Context<C>, [Wire; N], Wire) -> Option<Wire>,
) -> Handoff {
    if !prepare(&mut ctx, N + 1, gas) {
        return ctx.exit(Outcome::Fault);
    }
    let args = ctx.pop_at_dispatch();
    if ctx.update_top_at_dispatch(|ctx, last| compute(ctx, args, last)) {
        ctx.next()
    } else {
        ctx.exit(Outcome::Fault)
    }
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
pub fn jump(mut ctx: Context) -> Handoff {
    let Some([dst]) = operands(&mut ctx, 8) else {
        return ctx.exit(Outcome::Fault);
    };
    OpcodeRunner::taken_jump(ctx, dst)
}

#[opcode]
pub fn jumpi(mut ctx: Context) -> Handoff {
    let Some([dst, condition]) = operands(&mut ctx, 10) else {
        return ctx.exit(Outcome::Fault);
    };
    let skip = crate::bytes::is_zero(ctx.b, condition);
    if ctx.b.branch(skip) {
        return ctx.next();
    }
    OpcodeRunner::taken_jump(ctx, dst)
}

#[opcode]
pub fn jumpdest(ctx: Context) -> Handoff {
    run_jumpdest(ctx)
}

pub(crate) fn run_jumpdest(mut ctx: Context<impl OpcodeRunner>) -> Handoff {
    if !charge(&mut ctx, 1) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.next()
}

#[opcode]
pub fn pop(mut ctx: Context) -> Handoff {
    if !prepare(&mut ctx, 1, 2) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.discard_top();
    ctx.next()
}

struct StackOperand {
    distance: Wire,
    index: Wire,
    short: Wire,
}

// The low nibble is n - 1. The underflow subtraction also locates the
// operand at height - n for DUPn and height - n - 1 for SWAPn.
fn stack_operand(ctx: &mut Context<impl Config>, minimum: u64) -> StackOperand {
    let (n, _) = ctx.b.apply(split, (ctx.hot().opcode(), 4));
    let distance = ctx.b.apply(zero_ext_high, (n, 10));
    let n = ctx.b.apply(zero_ext_high, (n, 5));
    let base = ctx.b.constant(5, &[minimum]);
    let required = checked_add(ctx.b, n, base);
    let required = ctx.b.apply(zero_ext_high, (required, 11));
    let (index, short) = overflowing_sub(ctx.b, ctx.hot().height(), required);
    StackOperand {
        distance,
        index,
        short,
    }
}

/// DUP1 through DUP16. Return the peek distance, underflow and overflow.
pub fn dup_operand(ctx: &mut Context<impl Config>) -> (Wire, Wire, Wire) {
    let operand = stack_operand(ctx, 1);
    (operand.distance, operand.short, full(ctx))
}

/// SWAP1 through SWAP16. Return the peek distance after popping and underflow.
pub fn swap_operand(ctx: &mut Context<impl Config>) -> (Wire, Wire) {
    let operand = stack_operand(ctx, 2);
    (operand.distance, operand.short)
}

#[opcode]
pub fn dup(mut ctx: Context) -> Handoff {
    let operand = stack_operand(&mut ctx, 1);
    let overflow = full(&mut ctx);
    if ctx.b.branch(operand.short) || ctx.b.branch(overflow) || !charge(&mut ctx, 3) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.dup_at_dispatch(operand.index);
    ctx.next()
}

#[opcode]
pub fn swap(mut ctx: Context) -> Handoff {
    let operand = stack_operand(&mut ctx, 2);
    if ctx.b.branch(operand.short) || !charge(&mut ctx, 3) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.swap_at_dispatch(operand.index);
    ctx.next()
}

#[opcode]
pub fn push(ctx: Context) -> Handoff {
    OpcodeRunner::execute_push(ctx)
}

/// Pick the width before building the byte window. A truncated PUSH still
/// advances over the entire declared payload.
pub(crate) fn push_from_bytes(mut ctx: Context<impl OpcodeRunner>) -> Handoff {
    if !begin_push(&mut ctx) {
        return ctx.exit(Outcome::Fault);
    }
    let ids: [u8; 32] = std::array::from_fn(|i| 0x60 + i as u8);
    let n = instruction(&mut ctx, &ids) - 0x5f;
    let value = ctx.push_immediate(n.into());
    ctx.push_at_current_step(value);
    let advance = ctx.b.constant(32, &[u64::from(n) + 1]);
    let pc = checked_add(ctx.b, ctx.hot().pc(), advance);
    ctx.next_at(pc)
}

pub(crate) fn begin_push(ctx: &mut Context<impl OpcodeRunner>) -> bool {
    let overflow = full(ctx);
    !ctx.b.branch(overflow) && charge(ctx, 3)
}

/// The instruction ROM binds both the opcode and the complete stack
/// value. Use one shape for every width on repeated reads.
pub(crate) fn push_decoded(mut ctx: Context<impl OpcodeRunner>, value: Wire) -> Handoff {
    // Instruction and image reads have not touched the new stack slot.
    ctx.push_at_current_step(value);
    let (size_minus_one, _) = ctx.b.apply(split, (ctx.hot().opcode(), 5));
    let size_minus_one = ctx.b.apply(zero_ext_high, (size_minus_one, 6));
    let two = ctx.b.constant(6, &[2]);
    let advance = checked_add(ctx.b, size_minus_one, two);
    let advance = ctx.b.apply(zero_ext_high, (advance, 32));
    let pc = checked_add(ctx.b, ctx.hot().pc(), advance);
    ctx.next_at(pc)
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
        &[0x30, 0x33, 0x34, 0x36, 0x38, 0x3d, 0x58, 0x59, 0x5a, 0x5f],
    ) {
        op @ (0x30 | 0x33 | 0x34) => ctx.frame_getter(op),
        0x36 => OpcodeRunner::data_size(&mut ctx, DataKind::Calldata),
        0x38 => ctx.code_size_at_dispatch(),
        0x3d => OpcodeRunner::data_size(&mut ctx, DataKind::Returndata),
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
    ctx.push_at_current_step(value);
    ctx.next()
}

#[opcode]
pub fn keccak256(ctx: Context) -> Handoff {
    stack_result(ctx, 30, |ctx, [offset], len| {
        if !ctx.try_charge_words(len, 6) {
            return None;
        }
        let range = ctx.try_memory_range(offset, len)?;
        Some(ctx.keccak256(range))
    })
}

#[opcode]
pub fn calldata_load(ctx: Context) -> Handoff {
    stack_result(ctx, 3, |ctx, [], offset| Some(ctx.load_calldata(offset)))
}

#[opcode]
pub fn copy(mut ctx: Context) -> Handoff {
    // All copy instructions share the base fee and the per-word fee.
    // The selected helper owns source bounds and memory expansion.
    let Some([dst, src, len]) = operands(&mut ctx, 3) else {
        return ctx.exit(Outcome::Fault);
    };
    if !ctx.try_charge_words(len, 3) {
        return ctx.exit(Outcome::Fault);
    }
    // The positive per-word charge proved all higher bits zero. Keep
    // the remaining excess bits for the independent 26-bit memory limit.
    let (len, _) = ctx.b.apply(split, (len, gas::PAID_LENGTH_BITS));
    let ok = match instruction(&mut ctx, &[0x37, 0x39, 0x3e, 0x5e]) {
        0x37 => ctx.copy_data(DataKind::Calldata, dst, src, len),
        0x39 => ctx.try_codecopy(dst, src, len),
        0x3e => ctx.copy_data(DataKind::Returndata, dst, src, len),
        0x5e => ctx.try_mcopy(dst, src, len),
        _ => unreachable!(),
    };
    if !ok {
        return ctx.exit(Outcome::Fault);
    }
    ctx.next()
}

#[opcode]
pub fn mload(ctx: Context) -> Handoff {
    stack_result(ctx, 3, |ctx, [], offset| ctx.try_mload(offset))
}

#[opcode]
pub fn store(mut ctx: Context) -> Handoff {
    let Some([offset, value]) = operands(&mut ctx, 3) else {
        return ctx.exit(Outcome::Fault);
    };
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
pub fn log(mut ctx: Context) -> Handoff {
    if ctx.b.branch(ctx.hot().read_only()) {
        return ctx.exit(Outcome::Fault);
    }
    let count = ctx.b.apply(split, (ctx.hot().opcode(), 3)).0;
    let n = ctx.b.apply(zero_ext_high, (count, 11));
    let two = ctx.b.constant(11, &[2]);
    let required = checked_add(ctx.b, n, two);
    let (_, short) = overflowing_sub(ctx.b, ctx.hot().height(), required);
    if ctx.b.branch(short) {
        return ctx.exit(Outcome::Fault);
    }
    let [dst, len] = ctx.pop_at_dispatch();
    let Some(range) = ctx.try_memory_range(dst, len) else {
        return ctx.exit(Outcome::Fault);
    };
    let n = (instruction(&mut ctx, &[0xa0, 0xa1, 0xa2, 0xa3, 0xa4]) - 0xa0) as usize;
    // Expansion already proved the full length fits in 26 bits.
    let bytes = ctx.b.apply(split, (len, 32)).0;
    let data = ctx.b.apply(shift_up, (bytes, 3));
    let base = ctx.b.constant(32, &[375 * (1 + n as u64)]);
    let fee = checked_add(ctx.b, data, base);
    if !ctx.try_charge(fee) {
        return ctx.exit(Outcome::Fault);
    }
    let topics: Vec<_> = (0..n).map(|_| ctx.pop_operand_at_dispatch()).collect();
    ctx.emit_log(range, &topics);
    ctx.next()
}

#[opcode]
pub fn sload(ctx: Context) -> Handoff {
    stack_result(ctx, 0, |ctx, [], index| {
        // The incoming step is fresh for both the stack and the frame owner.
        let owner = ctx.account_at_current_step();
        let warm = ctx.touch_slot(owner, index);
        let fee = gas::sload(ctx.b, warm);
        ctx.try_charge(fee)
            .then(|| ctx.get(Table::Storage.at(owner, index)))
    })
}

#[opcode]
pub fn sstore(mut ctx: Context) -> Handoff {
    if ctx.b.branch(ctx.hot().read_only()) {
        return ctx.exit(Outcome::Fault);
    }
    let sentry = gas::below_sstore_sentry(ctx.b, ctx.hot().gas());
    if ctx.b.branch(sentry) {
        return ctx.exit(Outcome::Fault);
    }
    let Some([index, new]) = operands(&mut ctx, 0) else {
        return ctx.exit(Outcome::Fault);
    };
    let owner = ctx.account_at_current_step();
    let warm = ctx.touch_slot(owner, index);
    let (original, current) = ctx.storage_values(owner, index);
    let (fee, delta) = gas::sstore(ctx.b, original, current, new, warm);
    if !ctx.try_charge(fee) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.set(Table::Storage.at(owner, index), new);
    ctx.adjust_refund(delta);
    ctx.next()
}

#[opcode]
pub fn tload(ctx: Context) -> Handoff {
    stack_result(ctx, 100, |ctx, [], key| {
        let slot = Table::Transient.at(ctx.account_at_current_step(), key);
        Some(ctx.get(slot))
    })
}

#[opcode]
pub fn tstore(mut ctx: Context) -> Handoff {
    if ctx.b.branch(ctx.hot().read_only()) {
        return ctx.exit(Outcome::Fault);
    }
    let Some([key, value]) = operands(&mut ctx, 100) else {
        return ctx.exit(Outcome::Fault);
    };
    let slot = Table::Transient.at(ctx.account_at_current_step(), key);
    ctx.set(slot, value);
    ctx.next()
}

#[opcode]
pub fn finish(mut ctx: Context) -> Handoff {
    let Some([offset, size]) = operands(&mut ctx, 0) else {
        return ctx.exit(Outcome::Fault);
    };
    let revert = ctx.b.apply(broadcast, (ctx.hot().opcode(), 3, 1));
    if ctx.b.branch(revert) {
        ctx.revert(offset, size)
    } else {
        ctx.return_bytes(offset, size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcs::dsl::build::{AffineDefinition, component};

    #[component(unconstr_inputs = [11, 11, 11])]
    fn faults(b: &mut Builder) {
        for i in 0..3 {
            let height = b.to_wtns(b.unconstr_input(i));
            below_hint(b, height, i + 1);
        }
    }

    #[test]
    fn underflow_requires_evidence_even_with_a_dishonest_hint() {
        // Force all three fault paths regardless of the hints. Only the
        // incoming heights may be assigned by the prover.
        let c = component_registry!(faults)
            .target(faults::ID)
            .preview(&(), &[true; 3])
            .unwrap();
        let heights: Vec<_> = c.witnesses().collect();
        assert_eq!(heights.len(), 3);
        for definition in c.definitions() {
            let AffineDefinition::Binary(d) = definition.as_ref() else {
                unreachable!()
            };
            let k = d.output_bits[0];
            d.extract(|args| {
                let x = args[0][0];
                vec![vec![x & ((1 << k) - 1)], vec![x >> k]]
            })
            .unwrap();
        }
        for h in 0..2048 {
            for (i, height) in heights.iter().enumerate() {
                let mut w = vec![0; c.witness.stride_words];
                for bit in 0..11 {
                    let pos = c.witness.bit_offset(height.location, bit);
                    w[pos / 64] |= ((h >> bit) & 1) << (pos % 64);
                }
                let bound = i as u64 + 1;
                let short = h < bound;
                let hint = below(U::<11>::from_words([h]), U::<32>::from_words([bound]));
                assert_eq!(hint.bit(0), short);
                assert_eq!(c.satisfies(&w), short, "height {h}, operand {}", i + 1);
            }
        }
    }
}
