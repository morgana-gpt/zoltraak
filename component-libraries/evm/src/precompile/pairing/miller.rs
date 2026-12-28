//! Optimal Ate Miller loop over finite subgroup points. The running
//! multiple is nonzero at every doubling, and a chord only joins
//! distinct x coordinates for the fixed loop parameters.
use super::*;

pub(super) fn line(b: &mut Builder<impl CallConvention>, large: bool, tangent: bool) {
    let [xp, yp, x, y] = std::array::from_fn(|i| b.wtns_input(i));
    let mut t = Tower::new(b, large);
    let (u, num, den) = if tangent {
        let xx = t.mul(x, x);
        let two = t.sum(xx, xx);
        (x, t.sum(two, xx), t.sum(y, y))
    } else {
        let u = t.b.wtns_input(4);
        let v = t.b.wtns_input(5);
        (u, t.diff(v, y), t.diff(u, x))
    };
    let m = t.div(num, den);
    let mm = t.mul(m, m);
    let xx = t.sum(x, u);
    let rx = t.diff(mm, xx);
    let mx = t.mul(m, x);
    let c = t.diff(mx, y);
    let mr = t.mul(m, rx);
    let ry = t.diff(c, mr);

    // Evaluate y - m*x + c at the G1 point, undoing the twist.
    // The omitted vertical denominators lie in Fp⁶ and disappear in
    // the easy part of the final exponentiation.
    let [xp, yp] = [xp, yp].map(|s| t.b.apply(zero_ext_high, (s, x.bits())));
    let mxp = t.mul(m, xp);
    let slope = t.neg(mxp);
    let z = zero(t.b, x.bits());
    let coeffs = if large {
        // M twist, multiply the line by w³.
        [c, slope, z, z, yp, z]
    } else {
        // D twist.
        [yp, z, z, slope, c, z]
    };
    let line = join_words(t.b, &coeffs);
    t.b.wtns_return([rx, ry, line]);
}

pub(super) fn step(b: &mut Builder<impl CallConvention>, large: bool) {
    let [x, y, u, v, rx, ry, f, bits, n] = std::array::from_fn(|i| b.wtns_input(i));
    let widths = [rx.bits(), ry.bits(), f.bits()];
    let [rx, ry, line] = b.call_sync(op!(large, tangent), &[x, y, rx, ry], widths);
    let mut t = Tower::new(b, large);
    let square = t.mul12(f, f);
    let f = t.mul12(square, line);
    let bit = t.b.apply(broadcast, (bits, 63, 1));
    let (rx, ry, f) = if t.b.branch(bit) {
        let [rx, ry, line] =
            t.b.call_sync(op!(large, chord), &[x, y, rx, ry, u, v], widths);
        (rx, ry, t.mul12(f, line))
    } else {
        (rx, ry, f)
    };
    let [bits, left, again] = advance(b, bits, n);
    let next = [x, y, u, v, rx, ry, f, bits, left];
    TailOnly::receive(b).finish_loop(again, &next, (op!(large, miller_done), &next), [f.bits()]);
}

pub(super) fn done(b: &mut Builder<impl CallConvention>, large: bool) {
    let [x, y, u, v, rx, ry, f] = std::array::from_fn(|i| b.wtns_input(i));
    let mut t = Tower::new(b, large);
    let out = if large {
        // The BLS parameter is negative.
        t.conjugate(f)
    } else {
        // BN254 finishes with ψ(Q) and -ψ²(Q).
        let u1 = t.frob_coefficient(u, 2);
        let v1 = t.frob_coefficient(v, 3);
        let u2 = t.frob_coefficient(u1, 2);
        let v2 = t.frob_coefficient(v1, 3);
        let v2 = t.neg(v2);
        let widths = [rx.bits(), ry.bits(), f.bits()];
        let [rx, ry, line] =
            t.b.call_sync(id!(small::chord), &[x, y, rx, ry, u1, v1], widths);
        let f = t.mul12(f, line);
        let [_, _, line] =
            t.b.call_sync(id!(small::chord), &[x, y, rx, ry, u2, v2], widths);
        t.mul12(f, line)
    };
    TailOnly::receive(b).reply([out]);
}
