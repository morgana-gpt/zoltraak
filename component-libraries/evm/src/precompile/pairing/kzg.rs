//! EIP-4844 point evaluation. The compressed points are G1 elements
//! (including the canonical infinity). They use lexicographic sign,
//! unlike the parity convention of the hash-to-curve map.
use super::constants::{G1, G2, S_G2};
use super::*;

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn evaluate<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b));
    b.wtns_return([]);
}

fn run<C: OpcodeRunner>(mut ctx: Context<C>) {
    let len = ctx.calldata().byte_len();
    let required = ctx.b.constant(256, &[192, 0, 0, 0]);
    let correct = equals(ctx.b, len, required);
    let gas = ctx.b.constant(32, &[50000]);
    if !ctx.b.branch(correct) || !ctx.try_charge(gas) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let [hash, z, y, high, middle, low] = ctx.input_words();
    let order = ctx.b.constant(256, &bls::ORDER);
    let [a, b] = [z, y].map(|t| modular::below(ctx.b, t, order));
    let canonical = ctx.b.and(a, b);
    if !ctx.b.branch(canonical) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let (head, tail) = ctx.b.apply(split, (middle, 128));
    let commitment = ctx.b.apply(join, (tail, high));
    let proof = ctx.b.apply(join, (low, head));
    let raw = ctx.b.apply(swap_bytes, high);
    let tail = ctx.b.apply(swap_bytes, middle);
    let tail = ctx.b.apply(split, (tail, 128)).0;
    let bytes = ctx.b.apply(join, (raw, tail));
    let expected = digest::versioned_hash(&mut ctx, bytes);
    let matches = equals(ctx.b, hash, expected);
    if !ctx.b.branch(matches) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let [valid] = ctx.call_clocked(id!(verify), &[commitment, z, y, proof], [1]);
    if !ctx.b.branch(valid) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let count = ctx.b.constant(256, &[4096, 0, 0, 0]);
    let out = [count, order].map(|n| ctx.b.apply(swap_bytes, n));
    ctx.finish_words(out);
}

#[component(wtns_inputs=[384,64,40])]
pub fn decompress(b: &mut Builder) {
    let compressed = b.wtns_input(0);
    let mut call = Clocked::receive(b);
    let b = &mut *call.b;
    let z = zero(b, 512);
    let fail = [zero(b, 1), z, z];
    let (raw, flags) = b.apply(split, (compressed, 381));
    let x = b.apply(zero_ext_high, (raw, 512));
    let (sign, form) = b.apply(split, (flags, 1));
    let tag = b.constant(2, &[2]);
    let finite = equals(b, form, tag);
    if !b.branch(finite) {
        let empty = b.constant(3, &[6]);
        let inf = equals(b, flags, empty);
        let clear = is_zero(b, x);
        let valid = b.and(inf, clear);
        return call.reply([valid, z, z]);
    }
    let curve = bls::group(b, false);
    let valid = modular::below(b, x, curve.p);
    if !b.branch(valid) {
        return call.reply(fail);
    }
    let rhs = curve.rhs(b, x);
    // -1 is a non-square since p ≡ 3 (mod 4).
    let unit = one(b, 512);
    let minus_one = modular::minus(b, z, unit, curve.p);
    let Some(y) = bls::map::try_root(b, rhs, minus_one, curve.p) else {
        return call.reply(fail);
    };
    let negative = modular::minus(b, z, y, curve.p);
    let high = modular::below(b, negative, y);
    let flip = b.apply(xor, (sign, high));
    let y = select(b, flip, negative, y);
    let order = b.constant(256, &bls::ORDER);
    if !subgroup(&mut call, curve, [x, y], order) {
        return call.reply(fail);
    }
    let ok = call.b.constant(1, &[1]);
    call.reply([ok, x, y]);
}

#[component(wtns_inputs=[384,256,256,384,64,40])]
pub fn verify(b: &mut Builder) {
    let [commitment, z, y, proof] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let [c, x1, y1] = call.call_clocked(id!(decompress), &[commitment], [1, 512, 512]);
    let [p, x2, y2] = call.call_clocked(id!(decompress), &[proof], [1, 512, 512]);
    let ok = call.b.and(c, p);
    if !call.b.branch(ok) {
        return call.reply([ok]);
    }

    // e(C - yG1 + zπ, G2) · e(-π, sG2) = 1. Moving zπ into G1
    // keeps both G2 arguments constant.
    let b = &mut *call.b;
    let g = bls::group(b, false);
    let generator = G1.map(|v| b.constant(512, &v));
    let minus_g = bls::map::negative(b, generator, g.p);
    let proof = [x2, y2];
    let minus_proof = bls::map::negative(b, proof, g.p);
    let [g2, s_g2] = [G2, S_G2].map(|coeffs| {
        let [a, c, d, e] = coeffs.map(|v| b.constant(512, &v));
        [b.apply(join, (a, c)), b.apply(join, (d, e))]
    });
    let term = g.linear(&mut call, y, minus_g, z, proof);
    let left = g.add(&mut call, [x1, y1], term);
    let init = one(call.b, 6144);
    let acc = accumulate(&mut call, true, init, left, g2);
    let acc = accumulate(&mut call, true, acc, minus_proof, s_g2);
    let [answer] = call.call_clocked(id!(large::check), &[acc], [1]);
    call.reply([answer]);
}
