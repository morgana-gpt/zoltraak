//! EIP-7823 bounds all three lengths before any address or fee arithmetic.
//! EIP-7883 uses only the first min(32, exponent length) bytes for pricing.
use super::*;
use crate::opcodes::word::leading_zeros_and_exp_cost;

#[scoped]
pub(super) fn valid_lengths(b: &mut Builder, base: Wire, exp: Wire, modulus: Wire) -> Wire {
    let bound = b.constant(256, &[1025, 0, 0, 0]);
    let [a, e, m] = [base, exp, modulus].map(|x| overflowing_sub(b, x, bound).1);
    let ae = b.and(a, e);
    b.and(ae, m)
}

fn max(b: &mut Builder<impl Config>, x: Wire, y: Wire) -> Wire {
    let less = overflowing_sub(b, x, y).1;
    select(b, less, y, x)
}

pub(super) fn head_size(b: &mut Builder<impl Config>, exp: Wire) -> Wire {
    let cap = b.constant(11, &[32]);
    let short = overflowing_sub(b, exp, cap).1;
    select(b, short, exp, cap)
}

#[scoped]
pub(super) fn cost(b: &mut Builder, base: Wire, exp: Wire, modulus: Wire, head: Wire) -> Wire {
    let size = max(b, base, modulus);
    let seven = b.constant(11, &[7]);
    let rounded = checked_add(b, size, seven);
    let words = b.apply(split, (rounded, 3)).1;
    let square = mul(b, words, words);
    // ceil(size / 8) <= 128, so twice its square fits 16 bits.
    let complexity = b.apply(shift_up, (square, 1));
    let boundary = b.constant(11, &[33]);
    let small = overflowing_sub(b, size, boundary).1;
    let minimum = b.constant(16, &[16]);
    let complexity = select(b, small, minimum, complexity);

    let (clz, _) = leading_zeros_and_exp_cost(b, head);
    let (zeros, empty) = b.apply(split, (clz, 8));
    let top = b.apply(not, zeros);
    let none = zero(b, 8);
    let bits = select(b, empty, none, top);
    let first = head_size(b, exp);
    let rest = checked_sub(b, exp, first);
    let extra = b.apply(zero_ext_low, (rest, 15));
    let bits = b.apply(zero_ext_high, (bits, 15));
    let count = checked_add(b, extra, bits);
    let one = b.constant(15, &[1]);
    let count = max(b, one, count);
    let count = b.apply(zero_ext_high, (count, 16));
    let fee = mul(b, complexity, count);
    let floor = b.constant(32, &[500]);
    max(b, fee, floor)
}
