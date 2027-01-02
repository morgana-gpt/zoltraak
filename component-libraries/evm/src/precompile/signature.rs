//! ECRECOVER (SEC 2 secp256k1) and P256VERIFY (EIP-7951).
//! All external inputs are big-endian 256-bit words. Invalid signatures
//! return an empty buffer. Gas failure is an exceptional halt.
use super::*;
use super::{
    curve::{Curve, Point, infinity},
    modular::{below, divide, minus, times},
};
use crate::{Clock, Clocked, Word, bytes::swap_bytes, keccak::Keccak256};
use rcs::dsl::build::{
    CallConvention, Dag, component_registry,
    helpers::{assert_equal, equals, require, zero},
    id,
};
use ruint::aliases::U256;

component_registry!(pub SIGNATURES: [ecrecover, recover, p256verify, verify]);

struct Parameters {
    p: Word,
    order: Word,
    gx: Word,
    gy: Word,
    constant: Word,
    minus_three: bool,
}
const SECP: Parameters = Parameters {
    p: [
        0xffff_fffe_ffff_fc2f,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
    ],
    order: [
        0xbfd2_5e8c_d036_4141,
        0xbaae_dce6_af48_a03b,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffff,
    ],
    gx: [
        0x59f2_815b_16f8_1798,
        0x029b_fcdb_2dce_28d9,
        0x55a0_6295_ce87_0b07,
        0x79be_667e_f9dc_bbac,
    ],
    gy: [
        0x9c47_d08f_fb10_d4b8,
        0xfd17_b448_a685_5419,
        0x5da4_fbfc_0e11_08a8,
        0x483a_da77_26a3_c465,
    ],
    constant: [
        0x0000_0000_0000_0007,
        0x0000_0000_0000_0000,
        0x0000_0000_0000_0000,
        0x0000_0000_0000_0000,
    ],
    minus_three: false,
};
const P256: Parameters = Parameters {
    p: [
        0xffff_ffff_ffff_ffff,
        0x0000_0000_ffff_ffff,
        0x0000_0000_0000_0000,
        0xffff_ffff_0000_0001,
    ],
    order: [
        0xf3b9_cac2_fc63_2551,
        0xbce6_faad_a717_9e84,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_0000_0000,
    ],
    gx: [
        0xf4a1_3945_d898_c296,
        0x7703_7d81_2deb_33a0,
        0xf8bc_e6e5_63a4_40f2,
        0x6b17_d1f2_e12c_4247,
    ],
    gy: [
        0xcbb6_4068_37bf_51f5,
        0x2bce_3357_6b31_5ece,
        0x8ee7_eb4a_7c0f_9e16,
        0x4fe3_42e2_fe1a_7f9b,
    ],
    constant: [
        0x3bce_3c3e_27d2_604b,
        0x651d_06b0_cc53_b0f6,
        0xb3eb_bd55_7698_86bc,
        0x5ac6_35d8_aa3a_93e7,
    ],
    minus_three: true,
};

impl Parameters {
    fn bind(&self, b: &mut Builder<impl Config>) -> (Curve, Wire, Point) {
        let [p, constant, n, x, y] = [self.p, self.constant, self.order, self.gx, self.gy]
            .map(|value| b.constant(256, &value));
        let minus_three = b.constant(1, &[self.minus_three as u64]);
        (
            Curve {
                p,
                minus_three,
                constant,
            },
            n,
            [x, y],
        )
    }
}

fn in_range(b: &mut Builder<impl Config>, r: Wire, s: Wire, n: Wire) -> Wire {
    let z = zero(b, 256);
    let [a, c] = [r, s].map(|x| {
        let positive = below(b, z, x);
        let canonical = below(b, x, n);
        b.and(positive, canonical)
    });
    b.and(a, c)
}

// Both subgroup orders exceed 2^255. One subtraction reduces any word.
fn reduce(b: &mut Builder<impl Config>, x: Wire, n: Wire) -> Wire {
    let (diff, short) = overflowing_sub(b, x, n);
    select(b, short, x, diff)
}

#[doc(hidden)]
#[advice(pure)]
pub fn root_hint(t: U<256>) -> U<256> {
    let p = U256::from_limbs(SECP.p);
    let exp = (p + U256::from(1)) >> 2;
    let root = U256::from_limbs(t.words()).pow_mod(exp, p);
    U::from_words(root.into_limbs())
}

// p = 3 mod 4. For t != 0 exactly one of t and -t has a square root.
// The invalid path therefore also needs a witness. Zero is a square.
fn lift(b: &mut Builder<impl CallConvention>, curve: Curve, x: Wire, parity: Wire) -> (Wire, Wire) {
    let p = curve.p;
    let t = curve.rhs(b, x);
    let [root] = root_hint::apply(b, [t]);
    let y = b.to_wtns(root);
    let canonical = below(b, y, p);
    require(b, canonical);
    let square = times(b, y, y, p);
    let ok = equals(b, square, t);
    let z = zero(b, 256);
    let negative = minus(b, z, t, p);
    let wanted = select(b, ok, t, negative);
    assert_equal(b, square, wanted);
    let low = b.apply(split, (y, 1)).0;
    let flip = b.apply(xor, (low, parity));
    let opposite = minus(b, z, y, p);
    let y = select(b, flip, opposite, y);
    let actual = b.apply(split, (y, 1)).0;
    let matches = equals(b, parity, actual);
    (b.and(ok, matches), y)
}

