//! EIP-7823 bounds all three lengths before any address or fee arithmetic.
//! EIP-7883 uses only the first min(32, exponent length) bytes for pricing.
use super::*;
use crate::opcodes::word::leading_zeros_and_exp_cost;

#[scoped]
pub(super) fn valid_lengths(b: &mut Builder, lengths: [Bits<256>; 3]) -> Bits<1> {
    let bound = b.literal(1025);
    let [base, exponent, modulus] = lengths.map(|x| x.overflowing_sub(b, bound).1);
    base.and(b, exponent).and(b, modulus)
}

pub(super) fn head_size(b: &mut Builder<impl Config>, exp: Bits<11>) -> Bits<11> {
    let cap = b.literal(32);
    exp.unsigned_min(b, cap)
}

#[scoped]
pub(super) fn cost(
    b: &mut Builder,
    base: Bits<11>,
    exp: Bits<11>,
    modulus: Bits<11>,
    head: Bits<256>,
) -> Bits<32> {
    let size = base.unsigned_max(b, modulus);
    let seven = b.literal(7);
    let rounded = size.checked_add(b, seven);
    let (_, words) = rounded.split::<3, 8>(b);
    let square = words.full_mul::<16>(b, words);
    // ceil(size / 8) <= 128, so twice its square fits 16 bits.
    let complexity = square.shift_up(b, 1);
    let boundary = b.literal(33);
    let (_, small) = size.overflowing_sub(b, boundary);
    let minimum = b.literal(16);
    let complexity = small.select(b, minimum, complexity);

    let (clz, _) = leading_zeros_and_exp_cost(b, head.untyped());
    let (zeros, empty) = b.typed::<9>(clz).split::<8, 1>(b);
    let top = zeros.not(b);
    let none = b.literal(0);
    let bits = empty.select(b, none, top);
    let first = head_size(b, exp);
    let rest = exp.checked_sub(b, first);
    let extra = rest.pad_low::<15>(b);
    let bits = bits.zero_extend(b);
    let count = extra.checked_add(b, bits);
    let one = b.literal(1);
    let count = one.unsigned_max(b, count);
    let count = count.zero_extend(b);
    let fee = complexity.full_mul(b, count);
    let floor = b.literal(500);
    fee.unsigned_max(b, floor)
}
