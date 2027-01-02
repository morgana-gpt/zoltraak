//! EIP-197 and EIP-2537 use the same product check. Decode, validate
//! and accumulate each pair before one final exponentiation per batch.
//! The KZG verifier also uses the BLS12-381 product check.
use super::curve::{Curve, Point, infinity};
use super::*;
use crate::{TailOnly, bytes::swap_bytes};
use rcs::dsl::build::{
    CallConvention, Dag, component_registry,
    helpers::{is_zero, zero},
};

macro_rules! op {
    ($large:expr,$name:ident) => {
        if $large {
            id!(large::$name)
        } else {
            id!(small::$name)
        }
    };
}
mod constants;
mod exponent;
pub mod kzg;
mod miller;
mod tower;
use tower::Tower;

// Select the field at circuit construction. Only the widths differ
// between these two sets of workers. n bits per Fp coefficient, d per
// Fp² coordinate, t per Fp⁶ element and f per Fp¹² accumulator.
macro_rules! instance {
    ($name:ident,$large:literal,$n:literal,$d:literal,$t:literal,$f:literal) => {
        pub mod $name {
            use super::*;
            component_registry!(pub STEPS: [sum,diff,product6,product12,inverse,conjugate,frobenius,
                tangent,chord,miller_step,miller_done,power,power_done,check,batch_step,batch_done]);

            #[component(wtns_inputs=[$d,$d])]
            pub fn sum(b:&mut Builder){binary(b,$large,|t,x,y|modular::plus(t.b,x,y,t.p));}
            #[component(wtns_inputs=[$d,$d])]
            pub fn diff(b:&mut Builder){binary(b,$large,|t,x,y|modular::minus(t.b,x,y,t.p));}
            #[component(wtns_inputs=[$t,$t])]
            pub fn product6(b:&mut Builder){binary(b,$large,|t,x,y|t.product6(x,y));}
            #[component(wtns_inputs=[$f,$f])]
            pub fn product12(b:&mut Builder){binary(b,$large,|t,x,y|t.product12(x,y));}

            #[component(wtns_inputs=[$f])]
            pub fn inverse(b:&mut Builder){unary(b,$large,|t,x|t.inverse(x));}
            #[component(wtns_inputs=[$f])]
            pub fn conjugate(b:&mut Builder){unary(b,$large,|t,x|t.conjugate(x));}
            #[component(wtns_inputs=[$f])]
            pub fn frobenius(b:&mut Builder){unary(b,$large,|t,x|t.frobenius(x));}

            #[component(wtns_inputs=[$n,$n,$d,$d])]
            pub fn tangent(b:&mut Builder){miller::line(b,$large,true);}
            #[component(wtns_inputs=[$n,$n,$d,$d,$d,$d])]
            pub fn chord(b:&mut Builder){miller::line(b,$large,false);}
            const MILLER:[usize;10]=[$n,$n,$d,$d,$d,$d,$f,64,7,64];
            #[component(wtns_inputs=MILLER)]
            pub fn miller_step(b:&mut Builder){miller::step(b,$large);}
            #[component(wtns_inputs=MILLER)]
            pub fn miller_done(b:&mut Builder){miller::done(b,$large);}

            const POWER:[usize;5]=[$f,$f,64,7,64];
            #[component(wtns_inputs=POWER)]
            pub fn power(b:&mut Builder){exponent::step(b,$large);}
            #[component(wtns_inputs=POWER)]
            pub fn power_done(b:&mut Builder){exponent::done(b,$large);}
            #[component(wtns_inputs=[$f,64,40])]
            pub fn check(b:&mut Builder){exponent::check(b,$large);}

            const BATCH:[usize;8]=[64,64,59,26,20,$f,64,40];
            #[component(wtns_inputs=BATCH)]
            pub fn batch_step<C>(b:&mut Builder<C>) where C:OpcodeRunner {super::step(b,$large);}
            #[component(wtns_inputs=BATCH)]
            pub fn batch_done(b:&mut Builder){super::done(b,$large);}
        }
    }
}
instance!(small, false, 256, 512, 1536, 3072);
instance!(large, true, 512, 1024, 3072, 6144);

