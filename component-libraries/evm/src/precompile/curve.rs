//! Shared affine point arithmetic for the three 256-bit precompile curves.
//! All use a = 0 or a = -3 and nonzero b. Only (0,0) encodes infinity.
use super::modular::{below, divide, minus, plus, times};
use super::*;
use crate::{Clock, Clocked, TailOnly, bytes::is_zero, opcodes::word::leading_zeros_and_exp_cost};
use rcs::dsl::build::{CallConvention, Dag, component_registry, id};

component_registry!(pub CURVES: [validate, add, scalar_start, scalar_step, scalar_done]);

pub(super) type Point = [Wire; 2];

#[derive(Clone, Copy)]
pub(super) struct Curve {
    pub p: Wire,
    pub minus_three: Wire,
    pub constant: Wire,
}

pub(super) fn infinity(b: &mut Builder<impl Config>, [x, y]: Point) -> Wire {
    let xy = b.apply(join, (x, y));
    is_zero(b, xy)
}

fn choose_point(b: &mut Builder<impl Config>, flag: Wire, yes: Point, no: Point) -> Point {
    std::array::from_fn(|i| select(b, flag, yes[i], no[i]))
}

impl Curve {
    pub fn valid<'cfg, C: CallConvention + 'cfg>(
        self,
        call: &mut impl Clock<'cfg, C>,
        [x, y]: Point,
    ) -> Wire {
        call.call_tail_only(
            id!(validate),
            &[x, y, self.p, self.minus_three, self.constant],
            [1],
        )[0]
    }

    pub fn add<'cfg, C: CallConvention + 'cfg>(
        self,
        call: &mut impl Clock<'cfg, C>,
        [x, y]: Point,
        [u, v]: Point,
    ) -> Point {
        add_points(call, self.p, self.minus_three, [x, y], [u, v])
    }

    /// Joint multiplication in one bit traversal. The caller supplies
    /// validated points. A single multiplication uses infinity for q.
    pub fn linear<'cfg, C: CallConvention + 'cfg>(
        self,
        call: &mut impl Clock<'cfg, C>,
        s: Wire,
        [x, y]: Point,
        t: Wire,
        [u, v]: Point,
    ) -> Point {
        call.call_clocked(
            id!(scalar_start),
            &[self.p, self.minus_three, s, x, y, t, u, v],
            [256, 256],
        )
    }

    pub fn rhs(self, b: &mut Builder<impl Config>, x: Wire) -> Wire {
        let xx = times(b, x, x, self.p);
        let three = b.constant(256, &[3, 0, 0, 0]);
        let shifted = minus(b, xx, three, self.p);
        let factor = select(b, self.minus_three, shifted, xx);
        let term = times(b, x, factor, self.p);
        plus(b, term, self.constant, self.p)
    }
}

// Validity includes infinity. Signature callers reject it separately.
// Reject coordinates outside the field before the first reduction.
#[component(wtns_inputs=[256,256,256,1,256,64])]
pub fn validate(b: &mut Builder) {
    let [x, y, p, minus_three, constant] = std::array::from_fn(|i| b.wtns_input(i));
    let curve = Curve {
        p,
        minus_three,
        constant,
    };
    let x_ok = below(b, x, p);
    let y_ok = below(b, y, p);
    let canonical = b.and(x_ok, y_ok);
    let empty = infinity(b, [x, y]);
    let valid = if !b.branch(canonical) {
        zero(b, 1)
    } else if b.branch(empty) {
        b.constant(1, &[1])
    } else {
        let rhs = curve.rhs(b, x);
        let square = times(b, y, y, p);
        same(b, square, rhs)
    };
    TailOnly::receive(b).reply([valid]);
}

#[component(wtns_inputs=[256,256,256,256,256,1,64])]
pub fn add(b: &mut Builder) {
    let [x, y, u, v, p, minus_three] = std::array::from_fn(|i| b.wtns_input(i));
    let sum = combine(b, p, minus_three, [x, y], [u, v]);
    TailOnly::receive(b).reply(sum);
}

