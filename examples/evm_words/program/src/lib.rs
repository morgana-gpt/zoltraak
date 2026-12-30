//! Direct WG1 harness for the word circuits used by the Osaka paths.
//! One shared shift decode, with no simulated runner services.
pub use evm::opcodes::arithmetic::{power, power_done};
use evm::{
    Context, Evm, HOT_WIDTHS,
    opcodes::{
        arithmetic::{BINARY, exponentiate},
        division, dup_operand, gas, swap_operand, word,
    },
};
use rcs::dsl::build::{
    custom::{keccak, mul256},
    helpers::overflowing_add,
    primitives::{join, xor, zero_ext_high},
    *,
};

#[component(unconstr_inputs = [256,256])]
pub fn words(b: &mut Builder<Evm>) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    // All three shifts use the same x. Decode once to avoid generating
    // a Cartesian product of mutually inconsistent distance ranges.
    let shift = word::Shift::decode(b, x);
    for &op in BINARY {
        let out = match op {
            0x1b..=0x1d => shift.apply(b, op, y),
            _ => word::binary(b, op, x, y),
        };
        b.unconstr_return([out]);
    }
    let iszero = word::unary(b, 0x15, x);
    let inverse = word::unary(b, 0x19, x);
    let extended = word::signextend(b, x, y);
    let (count, cost) = word::leading_zeros_and_exp_cost(b, x);
    let count = b.apply(zero_ext_high, (count, 256));
    b.unconstr_return([iszero, inverse, extended, count, cost]);
}

#[component(unconstr_inputs = [256,256,256,1,32])]
pub fn storage(b: &mut Builder<Evm>) {
    let [original, current, new, warm, left] =
        [0, 1, 2, 3, 4].map(|i| b.to_wtns(b.unconstr_input(i)));
    let sentry = gas::below_sstore_sentry(b, left);
    let read = gas::sload(b, warm);
    let (write, refund) = gas::sstore(b, original, current, new, warm);
    b.unconstr_return([sentry, read, write, refund]);
}

// Exercise the residual bound with independently supplied integers.
// These components have no multiplier and cannot certify division.
#[component(unconstr_inputs = [256,256,256,256,256])]
pub fn residual(b: &mut Builder<Evm>) {
    let [x, high, divisor, lo, hi] = [0, 1, 2, 3, 4].map(|i| b.to_wtns(b.unconstr_input(i)));
    let n = b.apply(join, (x, high));
    let r = division::checked_residual(b, n, [lo, hi], divisor);
    b.unconstr_return([r]);
}

#[component(unconstr_inputs = [256,256,256,256,256])]
pub fn sum_residual(b: &mut Builder<Evm>) {
    let [x, y, divisor, lo, hi] = [0, 1, 2, 3, 4].map(|i| b.to_wtns(b.unconstr_input(i)));
    let sum = overflowing_add(b, x, y);
    let n = b.apply(join, sum);
    let r = division::checked_residual(b, n, [lo, hi], divisor);
    b.unconstr_return([r]);
}

#[component(unconstr_inputs = [256,256,256,256,256])]
pub fn signed_parts(b: &mut Builder<Evm>) {
    let [x, y, q, lo, hi] = [0, 1, 2, 3, 4].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (n, sx) = division::magnitude(b, x);
    let (divisor, sy) = division::magnitude(b, y);
    let r = division::checked_residual(b, n, [lo, hi], divisor);
    let negative = b.apply(xor, (sx, sy));
    let signed_q = division::apply_sign(b, q, negative);
    let signed_r = division::apply_sign(b, r, sx);
    b.unconstr_return([n, divisor, signed_q, signed_r]);
}

// Use the real multi-ID acceptance and receipt, then expose only the
// operand checks. Stack mutations stay in the branching opcode bodies.
#[component(wtns_inputs = HOT_WIDTHS)]
pub fn dup_check(b: &mut Builder<Evm>) {
    let mut ctx = Context::receive(b);
    let (at, short, overflow) = dup_operand(&mut ctx);
    b.wtns_return([at, short, overflow]);
}

