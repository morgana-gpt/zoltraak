//! LeanVM experimental WHIR's adjacent-pair product and fold kernels.

use primitives::field::F128;

/// The donor's adjacent-pair product round, constant and quadratic coefficients.
pub(crate) fn product_round(a: &[F128], b: &[F128]) -> [F128; 3] {
    let (zero, infinity) = if cfg!(all(
        target_arch = "x86_64",
        target_feature = "avx2",
        target_feature = "vpclmulqdq",
        not(target_feature = "avx512f")
    )) {
        fixed_xor_adjacent_dots(a, b)
    } else {
        pcs::whir::__adjacent_dots(a, b)
    };
    [zero, F128::ZERO, infinity]
}

/// The donor's adjacent dot products with a fixed eight-lane XOR reduction.
/// A short iterator reduction can otherwise become an out-of-line hot-loop call.
#[inline(always)]
fn fixed_xor_adjacent_dots(left: &[F128], right: &[F128]) -> (F128, F128) {
    use primitives::field::{F128Unreduced, F128x8, mul_unreduced4};

    #[inline(always)]
    fn deinterleave(values: &[F128; 16]) -> ([F128; 8], [F128; 8]) {
        let [low, high] = values.as_chunks::<8>().0 else { unreachable!() };
        let (even, odd) = F128x8::even_odd(F128x8::from_array(low), F128x8::from_array(high));
        (even.to_array(), odd.to_array())
    }

    #[inline(always)]
    fn dot_eight(left: &[F128; 8], right: &[F128; 8]) -> F128Unreduced {
        let low = mul_unreduced4(
            [left[0], left[1], left[2], left[3]],
            [right[0], right[1], right[2], right[3]],
        );
        let high = mul_unreduced4(
            [left[4], left[5], left[6], left[7]],
            [right[4], right[5], right[6], right[7]],
        );
        low[0] ^ low[1] ^ low[2] ^ low[3] ^ high[0] ^ high[1] ^ high[2] ^ high[3]
    }

    assert_eq!(left.len(), right.len());
    let (left_chunks, left_tail) = left.as_chunks::<16>();
    let (right_chunks, right_tail) = right.as_chunks::<16>();
    let (mut zero, mut infinity) = (F128Unreduced::ZERO, F128Unreduced::ZERO);
    for (left, right) in left_chunks.iter().zip(right_chunks) {
        let (left_even, left_odd) = deinterleave(left);
        let (right_even, right_odd) = deinterleave(right);
        zero ^= dot_eight(&left_even, &right_even);
        let left_sum = core::array::from_fn(|i| left_even[i] + left_odd[i]);
        let right_sum = core::array::from_fn(|i| right_even[i] + right_odd[i]);
        infinity ^= dot_eight(&left_sum, &right_sum);
    }
    // As in the donor, fewer than eight pairs remain; an unpaired last element
    // contributes nothing. Reduce once per complete sum, not once per product.
    for (left, right) in left_tail.as_chunks::<2>().0.iter().zip(right_tail.as_chunks::<2>().0) {
        zero ^= left[0].mul_unreduced(right[0]);
        infinity ^= (left[0] + left[1]).mul_unreduced(right[0] + right[1]);
    }
    (zero.reduce(), infinity.reduce())
}

pub(crate) fn fold_adjacent(out: &mut [F128], values: &[F128], r: F128) {
    pcs::whir::__fold_adjacent(out, values, r);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn donor_adjacent_kernels_match_direct_pairs_and_odd_zero_padding() {
        for n in [
            0usize, 1, 2, 7, 8, 15, 16, 17, 63, 64, 65, 127, 128, 255, 256,
        ] {
            let a = (0..n)
                .map(|i| F128::new((i + 3) as u64, (7 * i + 1) as u64))
                .collect::<Vec<_>>();
            let b = (0..n)
                .map(|i| F128::new((11 * i + 9) as u64, (13 * i + 2) as u64))
                .collect::<Vec<_>>();
            let zero = a
                .as_chunks::<2>()
                .0
                .iter()
                .zip(b.as_chunks::<2>().0)
                .map(|(a, b)| a[0] * b[0])
                .sum();
            let infinity = a
                .as_chunks::<2>()
                .0
                .iter()
                .zip(b.as_chunks::<2>().0)
                .map(|(a, b)| (a[0] + a[1]) * (b[0] + b[1]))
                .sum();
            assert_eq!(product_round(&a, &b), [zero, F128::ZERO, infinity]);
            let donor = pcs::whir::__adjacent_dots(&a, &b);
            assert_eq!(product_round(&a, &b), [donor.0, F128::ZERO, donor.1]);
            let mut padded = a;
            padded.resize(n.next_multiple_of(2), F128::ZERO);
            let r = F128::new(31, 17);
            let mut out = vec![F128::ZERO; n.div_ceil(2)];
            fold_adjacent(&mut out, &padded, r);
            let expected = padded
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| primitives::multilinear::interp(p[0], p[1], r))
                .collect::<Vec<_>>();
            assert_eq!(out, expected);
        }
    }

    #[test]
    fn adjacent_products_match_donor_for_full_field_basis_and_dense_limbs() {
        let basis = |bit: usize| if bit < 64 {
            F128::new(1u64 << bit, 0)
        } else {
            F128::new(0, 1u64 << (bit - 64))
        };
        for left_bit in 0..128 {
            for right_start in (0..128).step_by(8) {
                let mut left = [F128::ZERO; 17];
                let mut right = [F128::ZERO; 17];
                for lane in 0..8 {
                    left[2 * lane] = basis(left_bit);
                    right[2 * lane] = basis(right_start + lane);
                    left[2 * lane + 1] = F128::new(u64::MAX.rotate_left(lane as u32), u64::MAX ^ (1 << lane));
                    right[2 * lane + 1] = F128::new(0x9e37_79b9_7f4a_7c15u64.rotate_left(left_bit as u32), 1u64 << (right_start % 64));
                }
                // The seventeenth element must be ignored, including high limbs.
                left[16] = F128::new(u64::MAX, u64::MAX);
                right[16] = F128::new(u64::MAX, 0x8000_0000_0000_0001);
                let donor = pcs::whir::__adjacent_dots(&left, &right);
                let zero: F128 = (0..8).map(|lane| left[2 * lane] * right[2 * lane]).sum();
                let infinity: F128 = (0..8).map(|lane|
                    (left[2 * lane] + left[2 * lane + 1]) * (right[2 * lane] + right[2 * lane + 1])).sum();
                assert_eq!(product_round(&left, &right), [donor.0, F128::ZERO, donor.1]);
                assert_eq!(product_round(&left, &right), [zero, F128::ZERO, infinity]);
            }
        }
    }
}
