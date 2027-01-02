//! EIP-2537 and RFC 9380, sections 6.6.2, 6.6.3, E.2, E.3 and G.3.
//! A non-square decision also needs a witness. The map checks it by
//! multiplying by the prescribed quadratic non-residue before lifting.
use super::super::modular::{canonical, divide, minus, plus, times};
use super::parameters::{Coefficient, G1, G2, PSI};
use super::*;
use ruint::aliases::U512;

component_registry!(pub MAPS: [map_fp,map_fp2,swu_fp,swu_fp2,iso_fp,iso_fp2,clear_g2]);

fn elem(b: &mut Builder<impl Config>, (re, im): Coefficient, extension: bool) -> Wire {
    let mut scalar = |s| {
        let word = U512::from_str_radix(s, 16).unwrap();
        assert!(word < U512::from_limbs(P));
        b.constant(512, word.as_limbs())
    };
    let x = scalar(re);
    if extension {
        let y = scalar(im);
        b.apply(join, (x, y))
    } else {
        assert_eq!(im, "0");
        x
    }
}

fn sqrt_fp(x: U512, p: U512) -> Option<U512> {
    let y = x.pow_mod((p + U512::from(1)) >> 2, p);
    (y.mul_mod(y, p) == x).then_some(y)
}

fn sqrt_pair(a: U512, c: U512, p: U512) -> Option<(U512, U512)> {
    if c == U512::ZERO {
        if let Some(x) = sqrt_fp(a, p) {
            return Some((x, U512::ZERO));
        }
        return Some((U512::ZERO, sqrt_fp(p - a, p)?));
    }
    // If (x+iy)^2=a+ic then x²+y² is a square root of a²+c².
    let norm = a.mul_mod(a, p).add_mod(c.mul_mod(c, p), p);
    let s = sqrt_fp(norm, p)?;
    let half = (p + U512::from(1)) >> 1;
    let root = |s| sqrt_fp(a.add_mod(s, p).mul_mod(half, p), p);
    let x = root(s).or_else(|| root(p - s))?;
    let y = c.mul_mod(x.add_mod(x, p).inv_mod(p)?, p);
    Some((x, y))
}

#[doc(hidden)]
#[advice(pure)]
pub fn square_root<const N: usize>(t: U<N>) -> (U<1>, U<N>) {
    let p = U512::from_limbs(P);
    let mut data = t.words();
    let (re, im) = data.as_mut().split_at_mut(8);
    let a = U512::from_limbs_slice(re);
    let result = if N == 512 {
        sqrt_fp(a, p).map(|x| (x, U512::ZERO))
    } else {
        sqrt_pair(a, U512::from_limbs_slice(im), p)
    };
    let (x, y) = result.unwrap_or_default();
    re.copy_from_slice(x.as_limbs());
    if !im.is_empty() {
        im.copy_from_slice(y.as_limbs());
    }
    (
        U::<1>::from_words([result.is_some() as u64]),
        U::from_words(data),
    )
}

fn constrain_root(b: &mut Builder<impl CallConvention>, t: Wire, y: Wire, p: Wire) {
    let valid = canonical(b, y, p);
    require(b, valid);
    let square = times(b, y, y, p);
    assert_equal(b, square, t);
}

fn root(b: &mut Builder<impl CallConvention>, t: Wire, p: Wire) -> Wire {
    let [_, y] = square_root::apply(b, [t]);
    let y = b.to_wtns(y);
    constrain_root(b, t, y, p);
    y
}

// z is a known non-square. A failed decompression is observable,
// so the non-square case must also be proved.
pub(in crate::precompile) fn try_root(
    b: &mut Builder<impl CallConvention>,
    value: Wire,
    z: Wire,
    p: Wire,
) -> Option<Wire> {
    let [candidate, root_hint] = square_root::apply(b, [value]);
    if b.decide(candidate) {
        let y = b.to_wtns(root_hint);
        constrain_root(b, value, y, p);
        Some(y)
    } else {
        let empty = is_zero(b, value);
        let false_bit = zero(b, 1);
        assert_equal(b, empty, false_bit);
        let witness = times(b, z, value, p);
        root(b, witness, p);
        None
    }
}