#[component(wtns_inputs = HOT_WIDTHS)]
pub fn swap_check(b: &mut Builder<Evm>) {
    let mut ctx = Context::receive(b);
    let (at, short) = swap_operand(&mut ctx);
    b.wtns_return([at, short]);
}

// Exercise the same fixed ports in one program with non-dense dispatch IDs.
// The public tuple binds the whole product, including the high half.
#[component(unconstr_inputs = [256,256])]
pub fn mixed(b: &mut Builder<Evm>) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (lo, hi) = b.mul256(id!(mul256), x, y);
    let state = b.apply(zero_ext_high, (hi, 1600));
    b.keccak_f(id!(keccak), state);
    b.right(&[x, y, lo, hi]);
    b.unconstr_return([lo, hi]);
}

// Exercise all nontrivial reductions together in a seven-product batch.
#[component(unconstr_inputs = [256, 256, 256])]
pub fn reductions(b: &mut Builder<Evm>) {
    let [x, y, d] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (q, r) = division::div_rem(b, x, y);
    let sq = division::signed_nonzero(b, 0x05, x, y);
    let sr = division::signed_nonzero(b, 0x07, x, y);
    let sum = division::addmod_nontrivial(b, x, y, d);
    let (lo, hi) = b.mul256(id!(mul256), x, y);
    let product = division::wide_rem(b, lo, hi, d, true);
    b.right(&[x, y, d, q, r, sq, sr, sum, product]);
    b.unconstr_return([q, r, sq, sr, sum, product]);
}

#[component(unconstr_inputs = [256, 256, 256])]
pub fn short_product(b: &mut Builder<Evm>) {
    let [x, y, d] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (lo, hi) = b.mul256(id!(mul256), x, y);
    let product = division::wide_rem(b, lo, hi, d, false);
    b.right(&[x, y, d, product]);
    b.unconstr_return([product]);
}

#[component(unconstr_inputs = [256, 256])]
pub fn powers(b: &mut Builder<Evm>) {
    let [base, exponent] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let mut hot = HOT_WIDTHS.map(|bits| b.constant(bits, &[0]));
    hot[0] = b.constant(64, &[(7 << 40) | 19]);
    let args = [hot[0], hot[1], hot[2], hot[3], base, exponent];
    let [result] = b.call_sync(id!(power_entry), &args, [256]);
    b.right(&[base, exponent, result]);
    b.unconstr_return([result]);
}

// Supply the hot context directly so the real loop can run without the
// scheduler, stack or opcode dispatch.
#[component(wtns_inputs = [64, 64, 64, 59, 256, 256])]
pub fn power_entry(b: &mut Builder<Evm>) {
    let base = b.wtns_input(4);
    let exponent = b.wtns_input(5);
    let (clz, _) = word::leading_zeros_and_exp_cost(b, exponent);
    let mut ctx = Context::receive(b);
    let value = exponentiate(&mut ctx, base, exponent, clz);
    ctx.b.wtns_return([value]);
}

pub struct Target;
impl Program for Target {
    type Config = Evm;
    type State = ();
    type Inputs = [u64; 8];
    fn build() -> BuiltProgram {
        component_registry!(
            words,
            storage,
            residual,
            sum_residual,
            signed_parts,
            dup_check = 0x80..=0x8f,
            swap_check = 0x90..=0x9f,
            mixed = 300,
            keccak = 301,
            mul256 = 302,
            reductions = 303,
            short_product = 304,
            powers = 305,
            power_entry = 306,
            power = 307,
            power_done = 308
        )
        .target(words::ID)
        .build(&Evm)
        .unwrap()
    }
    fn inputs() -> Self::Inputs {
        [7, 0, 0, 0, 0x80, 0, 0, 1 << 63]
    }
}
