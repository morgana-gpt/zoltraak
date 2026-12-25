//! Opcode arithmetic around the 256 × 256 multiplication constraint.
//! No division opcode can be registered until the backend binds both halves
//! of the quotient times the divisor to that constraint.
use crate::{
    Wire,
    channels::{equal, require, width, zero},
};
use rcs::dsl::build::{
    Builder, Config,
    helpers::{broadcast, carrying_add, checked_sub, overflowing_sub},
    primitives::{join, split, xor},
    scoped,
};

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
            let AffineDefinition::Binary(d) = c.definitions()[0].as_ref() else {
                unreachable!()
            };
            d.extract(|args| {
                let x = U::<256>::from_words(args[0].as_slice().try_into().unwrap());
                let (lo, hi) = split::native::<256, 1, 255>(x);
                vec![lo.words().to_vec(), hi.words().to_vec()]
            })
            .unwrap();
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
