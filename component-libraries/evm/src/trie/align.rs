//! Concatenate the 16 RLP fields in a balanced tree. At each merge the
//! left half has m fields of at most 33 bytes. Split its length into
//! q*m + r. A small shift handles r, then every m-th byte of the right
//! half moves by q. All levels share the same 34 checked offsets.
use super::*;
use crate::bytes::write::place;
use rcs::dsl::build::{
    affine,
    uint::{Storage, Width},
};

#[affine]
pub fn gather<const N: usize>(x: U<N>, #[constant] lane: usize) -> U<272> {
    let mut out = [0; 5];
    let w = x.words();
    let stride = N / 272;
    for j in 0..34 {
        let i = j * stride + lane;
        out[j / 8] |= ((w.as_ref()[i / 8] >> (8 * (i % 8))) & 255) << (8 * (j % 8));
    }
    U::<272>::from_words(out)
}
#[affine]
pub fn scatter<const N: usize>(x: U<528>, #[constant] lane: usize) -> U<N> {
    let mut out = <Width<N> as Storage>::zero();
    let w = x.words();
    let stride = N / 528;
    for j in 0..66 {
        let i = j * stride + lane;
        out.as_mut()[i / 8] |= ((w[j / 8] >> (8 * (j % 8))) & 255) << (8 * (i % 8));
    }
    U::from_words(out)
}

// The same 34 layouts cover every level. The full offset is checked.
#[component(wtns_inputs=[6,272])]
pub fn slide(b: &mut Builder) {
    let q = b.wtns_input(0);
    let mut step = 0;
    for bit in (0..6).rev() {
        if step >= 32 && bit > 0 {
            continue;
        }
        let flag = b.apply(broadcast, (q, bit, 1));
        if b.decide(flag) {
            step |= 1 << bit;
        }
    }
    let actual = b.constant(6, &[step as u64]);
    equal(b, q, actual);
    let data = b.apply(zero_ext_high, (b.wtns_input(1), 528));
    let out = b.apply(shift_up, (data, step * 8));
    b.wtns_return([out]);
}

// Shift by d = q*m + r. m is 1, 2, 4 or 8. The residual is at most 7.
fn route(b: &mut Builder<impl CallConvention>, mut data: Wire, n: Wire, m: usize) -> Wire {
    debug_assert!(m.is_power_of_two() && data.bits() == 264 * m);
    let bits = m.ilog2() as usize;
    if bits != 0 {
        let residual = resize(b, n, bits);
        data = place(b, data, residual);
    }
    data = resize(b, data, m * 272);
    let q = b.apply(shift_down, (n, bits));
    let q = resize(b, q, 6);
    let mut full = zero(b, 528 * m);
    for i in 0..m {
        let input = b.apply(gather, (data, i));
        let [out] = b.call_sync(id!(slide), &[q, input], [528]);
        let lane = b.apply(scatter, (out, i, 528 * m));
        full = b.apply(xor, (full, lane));
    }
    full
}

fn pack(b: &mut Builder<impl CallConvention>, items: &[Bytes]) -> Bytes {
    if items.len() == 1 {
        return items[0];
    }
    let m = items.len() / 2;
    let Bytes(a, n) = pack(b, &items[..m]);
    let Bytes(c, k) = pack(b, &items[m..]);
    let right = route(b, c, n, m);
    let left = resize(b, a, right.bits());
    Bytes(b.apply(xor, (left, right)), checked_add(b, n, k))
}

// The 17th field is always the empty string. Insert 0x80 at the
// constrained length instead of shifting a byte across the whole branch.
pub(super) fn payload(b: &mut Builder<impl CallConvention>, fields: [Bytes; 16]) -> Bytes {
    let Bytes(data, len) = pack(b, &fields);
    let pos = crate::keccak::bounded::position(b, len, 10);
    let end = b.apply(crate::keccak::bounded::byte_bits, (pos, 7, 529 * 8));
    let padded = resize(b, data, 529 * 8);
    Bytes(b.apply(xor, (padded, end)), bump(b, len))
}