fn combine(
    b: &mut Builder<impl Config>,
    p: Wire,
    minus_three: Wire,
    [x, y]: Point,
    [u, v]: Point,
) -> Point {
    let left = infinity(b, [x, y]);
    if b.branch(left) {
        return [u, v];
    }
    let right = infinity(b, [u, v]);
    if b.branch(right) {
        return [x, y];
    }
    let same_x = same(b, x, u);
    let (numerator, denominator) = if b.branch(same_x) {
        let same_y = same(b, y, v);
        let z = zero(b, 256);
        let nonzero = below(b, z, y);
        let tangent = b.and(same_y, nonzero);
        if !b.branch(tangent) {
            return [zero(b, 256); 2];
        }
        let square = times(b, x, x, p);
        let one = b.apply(zero_ext_high, (minus_three, 256));
        let base = minus(b, square, one, p);
        let twice = plus(b, base, base, p);
        (plus(b, twice, base, p), plus(b, y, y, p))
    } else {
        (minus(b, v, y, p), minus(b, u, x, p))
    };
    let slope = divide(b, numerator, denominator, p);
    let sq = times(b, slope, slope, p);
    let total = plus(b, x, u, p);
    let rx = minus(b, sq, total, p);
    let delta = minus(b, x, rx, p);
    let prod = times(b, slope, delta, p);
    [rx, minus(b, prod, y, p)]
}

fn add_points<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    p: Wire,
    a: Wire,
    [x, y]: Point,
    [u, v]: Point,
) -> Point {
    call.call_tail_only(id!(add), &[x, y, u, v, p, a], [256, 256])
}

#[component(wtns_inputs=[256,1,256,256,256,256,256,256,64,40])]
pub fn scalar_start(b: &mut Builder) {
    let [p, a, s, x, y, t, u, v] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let [h, k] = add_points(&mut call, p, a, [x, y], [u, v]);
    let b = &mut *call.b;
    let ns = b.apply(not, s);
    let nt = b.apply(not, t);
    let neither = b.and(ns, nt);
    let union = b.apply(not, neither);
    let (clz, _) = leading_zeros_and_exp_cost(b, union);
    let full = b.constant(9, &[256]);
    let n = checked_sub(b, full, clz);
    let shift = b.apply(split, (clz, 8)).0;
    let s = shl(b, s, shift);
    let t = shl(b, t, shift);
    let z = zero(b, 256);
    let start = scalar_target(b, n);
    call.forward(start, &[p, a, x, y, u, v, h, k, s, t, z, z, n], [256, 256]);
}

const STEP: [usize; 15] = [
    256, 1, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 9, 64, 40,
];

fn scalar_target(b: &mut Builder<impl Config>, n: Wire) -> Wire {
    let done = is_zero(b, n);
    select(b, done, id!(scalar_done), id!(scalar_step))
}

#[component(wtns_inputs=STEP)]
pub fn scalar_step(b: &mut Builder) {
    let [p, a, x, y, u, v, h, k, s, t, rx, ry, n] = std::array::from_fn(|i| b.wtns_input(i));
    let high_s = b.apply(broadcast, (s, 255, 1));
    let high_t = b.apply(broadcast, (t, 255, 1));
    let z = zero(b, 256);
    let first = choose_point(b, high_s, [x, y], [z; 2]);
    let second = choose_point(b, high_s, [h, k], [u, v]);
    let addend = choose_point(b, high_t, second, first);
    let mut call = Clocked::receive(b);
    let twice = add_points(&mut call, p, a, [rx, ry], [rx, ry]);
    let empty = infinity(call.b, addend);
    let [rx, ry] = if call.b.branch(empty) {
        twice
    } else {
        add_points(&mut call, p, a, twice, addend)
    };
    let s = call.b.apply(shift_up, (s, 1));
    let t = call.b.apply(shift_up, (t, 1));
    let one = call.b.constant(9, &[1]);
    let left = checked_sub(call.b, n, one);
    let target = scalar_target(call.b, left);
    call.forward(
        target,
        &[p, a, x, y, u, v, h, k, s, t, rx, ry, left],
        [256, 256],
    );
}

#[component(wtns_inputs=STEP)]
pub fn scalar_done(b: &mut Builder) {
    let n = b.wtns_input(12);
    let clear = zero(b, 9);
    equal(b, n, clear);
    let result = [b.wtns_input(10), b.wtns_input(11)];
    Clocked::receive(b).reply(result);
}
