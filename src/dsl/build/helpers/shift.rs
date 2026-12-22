//! Variable shifts and rotations. Only the result is needed for discovery.
use super::super::{primitives::*, *};

// Saturate before narrowing to usize. A high nonzero limb always exceeds N.
fn distance(words: &[u64], n: usize) -> usize {
    if words[1..].iter().any(|&w| w != 0) {
        n
    } else {
        words[0].min(n as u64) as usize
    }
}

fn residue(words: &[u64], n: usize) -> usize {
    if n.is_power_of_two() {
        return words[0] as usize & (n - 1);
    }
    words
        .iter()
        .rev()
        .fold(0u128, |r, &w| ((r << 64) | w as u128) % n as u128) as usize
}

#[doc(hidden)]
#[advice(pure)]
pub fn left<const N: usize, const M: usize>(x: U<N>, y: U<M>) -> U<N> {
    x << distance(y.words().as_ref(), N)
}

#[doc(hidden)]
#[advice(pure)]
pub fn right<const N: usize, const M: usize>(x: U<N>, y: U<M>) -> U<N> {
    x >> distance(y.words().as_ref(), N)
}

#[doc(hidden)]
#[advice(pure)]
pub fn rol<const N: usize, const M: usize>(x: U<N>, y: U<M>) -> U<N> {
    let k = residue(y.words().as_ref(), N);
    (x << k) ^ (x >> (N - k))
}

#[doc(hidden)]
#[advice(pure)]
pub fn ror<const N: usize, const M: usize>(x: U<N>, y: U<M>) -> U<N> {
    let k = residue(y.words().as_ref(), N);
    (x >> k) ^ (x << (N - k))
}

/// Low-to-high inclusive OR. Once a set bit appears, all higher bits are one.
#[doc(hidden)]
#[advice(pure)]
pub fn prefix<const M: usize>(high: U<M>) -> U<M> {
    let zero = U::<1>::from_words([0]).extend::<M>();
    high | (zero - high)
}

#[doc(hidden)]
#[affine]
pub fn broadcast<const M: usize, const N: usize>(count: U<M>, #[constant] bit: usize) -> U<N> {
    let zero = U::<1>::from_words([0]).extend::<N>();
    if count.bit(bit) { !zero } else { zero }
}

// Shift counts with any excess bit set must produce zero. Prove the prefix
// with one packed row instead of shifting the value once per excess bit.
fn allowed<C: Config>(b: &mut Builder<C>, high: AffineUN, n: usize) -> AffineUN {
    let p = if high.bits() == 1 {
        high
    } else {
        let [v] = prefix::apply(b, [high]);
        let p = b.to_wtns(v);
        let prev = b.apply(shift_up, (p, 1));
        let a = b.apply(not, high);
        let d = b.apply(not, prev);
        let c = b.apply(not, p);
        b.assert_and(a, d, c);
        p
    };
    let excess = b.apply(broadcast, (p, p.bits() - 1, n));
    b.apply(not, excess)
}

#[doc(hidden)]
#[affine]
pub fn stage_delta<const N: usize>(
    x: U<N>,
    #[constant] k: usize,
    #[constant] right: bool,
    #[constant] rotate: bool,
) -> U<N> {
    let shifted = if right { x >> k } else { x << k };
    let wrap = if !rotate {
        return shifted ^ x;
    } else if right {
        x << (N - k)
    } else {
        x >> (N - k)
    };
    shifted ^ wrap ^ x
}

// At each stage, out = x XOR (selector AND (x XOR shifted)).
// The last stage checks the advised output directly, saving one witness.
fn barrel<C: Config>(
    b: &mut Builder<C>,
    mut x: AffineUN,
    count: AffineUN,
    result: AffineUN,
    right: bool,
    rotate: bool,
) {
    let n = x.bits();
    let mut k = 1;
    for i in 0..count.bits() {
        let select = b.apply(broadcast, (count, i, n));
        let delta = b.apply(stage_delta, (x, k, right, rotate));
        if i + 1 == count.bits() {
            let expected = b.apply(xor, (x, result));
            b.assert_and(select, delta, expected);
        } else {
            let change = b.and(select, delta);
            x = b.apply(xor, (x, change));
        }
        k = if rotate { (k * 2) % n } else { k * 2 };
    }
}

#[derive(Clone, Copy)]
enum Op {
    Left,
    Right,
    RotateLeft,
    RotateRight,
}