component_registry!(pub PAIRING:[bn_pairing,bls_pairing,...small::STEPS,...large::STEPS,
    ...curve::bn2::STEPS,modular::product_bn2]);

fn binary<C: CallConvention>(
    b: &mut Builder<C>,
    large: bool,
    f: impl FnOnce(&mut Tower<C>, Wire, Wire) -> Wire,
) {
    let [x, y] = std::array::from_fn(|i| b.wtns_input(i));
    let z = f(&mut Tower::new(b, large), x, y);
    b.wtns_return([z]);
}
fn unary<C: CallConvention>(
    b: &mut Builder<C>,
    large: bool,
    f: impl FnOnce(&mut Tower<C>, Wire) -> Wire,
) {
    let x = b.wtns_input(0);
    let z = f(&mut Tower::new(b, large), x);
    b.wtns_return([z]);
}

fn one(b: &mut Builder<impl Config>, bits: usize) -> Wire {
    let one = b.constant(1, &[1]);
    b.apply(zero_ext_high, (one, bits))
}

const BN_SEED: u64 = 4_965_661_367_192_848_881;
const BLS_SEED: u64 = 0xd201_0000_0001_0000;

fn digits(b: &mut Builder<impl Config>, number: u128) -> [Wire; 2] {
    // Use the leading one as the initial accumulator.
    let n = 127 - number.leading_zeros();
    assert!((1..=64).contains(&n));
    let flags = (number << (64 - n)) as u64;
    [b.constant(64, &[flags]), b.constant(7, &[n as u64])]
}

fn advance(b: &mut Builder<impl Config>, flags: Wire, n: Wire) -> [Wire; 3] {
    let one = b.constant(7, &[1]);
    let left = checked_sub(b, n, one);
    let done = is_zero(b, left);
    [b.apply(shift_up, (flags, 1)), left, b.apply(not, done)]
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn bn_pairing<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), false);
    b.wtns_return([]);
}
#[component(wtns_inputs=HOT_WIDTHS)]
pub fn bls_pairing<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), true);
    b.wtns_return([]);
}

fn run<C: OpcodeRunner>(mut ctx: Context<C>, large: bool) {
    let length = ctx.calldata().byte_len();
    let (size, base, each) = if large {
        (384, 37700, 32600)
    } else {
        (192, 45000, 34000)
    };
    let Some(n) = batch::count(ctx.b, length, size, !large) else {
        return C::exit(ctx, Outcome::Fault, None);
    };
    let unit = ctx.b.constant(20, &[each]);
    let work = mul(ctx.b, n, unit);
    let fixed = ctx.b.constant(40, &[base]);
    let total = checked_add(ctx.b, work, fixed);
    let (fee, over) = ctx.b.apply(split, (total, 32));
    let fits = is_zero(ctx.b, over);
    if !ctx.b.branch(fits) || !ctx.try_charge(fee) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let empty = is_zero(ctx.b, n);
    let answer = if !large && ctx.b.branch(empty) {
        ctx.b.constant(1, &[1])
    } else {
        let [_, a, c, d] = ctx.hot.pack(ctx.b);
        let start = zero(ctx.b, 26);
        let init = one(ctx.b, if large { 6144 } else { 3072 });
        let [valid, result] =
            ctx.call_clocked(op!(large, batch_step), &[a, c, d, start, n, init], [1, 1]);
        if !ctx.b.branch(valid) {
            return C::exit(ctx, Outcome::Fault, None);
        }
        result
    };
    let bit = ctx.b.apply(zero_ext_high, (answer, 256));
    let out = ctx.b.apply(swap_bytes, bit);
    ctx.finish_words([out]);
}

