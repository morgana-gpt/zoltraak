//! GF(2^64) in the polynomial basis of K. Bit i is the coefficient of X^i.
//! Constants are ordinary u64 values fixed during DSL construction.
use super::super::{
    primitives::{xor, zero_ext_high},
    *,
};
use crate::K;

fn word<C: Config>(b: &Builder<C>, x: AffineUN) {
    b.validate(x);
    assert_eq!(x.bits(), 64, "GF64 requires a 64-bit operand");
}

/// Embed x as the extension-field element (x, 0).
pub fn embed<C: Config>(b: &mut Builder<C>, x: AffineUN) -> AffineUN {
    word(b, x);
    b.apply(zero_ext_high, (x, C::FIELD_BITS))
}

/// Addition and subtraction both XOR the polynomial coefficients.
pub fn add<C: Config>(b: &mut Builder<C>, x: AffineUN, y: AffineUN) -> AffineUN {
    word(b, x);
    word(b, y);
    b.apply(xor, (x, y))
}

#[doc(hidden)]
#[affine]
pub fn transform(x: u64, #[constant] scale: u64, #[constant] offset: u64) -> u64 {
    (K(scale) * K(x)).0 ^ offset
}

/// One affine map, with no new witness or constraint row.
pub fn mul_add_const<C: Config>(
    b: &mut Builder<C>,
    x: AffineUN,
    scale: u64,
    offset: u64,
) -> AffineUN {
    word(b, x);
    match scale {
        0 => b.constant(64, &[offset]),
        1 if offset == 0 => x,
        1 => {
            let k = b.constant(64, &[offset]);
            b.apply(xor, (x, k))
        }
        _ => b.apply(transform, (x, scale, offset)),
    }
}

pub fn mul_const<C: Config>(b: &mut Builder<C>, x: AffineUN, scale: u64) -> AffineUN {
    mul_add_const(b, x, scale, 0)
}

pub fn add_const<C: Config>(b: &mut Builder<C>, x: AffineUN, offset: u64) -> AffineUN {
    mul_add_const(b, x, 1, offset)
}

#[doc(hidden)]
#[advice(pure)]
#[inline(always)]
pub fn product(x: u64, y: u64) -> u64 {
    (K(x) * K(y)).0
}

/// One base-field witness word and one extension-field multiplication row.
#[scoped]
pub fn mul(b: &mut Builder, x: AffineUN, y: AffineUN) -> AffineUN {
    let [p] = product::apply(b, [x, y]);
    let p = b.to_wtns(p);
    assert_mul(b, x, y, p);
    p
}

/// Constrain an existing product. Embedding all three operands pins their
/// high coefficients to zero without allocating any extension-field witnesses.
#[scoped]
pub fn assert_mul(b: &mut Builder, x: AffineUN, y: AffineUN, p: AffineUN) {
    let [a, d, c] = [x, y, p].map(|v| embed(b, v));
    b.assert_field_mul(a, d, c);
}