#[scoped]
fn variable<C: Config>(b: &mut Builder<C>, mut x: AffineUN, count: AffineUN, op: Op) -> AffineUN {
    b.validate(x);
    b.validate(count);
    let rotate = matches!(op, Op::RotateLeft | Op::RotateRight);
    let right = matches!(op, Op::Right | Op::RotateRight);
    let n = x.bits();
    if rotate && n == 1 {
        return x;
    }
    let [v] = match op {
        Op::Left => left::apply(b, [x, count]),
        Op::Right => right::apply(b, [x, count]),
        Op::RotateLeft => rol::apply(b, [x, count]),
        Op::RotateRight => ror::apply(b, [x, count]),
    };
    let result = b.to_wtns(v);
    let bits = n.next_power_of_two().ilog2() as usize;
    if bits == 0 {
        let enable = allowed(b, count, n);
        b.assert_and(x, enable, result);
        return result;
    }
    let low = if count.bits() > bits && (!rotate || n.is_power_of_two()) {
        let (lo, hi) = b.apply(split, (count, bits));
        if !rotate {
            let enable = allowed(b, hi, n);
            x = b.and(x, enable);
        }
        lo
    } else {
        count
    };

    if !rotate && n == 64 && low.bits() == 6 && C::FIELD_BITS == 128 {
        let amount = b.apply(zero_ext_high, (low, 64));
        let (input, output) = if right {
            (b.apply(reverse, x), b.apply(reverse, result))
        } else {
            (x, result)
        };
        assert_left64(b, input, amount, output);
    } else {
        barrel(b, x, low, result, right, rotate);
    }
    result
}

/// Logical left shift. A count at least as large as the width returns zero.
pub fn shl<C: Config>(b: &mut Builder<C>, x: AffineUN, count: AffineUN) -> AffineUN {
    variable(b, x, count, Op::Left)
}

/// Logical right shift with zero fill, including oversized counts.
pub fn shr<C: Config>(b: &mut Builder<C>, x: AffineUN, count: AffineUN) -> AffineUN {
    variable(b, x, count, Op::Right)
}

/// Rotate by the unsigned count modulo the logical width.
pub fn rotate_left<C: Config>(b: &mut Builder<C>, x: AffineUN, count: AffineUN) -> AffineUN {
    variable(b, x, count, Op::RotateLeft)
}

/// Rotate by the unsigned count modulo the logical width.
pub fn rotate_right<C: Config>(b: &mut Builder<C>, x: AffineUN, count: AffineUN) -> AffineUN {
    variable(b, x, count, Op::RotateRight)
}

#[doc(hidden)]
#[affine]
pub fn reverse(x: u64) -> u64 {
    x.reverse_bits()
}

#[doc(hidden)]
#[advice(pure)]
#[inline(always)]
pub fn lshift(value: u64, shift: u64) -> u64 {
    assert!(shift < 64);
    value << shift
}

#[doc(hidden)]
#[advice(pure)]
pub fn mask(shift: u64) -> u64 {
    assert!(shift < 64);
    (1u64 << shift) - 1
}

#[doc(hidden)]
#[affine]
pub fn keep(value: u64) -> u64 {
    !value.reverse_bits()
}

#[doc(hidden)]
#[scoped]
fn mask_step(b: &mut Builder, remaining: AffineUN, shift: AffineUN, width: usize) -> AffineUN {
    let (lo, hi) = b.apply(split, (remaining, width));
    let bit = b.apply(broadcast, (shift, width.ilog2() as usize, width));
    let zero = b.constant(width, &[0]);
    let not_lo = b.apply(not, lo);
    let not_bit = b.apply(not, bit);
    b.assert_and(bit, not_lo, zero);
    b.assert_and(not_bit, hi, zero);
    let halves = b.apply(xor, (lo, hi));
    b.apply(xor, (halves, bit))
}

/// Specialization for two 64-bit words with a required count below 64.
/// Discovery rejects invalid counts and the relation independently checks them.
pub fn checked_shl64<C: Config>(b: &mut Builder<C>, value: AffineUN, shift: AffineUN) -> AffineUN {
    let [v] = lshift::apply(b, [value, shift]);
    let result = b.to_wtns(v);
    let high = b.constant(64, &[!63]);
    let zero = b.constant(64, &[0]);
    b.assert_and(shift, high, zero);
    assert_left64(b, value, shift, result);
    result
}

fn assert_left64<C: Config>(
    b: &mut Builder<C>,
    value: AffineUN,
    shift: AffineUN,
    result: AffineUN,
) {
    let [mask] = mask::apply(b, [shift]);

    // Each shift bit fixes one half of the mask. Recurse on the other half.
    let mask = b.to_wtns(mask);
    let mut remaining = mask;
    for i in (0..6).rev() {
        remaining = mask_step(b, remaining, shift, 1usize << i);
    }
    let zero = b.constant(1, &[0]);
    b.assert_and(remaining, remaining, zero);

    // In the polynomial basis, 1 + (1 + X) * mask = X^shift.
    // Clear overflow before multiplication to stay in the low 64 bits.
    let retain = b.apply(keep, mask);
    let cleared = b.and(value, retain);
    let factor = super::gf64::mul_add_const(b, mask, 3, 1);
    super::gf64::assert_mul(b, cleared, factor, result);
}
