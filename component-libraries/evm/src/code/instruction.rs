//! Instruction ROM for transaction runners. The host decodes at seal time.
//! In the proof only executed PCs need a row. A first read authenticates
//! against the sealed image. Each later read preserves the entire row and
//! strictly advances its clock. Thus even if hints choose to restart a
//! chain, every read traces back to the same immutable bytes.
//!
//! The two channel tags separate single-byte instructions (including
//! PUSH0) from PUSH1..32 and their padded big-endian stack values. Only
//! the former can certify a JUMPDEST. Raw byte reads still serve CODECOPY.
use super::*;
use crate::{EvmState, Handoff, OpcodeRunner, Outcome, opcodes};
use rcs::dsl::build::{
    SpawnExt, U, Val, advice,
    helpers::{assert_equal, is_zero, require, zero},
};

#[advice(ordered)]
pub fn kind<S: EvmState>(s: &mut S, image: u32, pc: u32) -> (U<1>, U<1>, U<1>) {
    let (byte, end) = s.evm().images.probe_instruction(image, pc);
    let wide = (0x60..=0x7f).contains(&byte);
    (
        U::from_words([u64::from(wide)]),
        U::from_words([u64::from(end)]),
        U::from_words([u64::from(byte == 0x5b)]),
    )
}

#[advice(ordered)]
pub fn touch<S: EvmState>(s: &mut S, image: u32, pc: u32, time: u64) -> (U<1>, U<1>, u32, u32, u8) {
    let (prev, byte) = s.evm().images.touch_instruction(image, pc, time);
    (
        U::from_words([u64::from(prev != 0)]),
        U::from_words([u64::from((prev >> 32) == (time >> 32))]),
        prev as u32,
        (prev >> 32) as u32,
        byte,
    )
}

#[advice(ordered)]
pub fn payload<S: EvmState>(s: &mut S, image: u32, pc: u32) -> U<256> {
    U::from_words(s.evm().images.immediate(image, pc))
}

#[advice(ordered)]
pub fn valid_jump<S: EvmState>(s: &mut S, image: u32, dst: U<256>) -> U<1> {
    let [low, a, b, c] = dst.words();
    let valid = (a | b | c) == 0
        && low <= u64::from(u32::MAX)
        && s.evm().images.probe_jump(image, low as u32);
    U::from_words([u64::from(valid)])
}

// A successful lookup of a nonzero slot already binds a physical word
// of this image. Its last word has canonical zero padding. A synthetic
// STOP beyond the physical words takes a separate length-checked path.
fn physical(ctx: &mut Context<impl Config>, image: Wire, pc: Wire) -> (Wire, Wire, Wire, Wire) {
    let (lane, index) = ctx.b.apply(split, (width(pc, 32), 5));
    let index = ctx.b.apply(zero_ext_high, (index, 28));
    let next = bump(ctx.b, index);
    let slot = ctx.b.apply(zero_ext_high, (next, 32));
    let (word, jumps) = history::get(ctx, image, slot);
    (lane, word, jumps, next)
}

// The sealed bitmap already certifies both the opcode and the instruction
// boundary. Every introduction of a short 0x5b row must check that bit.
fn certify_dest(ctx: &mut Context<impl Config>, image: Wire, pc: Wire) {
    let (lane, _, jumps, _) = physical(ctx, image, pc);
    let flag = bytes::read::lane_at(ctx.b, lane, jumps);
    require(ctx.b, flag);
}

fn read_short(ctx: &mut Context<impl Config>, image: Wire, pc: Wire) -> Wire {
    let (lane, word, _, _) = physical(ctx, image, pc);
    let byte = bytes::read::align(ctx.b, word, lane, 1);
    let (_, prefix) = ctx.b.apply(split, (byte, 5));
    let wide = ctx.b.constant(3, &[3]);
    let diff = ctx.b.apply(xor, (prefix, wide));
    let push = is_zero(ctx.b, diff);
    let clear = zero(ctx.b, 1);
    assert_equal(ctx.b, push, clear);

    let dest = ctx.b.constant(8, &[0x5b]);
    let diff = ctx.b.apply(xor, (byte, dest));
    let is_dest = is_zero(ctx.b, diff);
    assert_equal(ctx.b, is_dest, clear);
    byte
}

