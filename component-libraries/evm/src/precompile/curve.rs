//! Shared affine point arithmetic over a prime field or its quadratic extension.
//! All use a = 0 or a = -3 and nonzero b. Only (0,0) encodes infinity.
use super::modular::{below, canonical, divide, minus, plus, times};
use super::*;
use crate::{Clock, Clocked, TailOnly, opcodes::word::leading_zeros_and_exp_cost};
use rcs::dsl::build::{
    CallConvention, Dag, component_registry,
    helpers::{assert_equal, equals, is_zero, zero},
    id,
};

component_registry!(pub CURVES: [...short::STEPS]);

struct Operations {
    validate: Wire,
    add: Wire,
    start: Wire,
    step: Wire,
    done: Wire,
}

// A coordinate uses one base-field lane, or two for a twist. The
// interface shape determines which arithmetic and workers are linked.
// The two scalar lanes are always 256 bits.
macro_rules! group {
    ($name:ident,$p:literal,$n:literal)=>{
        pub mod $name {
            use super::*;
            component_registry!(pub STEPS: [validate, add, scalar_start, scalar_step, scalar_done]);
            pub(super) fn operations()->Operations{
                Operations {validate:id!(validate), add:id!(add), start:id!(scalar_start), step:id!(scalar_step), done:id!(scalar_done)}
            }
            #[component(wtns_inputs=[$n,$n,$p,1,$n,64])]
            pub fn validate(b:&mut Builder){super::validate(b);}
            #[component(wtns_inputs=[$n,$n,$n,$n,$p,1,64])]
            pub fn add(b:&mut Builder){super::add(b);}
            #[component(wtns_inputs=[$p,1,256,$n,$n,256,$n,$n,64,40])]
            pub fn scalar_start(b:&mut Builder){super::scalar_start(b);}
            const STEP:[usize;15]=[$p,1,$n,$n,$n,$n,$n,$n,256,256,$n,$n,9,64,40];
            #[component(wtns_inputs=STEP)]
            pub fn scalar_step(b:&mut Builder){super::scalar_step(b);}
            #[component(wtns_inputs=STEP)]
            pub fn scalar_done(b:&mut Builder){super::scalar_done(b);}
        }
    }
}

group!(short, 256, 256);
group!(bn2, 256, 512);
group!(bls1, 512, 512);
group!(bls2, 512, 1024);

fn operations(p: Wire, x: Wire) -> Operations {
    match (p.bits(), x.bits()) {
        (256, 256) => short::operations(),
        (256, 512) => bn2::operations(),
        (512, 512) => bls1::operations(),
        (512, 1024) => bls2::operations(),
        _ => unreachable!(),
    }
}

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
            operations(self.p, x).validate,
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
            operations(self.p, x).start,
            &[self.p, self.minus_three, s, x, y, t, u, v],
            [x.bits(); 2],
        )
    }

    pub fn rhs(self, b: &mut Builder<impl CallConvention>, x: Wire) -> Wire {
        let xx = times(b, x, x, self.p);
        let three = b.constant(2, &[3]);
        let three = b.apply(zero_ext_high, (three, x.bits()));
        let shifted = minus(b, xx, three, self.p);
        let factor = select(b, self.minus_three, shifted, xx);
        let term = times(b, x, factor, self.p);
        plus(b, term, self.constant, self.p)
    }
}

// Validity includes infinity. Signature callers reject it separately.
// Reject coordinates outside the field before the first reduction.
fn validate(b: &mut Builder<impl CallConvention>) {
    let [x, y, p, minus_three, constant] = std::array::from_fn(|i| b.wtns_input(i));
    let curve = Curve {
        p,
        minus_three,
        constant,
    };
    let x_ok = canonical(b, x, p);
    let y_ok = canonical(b, y, p);
    let canonical = b.and(x_ok, y_ok);
    let empty = infinity(b, [x, y]);
    let valid = if !b.branch(canonical) {
        zero(b, 1)
    } else if b.branch(empty) {
        b.constant(1, &[1])
    } else {
        let rhs = curve.rhs(b, x);
        let square = times(b, y, y, p);
        equals(b, square, rhs)
    };
    TailOnly::receive(b).reply([valid]);
}

fn add(b: &mut Builder<impl CallConvention>) {
    let [x, y, u, v, p, minus_three] = std::array::from_fn(|i| b.wtns_input(i));
    let sum = combine(b, p, minus_three, [x, y], [u, v]);
    TailOnly::receive(b).reply(sum);
}

fn combine(
    b: &mut Builder<impl CallConvention>,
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
    let same_x = equals(b, x, u);
    let (numerator, denominator) = if b.branch(same_x) {
        let same_y = equals(b, y, v);
        let z = zero(b, x.bits());
        let nonzero = below(b, z, y);
        let tangent = b.and(same_y, nonzero);
        if !b.branch(tangent) {
            return [zero(b, x.bits()); 2];
        }
        let square = times(b, x, x, p);
        let one = b.apply(zero_ext_high, (minus_three, x.bits()));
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
    call.call_tail_only(operations(p, x).add, &[x, y, u, v, p, a], [x.bits(); 2])
}

fn scalar_start(b: &mut Builder<impl CallConvention>) {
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
    let z = zero(b, x.bits());
    let start = scalar_target(b, p, x, n);
    call.forward(
        start,
        &[p, a, x, y, u, v, h, k, s, t, z, z, n],
        [x.bits(); 2],
    );
}

fn scalar_target(b: &mut Builder<impl Config>, p: Wire, x: Wire, n: Wire) -> Wire {
    let ops = operations(p, x);
    let done = is_zero(b, n);
    select(b, done, ops.done, ops.step)
}

fn scalar_step(b: &mut Builder<impl CallConvention>) {
    let [p, a, x, y, u, v, h, k, s, t, rx, ry, n] = std::array::from_fn(|i| b.wtns_input(i));
    let high_s = b.apply(broadcast, (s, 255, 1));
    let high_t = b.apply(broadcast, (t, 255, 1));
    let z = zero(b, x.bits());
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
    let done = is_zero(call.b, left);
    let again = call.b.apply(not, done);
    let next = [p, a, x, y, u, v, h, k, s, t, rx, ry, left];
    call.finish_loop(again, &next, (operations(p, x).done, &next), [x.bits(); 2]);
}

fn scalar_done(b: &mut Builder<impl CallConvention>) {
    let n = b.wtns_input(12);
    let clear = zero(b, 9);
    assert_equal(b, n, clear);
    let result = [b.wtns_input(10), b.wtns_input(11)];
    Clocked::receive(b).reply(result);
}
