//! Canonical residues for the short Weierstrass curves. Products share
//! the 256-bit integer port with MUL and the residual check with MOD.
use super::*;
use crate::opcodes::division::div_rem;
use rcs::dsl::build::{
    CallConvention,
    custom::mul256,
    helpers::{assert_equal, require, zero},
    id,
};
use ruint::aliases::{U256, U512};

#[doc(hidden)]
#[advice(recorded)]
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

// Prime field elements occupy one lane. In the quadratic extensions the
// low lane is real and the high lane is imaginary, with i² = -1.
pub(super) fn canonical(b: &mut Builder<impl Config>, x: Wire, p: Wire) -> Wire {
    if x.bits() == p.bits() {
        return below(b, x, p);
    }
    let (a, d) = b.apply(split, (x.expect_width(2 * p.bits()), p.bits()));
    let x = below(b, a, p);
    let y = below(b, d, p);
    b.and(x, y)
}

// Inputs and output are in [0,p). A carry implies the truncated sum is
// below p, so the two reasons to subtract p cannot overlap.
#[scoped]
pub(super) fn plus(b: &mut Builder, x: Wire, y: Wire, p: Wire) -> Wire {
    if x.bits() != p.bits() {
        let (x0, x1) = b.apply(split, (x, p.bits()));
        let (y0, y1) = b.apply(split, (y, p.bits()));
        let lo = plus(b, x0, y0, p);
        let hi = plus(b, x1, y1, p);
        return b.apply(join, (lo, hi));
    }
    let (z, carry) = overflowing_add(b, x, y);
    let (reduced, below) = overflowing_sub(b, z, p);
    let keep = b.apply(xor, (carry, below));
    select(b, keep, z, reduced)
}

#[scoped]
pub(super) fn minus(b: &mut Builder, x: Wire, y: Wire, p: Wire) -> Wire {
    if x.bits() != p.bits() {
        let (x0, x1) = b.apply(split, (x, p.bits()));
        let (y0, y1) = b.apply(split, (y, p.bits()));
        let lo = minus(b, x0, y0, p);
        let hi = minus(b, x1, y1, p);
        return b.apply(join, (lo, hi));
    }
    let (z, borrow) = overflowing_sub(b, x, y);
    let corrected = word_sum(b, z, p);
    select(b, borrow, corrected, z)
}

// One canonical factor suffices for x*y < p*2^256. The quotient therefore
// fits one port. div_rem proves the full relation and a canonical residue.
#[scoped]
fn times_256(b: &mut Builder, x: Wire, y: Wire, p: Wire) -> Wire {
    let full = b.mul256(id!(mul256), x, y);
    let n = b.apply(join, full);
    div_rem(b, n, p).1
}

pub(super) fn times(b: &mut Builder<impl CallConvention>, x: Wire, y: Wire, p: Wire) -> Wire {
    let id = match (p.bits(), x.bits()) {
        (256, 256) => return times_256(b, x, y, p),
        (512, 512) => id!(modexp::arithmetic::w512::residue),
        (512, 1024) => id!(product_bls2),
        (256, 512) => id!(product_bn2),
        _ => unreachable!(),
    };
    b.call_sync(id, &[x, y, p], [x.bits()])[0]
}

#[component(wtns_inputs=[1024,1024,512])]
pub fn product_bls2(b: &mut Builder) {
    product_pair(b);
}
#[component(wtns_inputs=[512,512,256])]
pub fn product_bn2(b: &mut Builder) {
    product_pair(b);
}

fn product_pair(b: &mut Builder<impl CallConvention>) {
    let [x, y, p] = std::array::from_fn(|i| b.wtns_input(i));
    let (x0, x1) = b.apply(split, (x, p.bits()));
    let (y0, y1) = b.apply(split, (y, p.bits()));
    let u = times(b, x0, y0, p);
    let v = times(b, x1, y1, p);
    let sx = plus(b, x0, x1, p);
    let sy = plus(b, y0, y1, p);
    let mixed = times(b, sx, sy, p);
    let real = minus(b, u, v, p);
    let sum = plus(b, u, v, p);
    let imag = minus(b, mixed, sum, p);
    let z = b.apply(join, (real, imag));
    b.wtns_return([z]);
}

// Only the quotient is advice. In Fp² compute it using the conjugate
// and norm. The circuit verifies q*d = n directly in the original field.
#[doc(hidden)]
#[advice(recorded)]
pub fn wide_ratio<const N: usize, const M: usize>(n: U<N>, d: U<N>, p: U<M>) -> U<N> {
    let p = U512::from_limbs_slice(p.words().as_ref());
    let limbs = M / 64;
    let parts = |w: U<N>| {
        let data = w.words();
        let (real, imag) = data.as_ref().split_at(limbs);
        (U512::from_limbs_slice(real), U512::from_limbs_slice(imag))
    };
    let (x, y) = parts(n);
    let (u, v) = parts(d);
    let mut out = n.words();
    let (lo, hi) = out.as_mut().split_at_mut(limbs);
    let mul = |a: U512, b| a.mul_mod(b, p);
    let inv = |x: U512| x.inv_mod(p).unwrap_or_default();
    if N == M {
        lo.copy_from_slice(mul(x, inv(u)).as_limbs());
    } else {
        let factor = inv(mul(u, u).add_mod(mul(v, v), p));
        let re = mul(mul(x, u).add_mod(mul(y, v), p), factor);
        let im = mul(mul(y, u).add_mod(p - mul(x, v), p), factor);
        lo.copy_from_slice(&re.as_limbs()[..limbs]);
        hi.copy_from_slice(&im.as_limbs()[..limbs]);
    }
    U::from_words(out)
}

// Both numerator and denominator must already be canonical.
pub(super) fn divide(b: &mut Builder<impl CallConvention>, n: Wire, d: Wire, p: Wire) -> Wire {
    let z = zero(b, d.bits());
    let nz = below(b, z, d);
    require(b, nz);
    let [q] = if d.bits() == 256 {
        ratio::apply(b, [n, d, p])
    } else {
        wide_ratio::apply(b, [n, d, p])
    };
    let q = b.to_wtns(q);
    let canonical = canonical(b, q, p);
    require(b, canonical);
    let product = times(b, q, d, p);
    assert_equal(b, product, n);
    q
}
