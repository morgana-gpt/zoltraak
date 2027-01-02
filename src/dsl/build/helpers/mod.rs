//! Integer operations built from ordinary advice, affine maps and Boolean rows.
use super::{
    primitives::{not, xor, zero_ext_high},
    *,
};

mod compare;
pub use compare::{
    assert_equal, assert_le, assert_lt, checked_narrow, equals, is_zero, require, zero,
};

/// Concatenate a nonempty sequence, placing the first lane at the low end.
pub fn join_words(b: &mut Builder<impl Config>, words: &[AffineUN]) -> AffineUN {
    let word = words
        .iter()
        .copied()
        .reduce(|a, d| b.apply(primitives::join, (a, d)))
        .expect("cannot join an empty sequence");
    b.validate(word);
    word
}

/// Bitwise majority, using one product per bit.
#[scoped]
pub fn majority(b: &mut Builder, x: AffineUN, y: AffineUN, z: AffineUN) -> AffineUN {
    let a = b.apply(xor, (x, z));
    let d = b.apply(xor, (y, z));
    let product = b.and(a, d);
    b.apply(xor, (product, z))
}

/// Constrain an existing majority result without allocating a product.
#[scoped]
pub fn assert_majority(b: &mut Builder, x: AffineUN, y: AffineUN, z: AffineUN, result: AffineUN) {
    let a = b.apply(xor, (x, z));
    let d = b.apply(xor, (y, z));
    let c = b.apply(xor, (result, z));
    b.assert_and(a, d, c);
}

// Public for direct calls from the generated crates.
#[doc(hidden)]
#[advice(pure)]
#[inline(always)]
pub fn carries<const N: usize>(x: U<N>, y: U<N>, cin: U<1>) -> U<N> {
    let mut out = x.words();
    let mut carry = cin.bit(0);
    for (a, &b) in out.as_mut().iter_mut().zip(y.words().as_ref()) {
        let (sum, next) = a.carrying_add(b, carry);
        // XOR cancels the operands, leaving each bit's incoming carry.
        // Shift before truncating the last partial limb to retain its carry.
        *a = ((sum ^ *a ^ b) >> 1) | ((next as u64) << 63);
        carry = next;
    }
    U::from_words(out)
}

#[doc(hidden)]
#[advice(pure)]
pub fn lower_carries<const N: usize>(x: U<N>, y: U<N>, cin: U<1>) -> U<{ N - 1 }> {
    carries(x, y, cin).low()
}

#[doc(hidden)]
#[affine]
pub fn carry_terms<const N: usize>(
    x: U<N>,
    y: U<N>,
    cin: U<1>,
    outgoing: U<N>,
) -> (U<N>, U<N>, U<1>) {
    let incoming = (outgoing << 1) ^ cin.extend::<N>();
    (incoming, x ^ y ^ incoming, outgoing.high::<1>())
}

#[scoped]
fn add(
    b: &mut Builder,
    x: AffineUN,
    y: AffineUN,
    cin: AffineUN,
    checked: bool,
) -> (AffineUN, AffineUN) {
    b.equal(x, y);
    b.validate(cin);
    assert_eq!(cin.bits(), 1, "carry or borrow must be one bit");
    let outgoing = if !checked {
        let [v] = carries::apply(b, [x, y, cin]);
        b.to_wtns(v)
    } else if x.bits() == 1 {
        b.constant(1, &[0])
    } else {
        // No free high witness bit. Overflow makes the final equation fail.
        let [v] = lower_carries::apply(b, [x, y, cin]);
        let low = b.to_wtns(v);
        b.apply(zero_ext_high, (low, x.bits()))
    };
    let (incoming, sum, cout) = b.apply(carry_terms, (x, y, cin, outgoing));
    assert_majority(b, x, y, incoming, outgoing);
    (sum, cout)
}

/// Returns the low N bits of x + y + cin and the outgoing carry.
pub fn carrying_add<C: Config>(
    b: &mut Builder<C>,
    x: AffineUN,
    y: AffineUN,
    cin: AffineUN,
) -> (AffineUN, AffineUN) {
    add(b, x, y, cin, false)
}

/// Returns the low N bits of x + y and the outgoing carry.
pub fn overflowing_add<C: Config>(
    b: &mut Builder<C>,
    x: AffineUN,
    y: AffineUN,
) -> (AffineUN, AffineUN) {
    let zero = b.constant(1, &[0]);
    carrying_add(b, x, y, zero)
}

/// Addition modulo 2^N.
pub fn wrapping_add<C: Config>(b: &mut Builder<C>, x: AffineUN, y: AffineUN) -> AffineUN {
    overflowing_add(b, x, y).0
}

/// Addition with a constraint forbidding unsigned overflow.
pub fn checked_add<C: Config>(b: &mut Builder<C>, x: AffineUN, y: AffineUN) -> AffineUN {
    let zero = b.constant(1, &[0]);
    add(b, x, y, zero, true).0
}

/// Constrain x + 1 to fit in the original width.
pub fn checked_increment(b: &mut Builder<impl Config>, x: AffineUN) -> AffineUN {
    let one = b.constant_u64(x.bits(), 1);
    checked_add(b, x, one)
}

/// Returns the low N bits of x - y - bin and the outgoing borrow.
pub fn borrowing_sub<C: Config>(
    b: &mut Builder<C>,
    x: AffineUN,
    y: AffineUN,
    bin: AffineUN,
) -> (AffineUN, AffineUN) {
    // x - y - bin = !(!x + y + bin) in N bits.
    let inverse = b.apply(not, x);
    let (sum, borrow) = carrying_add(b, inverse, y, bin);
    (b.apply(not, sum), borrow)
}

/// Returns the low N bits of x - y and the outgoing borrow.
pub fn overflowing_sub<C: Config>(
    b: &mut Builder<C>,
    x: AffineUN,
    y: AffineUN,
) -> (AffineUN, AffineUN) {
    let zero = b.constant(1, &[0]);
    borrowing_sub(b, x, y, zero)
}

/// Subtraction modulo 2^N.
pub fn wrapping_sub<C: Config>(b: &mut Builder<C>, x: AffineUN, y: AffineUN) -> AffineUN {
    overflowing_sub(b, x, y).0
}

/// Subtraction with a constraint forbidding unsigned underflow.
pub fn checked_sub<C: Config>(b: &mut Builder<C>, x: AffineUN, y: AffineUN) -> AffineUN {
    let inverse = b.apply(not, x);
    let sum = checked_add(b, inverse, y);
    b.apply(not, sum)
}

#[doc(hidden)]
#[affine]
pub fn broadcast<const M: usize, const N: usize>(count: U<M>, #[constant] bit: usize) -> U<N> {
    let zero = U::<1>::from_words([0]).extend::<N>();
    if count.bit(bit) { !zero } else { zero }
}

mod select;
pub(super) use select::select_tuple;
pub use select::{conditional_swap, select};

pub mod shift;
pub use shift::{checked_shl64, rotate_left, rotate_right, shl, shr};

pub mod gf64;
pub mod multiply;
pub use multiply::{assert_mul, mul};
