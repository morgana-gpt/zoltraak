//! Predicates produce bits. Assertions constrain the row directly.
use super::{super::*, overflowing_sub};

pub fn zero(b: &mut Builder<impl Config>, bits: usize) -> AffineUN {
    b.constant_u64(bits, 0)
}

/// Constrain two same-width unsigned lanes to satisfy x < limit.
#[scoped]
pub fn assert_lt(b: &mut Builder, x: AffineUN, limit: AffineUN) {
    let (_, less) = overflowing_sub(b, x, limit);
    require(b, less);
}

/// Constrain x ≤ limit by forbidding underflow in limit - x.
pub fn assert_le(b: &mut Builder<impl Config>, x: AffineUN, limit: AffineUN) {
    super::checked_sub(b, limit, x);
}

/// Constrain a = expected by using a AND a = a on each bit.
pub fn assert_equal(b: &mut Builder<impl Config>, a: AffineUN, expected: AffineUN) {
    b.assert_and(a, a, expected);
}

/// Constrain a one-bit predicate to be true.
pub fn require(b: &mut Builder<impl Config>, flag: AffineUN) {
    let one = b.constant(1, &[1]);
    assert_equal(b, flag, one);
}

/// Only zero borrows when subtracting one from an unsigned integer.
pub fn is_zero(b: &mut Builder<impl Config>, x: AffineUN) -> AffineUN {
    let one = b.constant(1, &[1]);
    let unit = b.apply(primitives::zero_ext_high, (one, x.bits()));
    overflowing_sub(b, x, unit).1
}

/// Return the equality bit for two equally wide words.
pub fn equals(b: &mut Builder<impl Config>, x: AffineUN, y: AffineUN) -> AffineUN {
    let diff = b.apply(primitives::xor, (x, y));
    is_zero(b, diff)
}

/// Keep the low bits and constrain all discarded bits to zero.
pub fn checked_narrow(b: &mut Builder<impl Config>, x: AffineUN, bits: usize) -> AffineUN {
    if bits == x.bits() {
        b.validate(x);
        return x;
    }
    let (low, high) = b.apply(primitives::split, (x, bits));
    let clear = zero(b, high.bits());
    assert_equal(b, high, clear);
    low
}
