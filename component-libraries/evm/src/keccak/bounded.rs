//! Hash a complete, bounded byte string with a fresh sponge. Unroll only
//! whole 136-byte rate blocks. The final block always contains the suffix,
//! including when the input length is an exact multiple of the rate.
use super::*;
use rcs::dsl::build::{
    U, affine,
    helpers::{assert_equal, zero},
    uint::{Storage, Width},
};

#[affine]
pub fn byte_bits<const N: usize, const M: usize>(x: U<N>, #[constant] bit: usize) -> U<M> {
    let mut out = <Width<M> as Storage>::zero();
    for j in 0..N.min(M / 8) {
        out.as_mut()[j / 8] |= (x.bit(j) as u64) << (8 * (j % 8) + bit);
    }
    U::from_words(out)
}
// XOR of byte-prefix masks indexed by the input bits. The caller supplies a one-hot index.
#[affine]
pub fn prefix_mask<const M: usize>(x: U<256>) -> U<M> {
    let mut out = <Width<M> as Storage>::zero();
    let mut byte = 0u64;
    for i in (0..136).rev() {
        out.as_mut()[i / 8] |= byte << (8 * (i % 8));
        byte ^= (x.bit(i) as u64) * 255;
    }
    U::from_words(out)
}

pub(crate) fn position(b: &mut Builder<impl Config>, x: Wire, n: usize) -> Wire {
    let mut hot = b.constant(1, &[1]);
    for bit in 0..n {
        let f = b.apply(broadcast, (x, bit, hot.bits()));
        let hi = b.and(f, hot);
        let lo = b.apply(xor, (hot, hi));
        hot = b.apply(join, (lo, hi));
    }
    hot
}
fn permute(b: &mut Builder<impl Config>, s: Wire, block: Wire) -> Wire {
    let x = mix(b, s, block);
    b.keccak_f(id!(keccak), x)
}
pub(crate) fn hash(b: &mut Builder<impl CallConvention>, mut data: Wire, mut len: Wire) -> Wire {
    assert!(data.bits().is_multiple_of(8) && data.bits() / 8 <= u16::MAX as usize);
    let capacity = b.constant(16, &[(data.bits() / 8) as u64]);
    at_most(b, len, capacity);
    let rate = b.constant(16, &[136]);
    let mut s = zero(b, 1600);
    while data.bits() >= 1088 {
        let (next, short) = overflowing_sub(b, len, rate);
        if b.branch(short) {
            break;
        }
        let block = if data.bits() == 1088 {
            data
        } else {
            b.apply(split, (data, 1088)).0
        };
        s = permute(b, s, block);
        len = next;
        data = if data.bits() == 1088 {
            zero(b, 8)
        } else {
            b.apply(split, (data, 1088)).1
        };
    }
    if data.bits() > 1088 {
        let (chunk, rest) = b.apply(split, (data, 1088));
        let z = zero(b, rest.bits());
        assert_equal(b, rest, z);
        data = chunk;
    }
    let tail = if data.bits() == 1088 {
        data
    } else {
        b.apply(zero_ext_high, (data, 1088))
    };
    // len < 136 follows from the capacity check and the checked rate branches.
    let pos = position(b, len, 8);
    let mask = b.apply(prefix_mask, (pos, 1088));
    b.assert_and(tail, mask, tail);
    let one = b.apply(byte_bits, (pos, 0, 1088));
    let x = b.apply(xor, (tail, one));
    let mut last = [0u64; 17];
    last[16] = 1 << 63;
    let end = b.constant(1088, &last);
    let x = b.apply(xor, (x, end));
    let out = permute(b, s, x);
    b.apply(split, (out, 256)).0
}

/// A single-rate preimage of known size only needs constant padding.
pub(crate) fn fixed(b: &mut Builder<impl Config>, data: Wire) -> Wire {
    assert!(data.bits().is_multiple_of(8) && data.bits() < 1088);
    let mut padding = [0; 17];
    padding[data.bits() / 64] = 1 << (data.bits() % 64);
    padding[16] |= 1 << 63;
    let pad = b.constant(1088, &padding);
    let data = b.apply(zero_ext_high, (data, 1088));
    let block = b.apply(xor, (data, pad));
    let init = zero(b, 1600);
    let out = permute(b, init, block);
    b.apply(split, (out, 256)).0
}