/// EIP-2 and EIP-7702. Signer recovery separately excludes s = 0.
pub fn low_s(b: &mut Builder<impl Config>, s: Wire) -> Wire {
    let order = b.constant(256, &SECP.order);
    let half = b.apply(shift_down, (order, 1));
    let high = below(b, half, s);
    b.apply(not, high)
}

/// Common signer recovery for transactions, authorization lists and the
/// ECRECOVER precompile. The caller applies any low-s policy separately.
/// The result is a success bit and 160-bit address, zero on failure.
pub fn signer<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    digest: Wire,
    parity: Wire,
    r: Wire,
    s: Wire,
) -> [Wire; 2] {
    call.call_clocked(id!(recover), &[digest, parity, r, s], [1, 160])
}

#[component(wtns_inputs=[256,1,256,256,64,40])]
pub fn recover(b: &mut Builder) {
    let [hash, parity, r, s] = std::array::from_fn(|i| b.wtns_input(i));
    let (curve, n, g) = SECP.bind(b);
    let mut call = Clocked::receive(b);
    let valid = in_range(call.b, r, s, n);
    let failed = [zero(call.b, 1), zero(call.b, 160)];
    if !call.b.branch(valid) {
        return call.reply(failed);
    }
    let (ok, y) = lift(call.b, curve, r, parity);
    if !call.b.branch(ok) {
        return call.reply(failed);
    }
    // Q = (s/r) R + (-hash/r) G.
    let b = &mut *call.b;
    let hash = reduce(b, hash, n);
    let z = zero(b, 256);
    let neg = minus(b, z, hash, n);
    let a = divide(b, neg, r, n);
    let d = divide(b, s, r, n);
    let q = curve.linear(&mut call, a, g, d, [r, y]);
    let empty = infinity(call.b, q);
    if call.b.branch(empty) {
        return call.reply(failed);
    }
    let b = &mut *call.b;
    let words = q.map(|w| b.apply(swap_bytes, w));
    let mut hash = Keccak256::new(b);
    let len = b.constant(32, &[64]);
    hash.update_words(b, &words, len);
    let digest = hash.finish_stack(b);
    let address = b.apply(split, (digest, 160)).0;
    let yes = b.constant(1, &[1]);
    call.reply([yes, address]);
}

#[component(wtns_inputs=[256,256,256,256,256,64,40])]
pub fn verify(b: &mut Builder) {
    let [hash, r, s, x, y] = std::array::from_fn(|i| b.wtns_input(i));
    let (curve, n, g) = P256.bind(b);
    let valid = in_range(b, r, s, n);
    let empty = infinity(b, [x, y]);
    let finite = b.apply(not, empty);
    let allowed = b.and(valid, finite);
    let failed = [zero(b, 1)];
    let mut call = Clocked::receive(b);
    if !call.b.branch(allowed) {
        return call.reply(failed);
    }
    let valid = curve.valid(&mut call, [x, y]);
    if !call.b.branch(valid) {
        return call.reply(failed);
    }
    let hash = reduce(call.b, hash, n);
    let a = divide(call.b, hash, s, n);
    let d = divide(call.b, r, s, n);
    let q = curve.linear(&mut call, a, g, d, [x, y]);
    let empty = infinity(call.b, q);
    let finite = call.b.apply(not, empty);
    let reduced = reduce(call.b, q[0], n);
    let matches = equals(call.b, reduced, r);
    let ok = call.b.and(finite, matches);
    call.reply([ok]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn ecrecover<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), true);
    b.wtns_return([]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn p256verify<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), false);
    b.wtns_return([]);
}

fn run<C: OpcodeRunner>(mut ctx: Context<C>, recover_key: bool) {
    let fee = ctx.b.constant(32, &[if recover_key { 3000 } else { 6900 }]);
    if !ctx.try_charge(fee) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let (ok, value) = if recover_key {
        let [message, v, r, s] = ctx.input_words();
        let [v27, v28] = [27, 28].map(|i| {
            let k = ctx.b.constant(256, &[i, 0, 0, 0]);
            equals(ctx.b, v, k)
        });
        let valid = ctx.b.apply(xor, (v27, v28));
        if !ctx.b.branch(valid) {
            return C::exit(ctx, Outcome::Success, None);
        }
        let [ok, address] = signer(&mut ctx, message, v28, r, s);
        (ok, ctx.b.apply(zero_ext_high, (address, 256)))
    } else {
        let len = ctx.calldata().byte_len();
        let size = ctx.b.constant(256, &[160, 0, 0, 0]);
        let valid = equals(ctx.b, len, size);
        if !ctx.b.branch(valid) {
            return C::exit(ctx, Outcome::Success, None);
        }
        let args = ctx.input_words::<5>();
        let [ok] = ctx.call_clocked(id!(verify), &args, [1]);
        (ok, ctx.b.constant(256, &[1, 0, 0, 0]))
    };
    if ctx.b.branch(ok) {
        let raw = ctx.b.apply(swap_bytes, value);
        ctx.finish_words([raw]);
    } else {
        C::exit(ctx, Outcome::Success, None);
    }
}
