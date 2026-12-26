//! Concatenate the 16 RLP fields in a balanced tree. At each merge the
//! left half has m fields of at most 33 bytes and possibly a list
//! header of at most 3 bytes. Split its length into q*m + r. A small
//! shift handles r, then every m-th byte of the right half moves by q.
//! All levels share the same 37 checked offsets.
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
pub fn scatter<const N: usize>(x: U<552>, #[constant] lane: usize) -> U<N> {
    let mut out = <Width<N> as Storage>::zero();
    let w = x.words();
    let stride = N / 552;
    for j in 0..69 {
        let i = j * stride + lane;
        out.as_mut()[i / 8] |= ((w[j / 8] >> (8 * (j % 8))) & 255) << (8 * (i % 8));
    }
    U::from_words(out)
}

// The first field can have a three-byte header, so q <= 36. A pair
// can include the header or the final byte, never both, and fits in
// 2*33 + 3 = 69 bytes. Larger groups need at most 66 + ceil(4/m)
// bytes per column, which also fits.
#[component(wtns_inputs=[6,272])]
pub fn slide(b: &mut Builder) {
    let q = b.wtns_input(0);
    let mut step = 0;
    for bit in (0..6).rev() {
        if step + (1 << bit) > 36 {
            continue;
        }
        let flag = b.apply(broadcast, (q, bit, 1));
        if b.decide(flag) {
            step |= 1 << bit;
        }
    }
    let actual = b.constant(6, &[step as u64]);
    equal(b, q, actual);
    let data = b.apply(zero_ext_high, (b.wtns_input(1), 552));
    let out = b.apply(shift_up, (data, step * 8));
    b.wtns_return([out]);
}

// The right half can include the final byte. After the residual shift
// it occupies at most 33*m + 1 + (m-1) = 34*m bytes.
fn route(b: &mut Builder<impl CallConvention>, mut data: Wire, n: Wire, m: usize) -> Wire {
    debug_assert!(m.is_power_of_two() && data.bits() <= 264 * m + 8);
    let bits = m.ilog2() as usize;
    if bits != 0 {
        let residual = resize(b, n, bits);
        data = place(b, data, residual);
    }
    data = resize(b, data, m * 272);
    let q = b.apply(shift_down, (n, bits));
    let q = resize(b, q, 6);
    let mut full = zero(b, 552 * m);
    for i in 0..m {
        let input = b.apply(gather, (data, i));
        let [out] = b.call_sync(id!(slide), &[q, input], [552]);
        let lane = b.apply(scatter, (out, i, 552 * m));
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
    let width = a.bits() + c.bits();
    let right = resize(b, right, width);
    let left = resize(b, a, width);
    Bytes(b.apply(xor, (left, right)), checked_add(b, n, k))
}

// Attach the framing bytes before merging. Only the first child needs
// to move by the header length. The last field is always the empty string.
pub(super) fn encode_branch(
    b: &mut Builder<impl CallConvention>,
    mut fields: [Bytes; 16],
) -> Bytes {
    let one = num(b, 1);
    let len = fields.iter().fold(one, |n, x| checked_add(b, n, x.1));
    let prefix = header(b, len, None);
    fields[0] = append(b, prefix, fields[0]);
    let Bytes(data, len) = fields[15];
    let pos = crate::keccak::bounded::position(b, len, 6);
    let end = b.apply(crate::keccak::bounded::byte_bits, (pos, 7, 272));
    let padded = resize(b, data, 272);
    fields[15] = Bytes(b.apply(xor, (padded, end)), bump(b, len));
    pack(b, &fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slide_accepts_only_its_full_offset() {
        let program = component_registry!(slide)
            .target(slide::ID)
            .build(&crate::Evm)
            .unwrap();
        let paths = program.paths(program.root);
        assert_eq!(paths.len(), 37);
        for (step, &id) in paths.iter().enumerate() {
            let path = &program.components[id];
            for q in 0..64 {
                let w = path.reference(&[&[q], &[0; 5]]);
                assert_eq!(path.satisfies(&w), step == q as usize);
            }
        }
    }

    #[test]
    fn columns_preserve_every_offset_and_trailing_byte() {
        fn check<const N: usize, const M: usize>()
        where
            Width<N>: Storage,
            Width<M>: Storage,
        {
            let m = N / 272;
            // Inline children can put the left boundary at any byte. Fill
            // every available right byte, including the final 0x80 when
            // the rightmost group is present.
            for n in m..=33 * m + 3 {
                let end = m == 8 || n <= 33 * m;
                let mut words = Width::<N>::zero();
                for i in 0..33 * m + usize::from(end) {
                    let byte = if i == 33 * m {
                        0x80
                    } else {
                        (i % 255 + 1) as u64
                    };
                    words.as_mut()[i / 8] |= byte << (8 * (i % 8));
                }
                let data = U::<N>::from_words(words);
                let residual = data << (8 * (n % m));
                let mut actual = U::<M>::from_words(Width::<M>::zero());
                for lane in 0..m {
                    let column = gather::native(residual, lane);
                    let shifted = column.extend::<552>() << (8 * (n / m));
                    actual = actual ^ scatter::native::<M>(shifted, lane);
                }
                let expected = data.extend::<M>() << (8 * n);
                assert_eq!(actual, expected, "m={m} n={n}");
            }
        }
        check::<272, 552>();
        check::<544, 1104>();
        check::<1088, 2208>();
        check::<2176, 4416>();
    }
}