fn sign(b: &mut Builder<impl Config>, v: Wire) -> Wire {
    let low = b.apply(split, (v, 1)).0;
    if v.bits() == 512 {
        return low;
    }
    let (re, im) = b.apply(split, (v, 512));
    let empty = is_zero(b, re);
    let high = b.apply(split, (im, 1)).0;
    select(b, empty, high, low)
}

fn rhs(b: &mut Builder<impl CallConvention>, x: Wire, a: Wire, c: Wire, p: Wire) -> Wire {
    let square = times(b, x, x, p);
    let sum = plus(b, square, a, p);
    let term = times(b, x, sum, p);
    plus(b, term, c, p)
}

#[component(wtns_inputs=[512])]
pub fn swu_fp(b: &mut Builder) {
    swu(b, false);
}
#[component(wtns_inputs=[1024])]
pub fn swu_fp2(b: &mut Builder) {
    swu(b, true);
}

fn swu(b: &mut Builder<impl CallConvention>, extension: bool) {
    let u = b.wtns_input(0);
    let p = b.constant(512, &P);
    let params = if extension { &G2 } else { &G1 };
    let [z, a, c, one] = [params.z, params.a, params.b, ("1", "0")].map(|v| elem(b, v, extension));
    let none = zero(b, u.bits());
    let uu = times(b, u, u, p);
    let t = times(b, z, uu, p);
    let next = plus(b, t, one, p);
    let denom = times(b, t, next, p);
    let exceptional = is_zero(b, denom);
    // Normally x = -B*(denom+1)/(A*denom). For denom=0 use B/(A*Z).
    let scale = select(b, exceptional, z, denom);
    let bottom = times(b, a, scale, p);
    let regular = plus(b, denom, one, p);
    let factor = minus(b, none, regular, p);
    let factor = select(b, exceptional, one, factor);
    let top = times(b, c, factor, p);
    let first = divide(b, top, bottom, p);
    let value = rhs(b, first, a, c, p);
    let (x, y) = if let Some(y) = try_root(b, value, z, p) {
        (first, y)
    } else {
        let second = times(b, t, first, p);
        let target = rhs(b, second, a, c, p);
        (second, root(b, target, p))
    };
    let [su, sy] = [u, y].map(|v| sign(b, v));
    let flip = b.apply(xor, (su, sy));
    let negative = minus(b, none, y, p);
    let y = select(b, flip, negative, y);
    b.wtns_return([x, y]);
}

#[component(wtns_inputs=[512,512])]
pub fn iso_fp(b: &mut Builder) {
    isogeny(b, false);
}
#[component(wtns_inputs=[1024,1024])]
pub fn iso_fp2(b: &mut Builder) {
    isogeny(b, true);
}

fn isogeny(b: &mut Builder<impl CallConvention>, extension: bool) {
    let [x, y] = [b.wtns_input(0), b.wtns_input(1)];
    let p = b.constant(512, &P);
    let params = if extension { &G2 } else { &G1 };
    let [nx, dx, ny, dy] = params.isogeny.map(|coefficients| {
        let (lead, rest) = coefficients.split_last().unwrap();
        let mut v = elem(b, *lead, extension);
        for &coefficient in rest.iter().rev() {
            let term = times(b, x, v, p);
            let c = elem(b, coefficient, extension);
            v = plus(b, term, c, p);
        }
        v
    });
    let a = is_zero(b, dx);
    let c = is_zero(b, dy);
    let nonzero = b.apply(not, a);
    let finite = b.apply(not, c);
    let good = b.and(nonzero, finite);
    let one = elem(b, ("1", "0"), extension);
    let none = zero(b, x.bits());
    let ny = times(b, ny, y, p);
    let q = [(nx, dx), (ny, dy)].map(|(numerator, denominator)| {
        let d = select(b, good, denominator, one);
        let value = divide(b, numerator, d, p);
        select(b, good, value, none)
    });
    b.wtns_return(q);
}