// Select a window by hint, then bind its entire opcode. At most 32
// trailing bytes can come from the second physical word. Missing bytes
// at the end of an image are zero, even for a truncated PUSH32.
fn read_push(ctx: &mut Context<impl Config>, image: Wire, pc: Wire, hint: Val) -> (Wire, Wire) {
    let hint = ctx.b.to_wtns(hint);
    let mut n = 1;
    for bit in 0..5 {
        let flag = ctx.b.apply(broadcast, (hint, bit, 1));
        if ctx.b.decide(flag) {
            n += 1 << bit;
        }
    }
    let (lane, word, _, next) = physical(ctx, image, pc);
    let crosses = n == 32 || {
        let width = ctx.b.constant(5, &[n as u64]);
        let (_, carry) = overflowing_add(ctx.b, lane, width);
        ctx.b.branch(carry)
    };
    let raw = if crosses {
        let len = ctx.code_len(image);
        let next = CodeWord::read(ctx, image, len, next);
        let prefix = if n == 32 {
            next.word
        } else {
            ctx.b.apply(split, (next.word, 8 * n)).0
        };
        let prefix = next.gate(ctx.b, prefix);
        ctx.b.apply(join, (word, prefix))
    } else {
        word
    };
    let window = bytes::read::align(ctx.b, raw, lane, n + 1);
    let (byte, data) = ctx.b.apply(split, (window, 8));
    let opcode = ctx.b.constant(8, &[0x5f + n as u64]);
    assert_equal(ctx.b, byte, opcode);
    let big = ctx.b.apply(zero_ext_low, (data, 256));
    (opcode, ctx.b.apply(bytes::swap_bytes, big))
}

// Each incoming row carries its full 64-bit time. Reuse the current upper
// half and prove a strict increase in the lower half, or prove the upper
// half increased. Both cases need just one 32-bit comparison.
fn predecessor(b: &mut Builder<impl Config>, time: Wire, same: Val, lo: Val, hi: Val) -> Wire {
    let (low, high) = b.apply(split, (time, 32));
    let lo = b.to_wtns(lo);
    let hi = if b.decide(same) {
        before(b, lo, low);
        high
    } else {
        let hi = b.to_wtns(hi);
        before(b, hi, high);
        hi
    };
    b.apply(join, (lo, hi))
}

