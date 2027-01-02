//! Exact double-width products from 256-bit leaves. A power uses the
//! smallest power-of-two number of limbs containing both base and modulus.
//! Only a word boundary carries the still-unread part of a long exponent.
use super::*;
use crate::{
    opcodes::{division, word::leading_zeros_and_exp_cost},
    precompile::modular,
};
use rcs::dsl::build::custom::mul256;

component_registry!(pub ARITHMETIC: [
    power, ...w256::STEPS, ...w512::STEPS, ...w1024::STEPS, ...w2048::STEPS,
    ...w4096::STEPS, ...w8192::STEPS
]);

// The hint can nominate a larger size without changing the relation.
// Both high parts must be zero in the selected size.
#[doc(hidden)]
#[advice(pure)]
pub fn fits(x: U<8192>, y: U<8192>, words: u64) -> U<1> {
    let start = words as usize;
    let ok = [x, y]
        .into_iter()
        .all(|v| v.words()[start..].iter().all(|&w| w == 0));
    U::from_words([ok as u64])
}

#[component(wtns_inputs=[8192,8192,8192,64,40])]
pub fn power(b: &mut Builder) {
    let [base, exp, p] = std::array::from_fn(|i| b.wtns_input(i));
    let high = b.apply(split, (p, 1)).1;
    let trivial = is_zero(b, high);
    if b.branch(trivial) {
        let z = zero(b, MAX_BITS);
        return Clocked::receive(b).reply([z]);
    }
    for (bits, residue, word) in [
        (256, id!(w256::residue), id!(w256::word)),
        (512, id!(w512::residue), id!(w512::word)),
        (1024, id!(w1024::residue), id!(w1024::word)),
        (2048, id!(w2048::residue), id!(w2048::word)),
        (4096, id!(w4096::residue), id!(w4096::word)),
        (8192, id!(w8192::residue), id!(w8192::word)),
    ] {
        let (base, p) = if bits == MAX_BITS {
            (base, p)
        } else {
            let limbs = b.constant(64, &[(bits / 64) as u64]);
            let [short] = fits::apply(b, [base, p, limbs]);
            if !b.decide(short) {
                continue;
            }
            (checked_narrow(b, base, bits), checked_narrow(b, p, bits))
        };
        let one = b.constant(1, &[1]);
        let one = b.apply(zero_ext_high, (one, bits));
        let mut call = Clocked::receive(b);
        // Reduce the unrestricted base before the first squaring. Since
        // p >= 2, the other factor 1 is already a canonical residue.
        let [base] = call.b.call_sync(residue, &[base, one, p], [bits]);
        let [value] = call.call_clocked(word, &[one, base, p, exp], [bits]);
        let result = if bits == MAX_BITS {
            value
        } else {
            call.b.apply(zero_ext_high, (value, MAX_BITS))
        };
        return call.reply([result]);
    }
    unreachable!()
}

// Process low words first. The last word needs only its significant bits.
// In particular a zero exponent returns one without any bit iterations.
fn word_step(b: &mut Builder<impl CallConvention>, bit: Wire, exit: Wire) {
    let [acc, x, p, e] = std::array::from_fn(|i| b.wtns_input(i));
    let bits = p.bits();
    let (lo, hi) = b.apply(split, (e, 256));
    let last = is_zero(b, hi);
    let (clz, _) = leading_zeros_and_exp_cost(b, lo);
    let full = b.constant(9, &[256]);
    let significant = checked_sub(b, full, clz);
    let count = select(b, last, significant, full);
    let mut call = Clocked::receive(b);
    let [acc, x] = call.call_clocked(bit, &[acc, x, p, lo, count], [bits, bits]);
    let more = call.b.apply(not, last);
    let e = call.b.apply(zero_ext_high, (hi, MAX_BITS));
    let next = [acc, x, p, e];
    call.finish_loop(more, &next, (exit, &next), [bits]);
}

fn bit_step(b: &mut Builder<impl CallConvention>, residue: Wire, exit: Wire) {
    let [acc, x, p, e, n] = std::array::from_fn(|i| b.wtns_input(i));
    let bits = p.bits();
    let done = is_zero(b, n);
    if b.branch(done) {
        return Clocked::receive(b).reply([acc, x]);
    }
    let one = b.constant(9, &[1]);
    let left = checked_sub(b, n, one);
    let set = b.apply(split, (e, 1)).0;
    let e = b.apply(shift_down, (e, 1));
    let call = Clocked::receive(b);
    let [square] = call.b.call_sync(residue, &[x, x, p], [bits]);
    let result = if call.b.branch(set) {
        call.b.call_sync(residue, &[acc, x, p], [bits])[0]
    } else {
        acc
    };
    let last = is_zero(call.b, left);
    let more = call.b.apply(not, last);
    let next = [result, square, p, e, left];
    call.finish_loop(more, &next, (exit, &next), [bits, bits]);
}

