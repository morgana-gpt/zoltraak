//! EIP-2537 encodes each coordinate coefficient as a big-endian 64-byte
//! integer, real coefficient first. Additions allow every point on the
//! curve. MSM also checks subgroup membership, even for a zero scalar.
use super::curve::{Curve, Point, infinity};
use super::*;
use crate::bytes::swap_bytes;
use rcs::dsl::build::{
    CallConvention, Dag, component_registry,
    helpers::{equals, is_zero, zero},
};

pub mod map;
mod parameters;

component_registry!(pub BLS: [
    ...map::MAPS,
    g1add,g2add,g1msm,g2msm,g1_step,g2_step,g1_done,g2_done,
    ...curve::bls1::STEPS,...curve::bls2::STEPS,modular::product_bls2,
    modexp::arithmetic::w512::product,modexp::arithmetic::w512::residue
]);

pub(super) const P: [u64; 8] = [
    0xb9fe_ffff_ffff_aaab,
    0x1eab_fffe_b153_ffff,
    0x6730_d2a0_f6b0_f624,
    0x6477_4b84_f385_12bf,
    0x4b1b_a7b6_434b_acd7,
    0x1a01_11ea_397f_e69a,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
];
pub(super) const ORDER: [u64; 4] = [
    0xffff_ffff_0000_0001,
    0x53bd_a402_fffe_5bfe,
    0x3339_d808_09a1_d805,
    0x73ed_a753_299d_7d48,
];

pub(super) fn group(b: &mut Builder<impl Config>, g2: bool) -> Curve {
    let p = b.constant(512, &P);
    let minus_three = zero(b, 1);
    let four = b.constant(512, &[4, 0, 0, 0, 0, 0, 0, 0]);
    let constant = if g2 {
        b.apply(join, (four, four))
    } else {
        four
    };
    Curve {
        p,
        minus_three,
        constant,
    }
}

pub(super) fn decode(b: &mut Builder<impl Config>, words: &[Wire]) -> Point {
    assert!(matches!(words.len(), 4 | 8));
    let size = words.len() / 2;
    std::array::from_fn(|i| {
        let data = &words[i * size..][..size];
        let real = b.apply(join, (data[1], data[0]));
        if size == 2 {
            return real;
        }
        let imag = b.apply(join, (data[3], data[2]));
        b.apply(join, (real, imag))
    })
}

pub(super) fn finish<C: OpcodeRunner>(ctx: Context<C>, point: Point) {
    let b = &mut *ctx.b;
    let mut coefficient = |x| {
        let (lo, hi) = b.apply(split, (x, 256));
        [hi, lo].map(|v| b.apply(swap_bytes, v))
    };
    if point[0].bits() == 512 {
        let [[a, c], [d, e]] = point.map(&mut coefficient);
        ctx.finish_words([a, c, d, e]);
    } else {
        let [(x, y), (u, v)] = point.map(|x| b.apply(split, (x, 512)));
        let mut words = Vec::with_capacity(8);
        for value in [x, y, u, v] {
            let (lo, hi) = b.apply(split, (value, 256));
            words.extend([hi, lo].map(|v| b.apply(swap_bytes, v)));
        }
        ctx.finish_words::<8>(words.try_into().unwrap());
    }
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn g1add<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    add(Context::receive(b), false);
    b.wtns_return([]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn g2add<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    add(Context::receive(b), true);
    b.wtns_return([]);
}

fn add<C: OpcodeRunner>(mut ctx: Context<C>, g2: bool) {
    let len = ctx.calldata().byte_len();
    let size = ctx.b.constant(256, &[if g2 { 512 } else { 256 }, 0, 0, 0]);
    let ok = equals(ctx.b, len, size);
    let fee = ctx.b.constant(32, &[if g2 { 600 } else { 375 }]);
    if !ctx.b.branch(ok) || !ctx.try_charge(fee) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let words = if g2 {
        ctx.input_words::<16>().to_vec()
    } else {
        ctx.input_words::<8>().to_vec()
    };
    let (left, right) = words.split_at(words.len() / 2);
    let [a, c] = [left, right].map(|w| decode(ctx.b, w));
    let curve = group(ctx.b, g2);
    let [first, second] = [a, c].map(|q| curve.valid(&mut ctx, q));
    let valid = ctx.b.and(first, second);
    if !ctx.b.branch(valid) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let q = curve.add(&mut ctx, a, c);
    finish(ctx, q);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn g1msm<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    msm(Context::receive(b), false);
    b.wtns_return([]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn g2msm<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    msm(Context::receive(b), true);
    b.wtns_return([]);
}

fn msm<C: OpcodeRunner>(mut ctx: Context<C>, g2: bool) {
    let length = ctx.calldata().byte_len();
    let Some(n) = batch::count(ctx.b, length, if g2 { 288 } else { 160 }, false) else {
        return C::exit(ctx, Outcome::Fault, None);
    };
    let cost = batch::msm_fee(ctx.b, n, g2);
    if !ctx.try_charge(cost) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let [_, a, c, d] = ctx.hot.pack(ctx.b);
    let bits = if g2 { 1024 } else { 512 };
    let point = zero(ctx.b, bits);
    let start = zero(ctx.b, 26);
    let worker = if g2 { id!(g2_step) } else { id!(g1_step) };
    let [ok, x, y] = ctx.call_clocked(worker, &[a, c, d, start, n, point, point], [1, bits, bits]);
    if !ctx.b.branch(ok) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    finish(ctx, [x, y]);
}

#[component(wtns_inputs=[64,64,59,26,20,512,512,64,40])]
pub fn g1_step<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    step(b, false);
}
#[component(wtns_inputs=[64,64,59,26,20,1024,1024,64,40])]
pub fn g2_step<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    step(b, true);
}