pub(crate) fn fetch(mut ctx: Context<impl OpcodeRunner>) {
    let image = ctx.hot.code;
    let pc = ctx.hot.pc;
    // Each incoming dispatch already advanced the clock.
    let time = ctx.hot.clock.full(ctx.b);
    let [wide, end, dest] = kind::apply(ctx.b, [image, pc]);
    if ctx.b.decide(wide) {
        // A failing PUSH only needs its opcode class. Do not build a
        // payload or advance the instruction history on that path.
        if !opcodes::begin_push(&mut ctx) {
            let byte = ctx.code_byte(image, pc);
            let (_, prefix) = ctx.b.apply(split, (byte, 5));
            let push = ctx.b.constant(3, &[3]);
            assert_equal(ctx.b, prefix, push);
            let _ = ctx.exit(Outcome::Fault);
            return;
        }
        let [hit, same, lo, hi, op] = touch::apply(ctx.b, [image, pc, time]);
        let (byte, value) = if ctx.b.decide(hit) {
            let prev = predecessor(ctx.b, time, same, lo, hi);
            let byte = ctx.b.to_wtns(op);
            let [data] = payload::apply(ctx.b, [image, pc]);
            let value = ctx.b.to_wtns(data);
            Channel::Immediate.receive(ctx.b, &[image, pc, prev, byte, value]);
            (byte, value)
        } else {
            read_push(&mut ctx, image, pc, op)
        };
        Channel::Immediate.send(ctx.b, &[image, pc, time, byte, value]);
        ctx.set_instruction(pc, byte);
        let _ = opcodes::push_decoded(ctx, value);
    } else {
        let [hit, same, lo, hi, op] = touch::apply(ctx.b, [image, pc, time]);
        let byte = if ctx.b.decide(hit) {
            let prev = predecessor(ctx.b, time, same, lo, hi);
            let byte = ctx.b.to_wtns(op);
            Channel::Instruction.receive(ctx.b, &[image, pc, prev, byte]);
            byte
        } else if ctx.b.decide(end) {
            let len = ctx.code_len(image);
            at_most(ctx.b, len, pc);
            zero(ctx.b, 8)
        } else if ctx.b.decide(dest) {
            certify_dest(&mut ctx, image, pc);
            ctx.b.constant(8, &[0x5b])
        } else {
            read_short(&mut ctx, image, pc)
        };
        Channel::Instruction.send(ctx.b, &[image, pc, time, byte]);
        ctx.set_instruction(pc, byte);
        ctx.dispatch_opcode();
    }
}

pub(crate) fn taken_jump(mut ctx: Context<impl OpcodeRunner>, dst: Wire) -> Handoff {
    let image = ctx.hot.code;
    let [valid] = valid_jump::apply(ctx.b, [image, dst]);
    if !ctx.b.decide(valid) {
        let (_, ok) = ctx.jump_target(dst);
        let clear = zero(ctx.b, 1);
        assert_equal(ctx.b, ok, clear);
        return ctx.exit(Outcome::Fault);
    }

    let (pc, high) = ctx.b.apply(split, (dst, 32));
    let clear = zero(ctx.b, 224);
    assert_equal(ctx.b, high, clear);
    let time = ctx.hot.clock.full(ctx.b);
    let [hit, same, lo, hi, _] = touch::apply(ctx.b, [image, pc, time]);
    let dest = ctx.b.constant(8, &[0x5b]);
    if ctx.b.decide(hit) {
        let prev = predecessor(ctx.b, time, same, lo, hi);
        Channel::Instruction.receive(ctx.b, &[image, pc, prev, dest]);
    } else {
        certify_dest(&mut ctx, image, pc);
    }
    Channel::Instruction.send(ctx.b, &[image, pc, time, dest]);
    ctx.set_instruction(pc, dest);
    opcodes::run_jumpdest(ctx)
}

// Endpoints only consume rows. There is no obligation to visit unused PCs.
#[advice(ordered)]
pub fn finish<S: EvmState + SpawnExt<64>>(s: &mut S, short: U<64>, push: U<64>) {
    let mut images = std::mem::take(&mut s.evm().images);
    images.drain_instructions(|id, pc, time, op, data| {
        let mut row = [0; 8];
        row[..4].copy_from_slice(&[id.into(), pc.into(), time, op.into()]);
        if let Some(words) = data {
            row[4..].copy_from_slice(&words);
            s.spawn(push, &row);
        } else {
            s.spawn(short, &row[..4]);
        }
    });
    s.evm().images = images;
}

pub(crate) fn close(b: &mut Builder<impl CallConvention>) {
    finish::apply(b, [id!(close_short), id!(close_push)]);
}

#[component(unconstr_inputs = [32,32,64,8])]
pub fn close_short<C: Config>(b: &mut Builder<C>) {
    let row: [Wire; 4] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    Channel::Instruction.receive(b, &row);
}

#[component(unconstr_inputs = [32,32,64,8,256])]
pub fn close_push<C: Config>(b: &mut Builder<C>) {
    let row: [Wire; 5] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    Channel::Immediate.receive(b, &row);
}