// For base B=2^(N/2), xy = ll + B*(lh+hl) + B²*hh. The sum fits
// exactly 2N bits. Keep the low half-limb unchanged through both adds.
fn product_step(b: &mut Builder<impl CallConvention>, lower: Option<Wire>) {
    let [x, y] = std::array::from_fn(|i| b.wtns_input(i));
    let n = x.bits();
    let m = n / 2;
    let (a, d) = b.apply(split, (x, m));
    let (u, v) = b.apply(split, (y, m));
    let [ll, lh, hl, hh] = [(a, u), (a, v), (d, u), (d, v)].map(|(x, y)| {
        if let Some(lower) = lower {
            b.call_sync(lower, &[x, y], [n])[0]
        } else {
            let pair = b.mul256(id!(mul256), x, y);
            b.apply(join, pair)
        }
    });
    let (low, carry) = b.apply(split, (ll, m));
    let top = b.apply(join, (carry, hh));
    let mixed = overflowing_add(b, lh, hl);
    let mixed = b.apply(join, mixed);
    let mixed = b.apply(zero_ext_high, (mixed, n + m));
    let sum = checked_add(b, top, mixed);
    let full = b.apply(join, (low, sum));
    b.wtns_return([full]);
}

// Obtain a quotient for a double-width dividend. Work on the limbs to
// avoid putting every possible static width into the native interpreter.
#[doc(hidden)]
#[advice(recorded)]
pub fn wide_quotient<const N: usize, const M: usize>(n: U<N>, d: U<M>) -> U<M> {
    let mut dividend = n.words();
    let mut tmp = d.words();
    ruint::algorithms::div(dividend.as_mut(), tmp.as_mut());
    let words = tmp.as_mut();
    words.copy_from_slice(&dividend.as_ref()[..words.len()]);
    U::from_words(tmp)
}

// A canonical factor bounds the quotient by 2^N. All 2N product
// bits participate in the checked residual, including for even p.
fn residue_step(b: &mut Builder<impl CallConvention>, product: Wire) {
    let [x, y, p] = std::array::from_fn(|i| b.wtns_input(i));
    let n = p.bits();
    let [xy] = b.call_sync(product, &[x, y], [2 * n]);
    let [q] = wide_quotient::apply(b, [xy, p]);
    let q = b.to_wtns(q);
    let [qp] = b.call_sync(product, &[q, p], [2 * n]);
    let (lo, hi) = b.apply(split, (qp, n));
    let r = division::checked_residual(b, xy, [lo, hi], p);
    b.wtns_return([r]);
}

macro_rules! steps {
    ($n:literal) => {
        #[component(wtns_inputs=[$n,$n,$n,8192,64,40])]
        pub fn word(b: &mut Builder) {
            word_step(b, id!(bit), id!(word_done));
        }
        #[component(wtns_inputs=[$n,$n,$n,8192,64,40])]
        pub fn word_done(b: &mut Builder) {
            let result = b.wtns_input(0);
            Clocked::receive(b).reply([result]);
        }
        #[component(wtns_inputs=[$n,$n,$n,256,9,64,40])]
        pub fn bit(b: &mut Builder) {
            bit_step(b, id!(residue), id!(bit_done));
        }
        #[component(wtns_inputs=[$n,$n,$n,256,9,64,40])]
        pub fn bit_done(b: &mut Builder) {
            let result = [b.wtns_input(0), b.wtns_input(1)];
            Clocked::receive(b).reply(result);
        }
    };
}

pub mod w256 {
    use super::*;
    component_registry!(pub STEPS:[word,word_done,bit,bit_done,residue]);
    steps!(256);
    #[component(wtns_inputs=[256,256,256])]
    pub fn residue(b: &mut Builder) {
        let [x, y, p] = std::array::from_fn(|i| b.wtns_input(i));
        let value = modular::times(b, x, y, p);
        b.wtns_return([value]);
    }
}

macro_rules! wider{
    ($name:ident,$n:literal,$lower:expr)=>{
        pub mod $name{
            use super::*;
            component_registry!(pub STEPS:[word,word_done,bit,bit_done,product,residue]);
            steps!($n);
            #[component(wtns_inputs=[$n,$n])]
            pub fn product(b:&mut Builder){product_step(b,$lower);}
            #[component(wtns_inputs=[$n,$n,$n])]
            pub fn residue(b:&mut Builder){residue_step(b,id!(product));}
        }
    };
}
wider!(w512, 512, None);
wider!(w1024, 1024, Some(id!(w512::product)));
wider!(w2048, 2048, Some(id!(w1024::product)));
wider!(w4096, 4096, Some(id!(w2048::product)));
wider!(w8192, 8192, Some(id!(w4096::product)));
