//! Concatenate the 16 RLP fields in a balanced tree. At each merge the
//! left half has m fields of at most 33 bytes and possibly a list
//! header of at most 3 bytes. Split its length into q*m + r. A small
//! shift handles r, then every m-th byte of the right half moves by q.
//! All levels share the same 37 checked offsets.
use super::*;
use crate::bytes::write::place;
use rcs::dsl::build::{
    affine,
    helpers::{assert_equal, zero},
    uint::{Storage, Width},
};

// Each stride in route divides eight. Pack or unpack one full word at a time so
// every byte in a given lane uses the same positions in every word.
#[affine]
pub fn gather<const N: usize>(x: U<N>, #[constant] lane: usize) -> U<272> {
    let stride = N / 272;
    if !matches!(stride, 1 | 2 | 4 | 8) || lane >= stride {
        // Keep the general byte map for callers outside the trie router.
        let mut out = [0; 5];
        let w = x.words();
        for j in 0..34 {
            let i = j * stride + lane;
            out[j / 8] |= ((w.as_ref()[i / 8] >> (8 * (i % 8))) & 255) << (8 * (j % 8));
        }
        return U::<272>::from_words(out);
    }
    let mut out = [[0u8; 8]; 5];
    let groups = out.as_flattened_mut().chunks_exact_mut(8 / stride);
    let words = x.words();
    for (word, group) in words.as_ref().iter().zip(groups) {
        let bytes = word.to_le_bytes();
        for (i, dst) in group.iter_mut().enumerate() {
            *dst = bytes[i * stride + lane];
        }
    }
    out.as_flattened_mut()[34..].fill(0);
    U::<272>::from_words(out.map(u64::from_le_bytes))
}
#[affine]
pub fn scatter<const N: usize>(x: U<552>, #[constant] lane: usize) -> U<N> {
    let stride = N / 552;
    if !matches!(stride, 1 | 2 | 4 | 8) || lane >= stride {
        let mut out = <Width<N> as Storage>::zero();
        let w = x.words();
        for j in 0..69 {
            let i = j * stride + lane;
            out.as_mut()[i / 8] |= ((w[j / 8] >> (8 * (j % 8))) & 255) << (8 * (i % 8));
        }
        return U::from_words(out);
    }
    let mut input = x.words().map(u64::to_le_bytes);
    input.as_flattened_mut()[69..].fill(0);
    let groups = input.as_flattened().chunks_exact(8 / stride);
    let mut out = <Width<N> as Storage>::zero();
    for (word, group) in out.as_mut().iter_mut().zip(groups) {
        let mut bytes = [0; 8];
        for (i, &src) in group.iter().enumerate() {
            bytes[i * stride + lane] = src;
        }
        *word = u64::from_le_bytes(bytes);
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
    assert_equal(b, q, actual);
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
    fields[15] = Bytes(b.apply(xor, (padded, end)), checked_increment(b, len));
    pack(b, &fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_match_every_input_bit_and_ignore_padding() {
        fn check<const N: usize, const M: usize>()
        where
            Width<N>: Storage,
            Width<M>: Storage,
        {
            let stride = N / 272;
            for lane in 0..stride {
                let zero = U::<N>::from_words(Width::<N>::zero());
                assert_eq!(gather::native(zero, lane).words(), [0; 5]);
                let zero = scatter::native::<M>(U::from_words([0; 9]), lane);
                assert_eq!(zero.words().as_ref(), Width::<M>::zero().as_ref());
                // Include unused bits in the native final words. The result
                // of each padding probe must be the all-zero vector.
                for bit in 0..N.next_multiple_of(64) {
                    let mut source = Width::<N>::zero();
                    source.as_mut()[bit / 64] = 1 << (bit % 64);
                    let mut expected = [0u64; 5];
                    if bit < N && (bit / 8) % stride == lane {
                        let pos = (bit / 8 / stride) * 8 + bit % 8;
                        expected[pos / 64] = 1 << (pos % 64);
                    }
                    let actual = gather::native(U::<N>::from_words(source), lane);
                    assert_eq!(actual.words(), expected, "gather {stride} {lane} {bit}");
                }
                for bit in 0..9 * 64 {
                    let mut source = [0u64; 9];
                    source[bit / 64] = 1 << (bit % 64);
                    let mut expected = Width::<M>::zero();
                    if bit < 552 {
                        let pos = ((bit / 8) * stride + lane) * 8 + bit % 8;
                        expected.as_mut()[pos / 64] = 1 << (pos % 64);
                    }
                    let actual = scatter::native::<M>(U::from_words(source), lane).words();
                    assert_eq!(
                        actual.as_ref(),
                        expected.as_ref(),
                        "scatter {stride} {lane} {bit}"
                    );
                }
            }
        }
        check::<272, 552>();
        check::<544, 1104>();
        check::<816, 1656>();
        check::<1088, 2208>();
        check::<2176, 4416>();
    }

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
