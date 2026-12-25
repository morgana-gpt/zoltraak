//! Canonical residues for the short Weierstrass curves. Products share
//! the 256-bit integer port with MUL and the residual check with MOD.
use super::*;
use crate::opcodes::division::div_rem;
use rcs::dsl::build::{custom::mul256, id};
use ruint::aliases::U256;

#[doc(hidden)]
#[advice(pure)]
pub fn ratio(n: U<256>, d: U<256>, p: U<256>) -> U<256> {
    let [n, d, p] = [n, d, p].map(|w| U256::from_limbs(w.words()));
    let q = d
        .inv_mod(p)
        .map(|inv| n.mul_mod(inv, p))
        .unwrap_or_default();
    U::from_words(q.into_limbs())
}

pub(super) fn below(b: &mut Builder<impl Config>, x: Wire, modulus: Wire) -> Wire {
    overflowing_sub(b, x, modulus).1
}

// Inputs and output are in [0,p). A carry implies the truncated sum is
// below p, so the two reasons to subtract p cannot overlap.
#[scoped]
pub(super) fn plus(b: &mut Builder, x: Wire, y: Wire, p: Wire) -> Wire {
    let (z, carry) = overflowing_add(b, x, y);
    let (reduced, below) = overflowing_sub(b, z, p);
    let keep = b.apply(xor, (carry, below));
    select(b, keep, z, reduced)
}

#[scoped]
pub(super) fn minus(b: &mut Builder, x: Wire, y: Wire, p: Wire) -> Wire {
    let (z, borrow) = overflowing_sub(b, x, y);
    let corrected = word_sum(b, z, p);
    select(b, borrow, corrected, z)
}

// One canonical factor suffices for x*y < p*2^256. The quotient therefore
// fits one port. div_rem proves the full relation and a canonical residue.
#[scoped]
pub(super) fn times(b: &mut Builder, x: Wire, y: Wire, p: Wire) -> Wire {
    let full = b.mul256(id!(mul256), x, y);
    let n = b.apply(join, full);
    div_rem(b, n, p).1
}

// Use a nonzero denominator in a prime field. Both numerator and
// denominator must be canonical before calling this function.
#[scoped]
pub(super) fn divide(b: &mut Builder, n: Wire, d: Wire, p: Wire) -> Wire {
    let z = zero(b, 256);
    let nz = below(b, z, d);
    require(b, nz);
    let [q] = ratio::apply(b, [n, d, p]);
    let q = b.to_wtns(q);
    let canonical = below(b, q, p);
    require(b, canonical);
    let product = times(b, q, d, p);
    equal(b, product, n);
    q
}