// RFC 9380 G.3. The BLS parameter is negative. ψ is Frobenius on
// each coordinate followed by its twist correction. In affine form
// ψ² only scales x and negates y. Both preserve our infinity encoding.
fn conjugate(b: &mut Builder<impl Config>, x: Wire, p: Wire) -> Wire {
    let (re, im) = b.apply(split, (x, 512));
    let zero = zero(b, 512);
    let im = minus(b, zero, im, p);
    b.apply(join, (re, im))
}

pub(in crate::precompile) fn negative(
    b: &mut Builder<impl Config>,
    [x, y]: Point,
    p: Wire,
) -> Point {
    let zero = zero(b, y.bits());
    [x, minus(b, zero, y, p)]
}

#[component(wtns_inputs=[1024,1024,64,40])]
pub fn clear_g2(b: &mut Builder) {
    let point = [b.wtns_input(0), b.wtns_input(1)];
    let curve = group(b, true);
    let p = curve.p;
    let [cx, cy, cxx] = PSI.map(|v| elem(b, v, true));
    let [x, y] = point.map(|v| conjugate(b, v, p));
    let psi = [times(b, x, cx, p), times(b, y, cy, p)];
    let seed = b.constant(256, &[0xd201_0000_0001_0000, 0, 0, 0]);
    let z = zero(b, 256);
    let empty = zero(b, 1024);
    let neg = negative(b, point, p);
    let mut call = Clocked::receive(b);
    let t1 = multiply(&mut call, curve, neg, seed, z, empty);
    let twice = curve.add(&mut call, point, point);
    let x = times(call.b, twice[0], cxx, p);
    let psi_squared = negative(call.b, [x, twice[1]], p);
    let mpsi = negative(call.b, psi, p);
    let t3 = curve.add(&mut call, psi_squared, mpsi);
    let sum = curve.add(&mut call, t1, psi);
    let nsum = negative(call.b, sum, p);
    let t2 = multiply(&mut call, curve, nsum, seed, z, empty);
    let result = curve.add(&mut call, t3, t2);
    let mt1 = negative(call.b, t1, p);
    let result = curve.add(&mut call, result, mt1);
    let result = curve.add(&mut call, result, neg);
    call.reply(result);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn map_fp<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), false);
    b.wtns_return([]);
}
#[component(wtns_inputs=HOT_WIDTHS)]
pub fn map_fp2<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), true);
    b.wtns_return([]);
}

fn run<C: OpcodeRunner>(mut ctx: Context<C>, extension: bool) {
    let length = ctx.calldata().byte_len();
    let expected = ctx
        .b
        .constant(256, &[if extension { 128 } else { 64 }, 0, 0, 0]);
    let exact = equals(ctx.b, length, expected);
    let cost = ctx.b.constant(32, &[if extension { 23800 } else { 5500 }]);
    if !ctx.b.branch(exact) || !ctx.try_charge(cost) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let [a, c, d, e] = ctx.input_words();
    let re = ctx.b.apply(join, (c, a));
    let u = if extension {
        let im = ctx.b.apply(join, (e, d));
        ctx.b.apply(join, (re, im))
    } else {
        re
    };
    let curve = group(ctx.b, extension);
    let valid = canonical(ctx.b, u, curve.p);
    if !ctx.b.branch(valid) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let (swu, iso) = if extension {
        (id!(swu_fp2), id!(iso_fp2))
    } else {
        (id!(swu_fp), id!(iso_fp))
    };
    let temp = ctx.b.call_sync(swu, &[u], [u.bits(); 2]);
    let q = ctx.b.call_sync(iso, &temp, [u.bits(); 2]);
    let result = if extension {
        ctx.call_clocked(id!(clear_g2), &q, [1024; 2])
    } else {
        let k = ctx.b.constant(256, &[0xd201_0000_0001_0001, 0, 0, 0]);
        let z = zero(ctx.b, 256);
        let empty = zero(ctx.b, 512);
        multiply(&mut ctx, curve, q, k, z, empty)
    };
    finish(ctx, result);
}
