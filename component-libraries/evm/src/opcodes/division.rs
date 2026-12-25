//! Opcode arithmetic around the 256 × 256 multiplication constraint.
use crate::{
    Wire,
    channels::{equal, require, width, zero},
};
use rcs::dsl::build::{
    Builder, Config, U, advice,
    custom::mul256,
    helpers::{broadcast, carrying_add, checked_sub, overflowing_add, overflowing_sub},
    id,
    primitives::{join, split, xor},
    scoped,
};
use ruint::aliases::{U256, U512};

/// Look ahead for a zero result before calling the multiplier. DIV and SDIV
/// can take this path for divisor zero. Remainders are also zero modulo one.
/// In particular, ADDMOD by one could otherwise need a 257-bit quotient.
/// On the other path checked_residual excludes zero independently.
pub fn zero_result(b: &mut Builder<impl Config>, opcode: u8, divisor: Wire) -> bool {
    let bound = match opcode {
        0x04 | 0x05 => 1,
        0x06..=0x09 => 2,
        _ => unreachable!("expected a division or remainder opcode"),
    };
    super::below_hint(b, width(divisor, 256), bound)
}

// Prove that discarded bits vanish. This is also needed when a claimed
// multiple exceeds a one-word dividend by an entire multiple of 2^256.
fn narrow(b: &mut Builder<impl Config>, x: Wire, bits: usize) -> Wire {
    if x.bits() == bits {
        return x;
    }
    let (low, high) = b.apply(split, (x, bits));
    let clear = zero(b, high.bits());
    equal(b, high, clear);
    low
}

/// Prove 0 ≤ dividend − multiple < divisor. The caller must separately
/// constrain multiple = quotient × divisor with the custom multiplication
/// port, low word first. This check alone does not prove divisibility.
///
/// For a 512-bit input reduce the high word first, then concatenate the
/// low word with that residue. Each quotient then fits a single word.
/// A zero divisor cannot satisfy the strict bound and needs its own path.
#[scoped]
pub fn checked_residual(
    b: &mut Builder,
    dividend: Wire,
    multiple: [Wire; 2],
    divisor: Wire,
) -> Wire {
    assert!(matches!(dividend.bits(), 256 | 257 | 512));
    let [lo, hi] = multiple.map(|x| width(x, 256));
    let full = b.apply(join, (lo, hi));
    let product = narrow(b, full, dividend.bits());
    let difference = checked_sub(b, dividend, product);
    let residue = narrow(b, difference, 256);
    let (_, below) = overflowing_sub(b, residue, width(divisor, 256));
    require(b, below);
    residue
}

/// Apply two's-complement negation modulo 2^256. SDIV uses the XOR of
/// operand signs, SMOD uses the dividend sign. Negating the signed minimum
/// leaves its bit pattern unchanged, as required for division by −1.
#[scoped]
pub fn apply_sign(b: &mut Builder, x: Wire, negative: Wire) -> Wire {
    let mask = b.apply(broadcast, (width(negative, 1), 0, 256));
    let flipped = b.apply(xor, (width(x, 256), mask));
    let clear = zero(b, 256);
    carrying_add(b, flipped, clear, negative).0
}

/// Unsigned magnitude and sign bit of a two's-complement stack word.
pub fn magnitude(b: &mut Builder<impl Config>, x: Wire) -> (Wire, Wire) {
    let sign = b.apply(broadcast, (width(x, 256), 255, 1));
    (apply_sign(b, x, sign), sign)
}

#[doc(hidden)]
#[advice(pure)]
pub fn quotient<const N: usize>(n: U<N>, d: U<256>) -> U<256> {
    let q = U512::from_limbs_slice(n.words().as_ref()) / U512::from_limbs_slice(&d.words());
    U::<256>::from_words(U256::from_limbs_slice(q.as_limbs()).into_limbs())
}

/// For d > 0 and n < d × 2^256. The quotient is advice. Both halves
/// of q × d enter the residual check, including for one-word dividends.
#[scoped]
pub fn div_rem(b: &mut Builder, n: Wire, d: Wire) -> (Wire, Wire) {
    let [q] = quotient::apply(b, [n, d]);
    let q = b.to_wtns(q);
    let (lo, hi) = b.mul256(id!(mul256), q, d);
    (q, checked_residual(b, n, [lo, hi], d))
}

pub fn signed_nonzero(b: &mut Builder<impl Config>, op: u8, x: Wire, y: Wire) -> Wire {
    let (n, sx) = magnitude(b, x);
    let (d, sy) = magnitude(b, y);
    let (q, r) = div_rem(b, n, d);
    match op {
        0x05 => {
            let negative = b.apply(xor, (sx, sy));
            apply_sign(b, q, negative)
        }
        0x07 => apply_sign(b, r, sx),
        _ => unreachable!("expected SDIV or SMOD"),
    }
}

/// For d ≥ 2 the quotient of a 257-bit sum always fits one word.
pub fn addmod_nontrivial(b: &mut Builder<impl Config>, x: Wire, y: Wire, d: Wire) -> Wire {
    let sum = overflowing_add(b, x, y);
    let n = b.apply(join, sum);
    div_rem(b, n, d).1
}

#[doc(hidden)]
#[advice(pure)]
pub fn reduce_high(high: U<256>, d: U<256>) -> U<1> {
    let reduce = U256::from_limbs(high.words()) >= U256::from_limbs(d.words());
    U::from_words([u64::from(reduce)])
}

/// A private hint can skip the first reduction. The last division then
/// proves high < d implicitly, since its quotient fits 256 bits and r < d.
pub fn wide_rem(
    b: &mut Builder<impl Config>,
    low: Wire,
    high: Wire,
    d: Wire,
    reduce: bool,
) -> Wire {
    let high = if reduce { div_rem(b, high, d).1 } else { high };
    let n = b.apply(join, (low, high));
    div_rem(b, n, d).1
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcs::dsl::build::{AffineDefinition, U, component, component_registry};

    #[component(unconstr_inputs = [256])]
    fn guards(b: &mut Builder) {
        let divisor = b.to_wtns(b.unconstr_input(0));
        for op in 0x04..=0x09 {
            zero_result(b, op, divisor);
        }
    }

    #[test]
    fn only_zero_and_unit_moduli_can_skip_reduction() {
        for (div, rem) in [(true, false), (false, true)] {
            let c = component_registry!(guards)
                .target(guards::ID)
                .preview(&(), &[div, div, rem, rem, rem, rem])
                .unwrap();
            if rem {
                let AffineDefinition::Binary(d) = c.definitions()[0].as_ref() else {
                    unreachable!()
                };
                d.extract(|args| {
                    let x = U::<256>::from_words(args[0].as_slice().try_into().unwrap());
                    let (lo, hi) = split::native::<256, 1, 255>(x);
                    vec![lo.words().to_vec(), hi.words().to_vec()]
                })
                .unwrap();
            }
            assert_eq!(c.boolean.rows.len(), if div { 2 } else { 4 });
            assert!(
                c.boolean
                    .rows
                    .iter()
                    .all(|[x, ..]| x.expression.bits() == if div { 256 } else { 255 })
            );
            let slot = c.witnesses().next().unwrap().location;
            let mut w = vec![0; c.witness.stride_words];
            assert!(c.satisfies(&w));
            for bit in 0..256 {
                let pos = c.witness.bit_offset(slot, bit);
                w[pos / 64] ^= 1 << (pos % 64);
                assert_eq!(c.satisfies(&w), rem && bit == 0);
                w[pos / 64] ^= 1 << (pos % 64);
            }
        }
    }
}