fn step<C: OpcodeRunner>(b: &mut Builder<C>, large: bool) {
    let [a, c, d, start, n, acc] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let mut words = Vec::new();
    call.with_memory([a, c, d], |ctx| {
        words = if large {
            ctx.input_at::<12>(start).to_vec()
        } else {
            ctx.input_at::<6>(start).to_vec()
        };
    });
    let b = &mut *call.b;
    let (p, q, g1, g2) = if large {
        (
            bls::decode(b, &words[..4]),
            bls::decode(b, &words[4..]),
            bls::group(b, false),
            bls::group(b, true),
        )
    } else {
        // EIP-197 encodes the imaginary part first.
        let q = [2, 4].map(|i| b.apply(join, (words[i + 1], words[i])));
        let g1 = bn254::group(b);
        let twist = Curve {
            constant: b.constant(512, &constants::BN_TWIST),
            ..g1
        };
        ([words[0], words[1]], q, g1, twist)
    };
    let fail = [zero(b, 1); 2];
    let order = b.constant(
        256,
        if large {
            &bls::ORDER
        } else {
            &constants::BN_ORDER
        },
    );
    let [p_ok, q_ok] = [g1.valid(&mut call, p), g2.valid(&mut call, q)];
    let valid = call.b.and(p_ok, q_ok);
    if !call.b.branch(valid) {
        return call.reply(fail);
    }
    // A neutral pair still has to validate the other point. BN254 G1
    // has cofactor one. All other groups need a subgroup check.
    if (large && !subgroup(&mut call, g1, p, order)) || !subgroup(&mut call, g2, q, order) {
        return call.reply(fail);
    }
    let acc = accumulate(&mut call, large, acc, p, q);
    let b = &mut *call.b;
    let unit = b.constant(20, &[1]);
    let left = checked_sub(b, n, unit);
    let last = is_zero(b, left);
    let again = b.apply(not, last);
    let size = b.constant(26, &[if large { 384 } else { 192 }]);
    let offset = checked_add(b, start, size);
    let next = [a, c, d, offset, left, acc];
    call.finish_loop(again, &next, (op!(large, batch_done), &next), [1, 1]);
}

fn subgroup(call: &mut Clocked<impl CallConvention>, g: Curve, p: Point, order: Wire) -> bool {
    let neutral = infinity(call.b, p);
    if call.b.branch(neutral) {
        return true;
    }
    let z = zero(call.b, 256);
    let empty = zero(call.b, p[0].bits());
    let test = bls::multiply(call, g, p, order, z, empty);
    let valid = infinity(call.b, test);
    call.b.branch(valid)
}

fn accumulate(
    call: &mut Clocked<impl CallConvention>,
    large: bool,
    acc: Wire,
    p: Point,
    q: Point,
) -> Wire {
    let [a, b] = [p, q].map(|t| infinity(call.b, t));
    let active = call.b.apply(not, a);
    let finite = call.b.apply(not, b);
    let both = call.b.and(active, finite);
    if !call.b.branch(both) {
        return acc;
    }
    let k = if large {
        BLS_SEED as u128
    } else {
        6 * BN_SEED as u128 + 2
    };
    let [bits, n] = digits(call.b, k);
    let unit = one(call.b, acc.bits());
    let [x, y] = p;
    let [u, v] = q;
    let [f] = call.call_tail_only(
        op!(large, miller_step),
        &[x, y, u, v, u, v, unit, bits, n],
        [acc.bits()],
    );
    Tower::new(call.b, large).mul12(acc, f)
}

fn done(b: &mut Builder<impl CallConvention>, large: bool) {
    let acc = b.wtns_input(5);
    let ok = b.constant(1, &[1]);
    let mut call = Clocked::receive(b);
    let [answer] = call.call_clocked(op!(large, check), &[acc], [1]);
    call.reply([ok, answer]);
}