pub(super) fn multiply<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    curve: Curve,
    point: Point,
    k: Wire,
    z: Wire,
    empty: Wire,
) -> Point {
    curve.linear(call, k, point, z, [empty; 2])
}

fn step<C: OpcodeRunner>(b: &mut Builder<C>, g2: bool) {
    let [a, c, d, start, n, x, y] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let mut words = Vec::new();
    call.with_memory([a, c, d], |ctx| {
        words = if g2 {
            ctx.input_at::<9>(start).to_vec()
        } else {
            ctx.input_at::<5>(start).to_vec()
        };
    });
    let k = words.pop().unwrap();
    let point = decode(call.b, &words);
    let bits = x.bits();
    let z = zero(call.b, 256);
    let empty = zero(call.b, bits);
    let failed = [zero(call.b, 1), empty, empty];
    let curve = group(call.b, g2);
    let valid = curve.valid(&mut call, point);
    if !call.b.branch(valid) {
        return call.reply(failed);
    }
    let identity = infinity(call.b, point);
    let [x, y] = if call.b.branch(identity) {
        [x, y]
    } else {
        let order = call.b.constant(256, &ORDER);
        let test = multiply(&mut call, curve, point, order, z, empty);
        let valid = infinity(call.b, test);
        if !call.b.branch(valid) {
            return call.reply(failed);
        }
        let term = multiply(&mut call, curve, point, k, z, empty);
        curve.add(&mut call, [x, y], term)
    };
    let one = call.b.constant(20, &[1]);
    let left = checked_sub(call.b, n, one);
    let last = is_zero(call.b, left);
    let again = call.b.apply(not, last);
    let size = call.b.constant(26, &[if g2 { 288 } else { 160 }]);
    let offset = checked_add(call.b, start, size);
    let exit = if g2 { id!(g2_done) } else { id!(g1_done) };
    let next = [a, c, d, offset, left, x, y];
    call.finish_loop(again, &next, (exit, &next), [1, bits, bits]);
}

#[component(wtns_inputs=[64,64,59,26,20,512,512,64,40])]
pub fn g1_done(b: &mut Builder) {
    done(b);
}
#[component(wtns_inputs=[64,64,59,26,20,1024,1024,64,40])]
pub fn g2_done(b: &mut Builder) {
    done(b);
}

fn done(b: &mut Builder<impl CallConvention>) {
    let ok = b.constant(1, &[1]);
    let result = [ok, b.wtns_input(5), b.wtns_input(6)];
    Clocked::receive(b).reply(result);
}
