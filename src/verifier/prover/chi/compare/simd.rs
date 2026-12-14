// SPDX-License-Identifier: MIT OR Apache-2.0
//! Four F128 lanes. On AVX2 machines without VPCLMUL the two halves of
//! a product use PCLMUL separately. Never route to the software field.
use super::F128;
use std::arch::x86_64::*;

#[cfg(target_feature = "vpclmulqdq")]
pub(super) use primitives::field::x4::{F128x4 as V, Sum4 as Sum};

#[cfg(not(target_feature = "vpclmulqdq"))]
pub(super) use narrow::{Sum, V};

#[cfg(not(target_feature = "vpclmulqdq"))]
mod narrow {
    use super::*;
    use primitives::field::F128Unreduced;
    use std::ops::{Add, BitXorAssign, Mul};
    #[derive(Clone, Copy)]
    #[repr(transparent)]
    pub struct V([F128; 4]);
    #[derive(Clone, Copy)]
    pub struct Sum([F128Unreduced; 4]);
    impl V {
        pub fn load(v: &[F128; 4]) -> Self {
            Self(*v)
        }
        pub fn splat(v: F128) -> Self {
            Self([v; 4])
        }
        pub fn to_array(self) -> [F128; 4] {
            self.0
        }
        #[inline(always)]
        pub fn mul_unreduced(self, b: Self) -> Partial4 {
            Partial4(self.mul_sum(b))
        }
        #[inline(always)]
        pub fn mul_sum(self, b: Self) -> Sum {
            Sum(std::array::from_fn(|i| self.0[i].mul_unreduced(b.0[i])))
        }
    }
    impl Add for V {
        type Output = Self;
        #[inline(always)]
        fn add(self, b: Self) -> Self {
            // SAFETY: two YMM registers cover four repr(C) elements.
            unsafe {
                let a = std::mem::transmute::<Self, [__m256i; 2]>(self);
                let b = std::mem::transmute::<Self, [__m256i; 2]>(b);
                std::mem::transmute::<[__m256i; 2], Self>([
                    _mm256_xor_si256(a[0], b[0]),
                    _mm256_xor_si256(a[1], b[1]),
                ])
            }
        }
    }
    pub struct Partial4(Sum);
    impl Partial4 {
        pub fn reduce(self) -> V {
            V(self.0.0.map(F128Unreduced::reduce))
        }
    }
    impl BitXorAssign for Partial4 {
        fn bitxor_assign(&mut self, b: Self) {
            self.0 ^= b.0;
        }
    }
    impl Mul for V {
        type Output = Self;
        #[inline(always)]
        fn mul(self, b: Self) -> Self {
            Self(self.mul_sum(b).0.map(F128Unreduced::reduce))
        }
    }
    impl BitXorAssign for Sum {
        #[inline(always)]
        fn bitxor_assign(&mut self, b: Self) {
            for i in 0..4 {
                self.0[i] ^= b.0[i];
            }
        }
    }
    impl Sum {
        pub const ZERO: Self = Self([F128Unreduced::ZERO; 4]);
        #[inline(always)]
        pub fn reduce(self) -> F128 {
            (self.0[0] ^ self.0[1] ^ self.0[2] ^ self.0[3]).reduce()
        }
    }
}

// A table entry is a pair of 64-bit coefficients. Combine two independent
// lookups per YMM. No portable field multiplication or bit-by-bit dot product.
pub(super) struct Lut<const N: usize>(Vec<[__m128i; 256]>);
impl<const N: usize> Lut<N> {
    pub fn new(weights: &[F128]) -> Self {
        assert_eq!(weights.len(), 8 * N);
        // SAFETY: F128 is repr(C) with two u64s. Intrinsics require SSE2.
        unsafe {
            Self(
                weights
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|w| {
                        let mut row = [_mm_setzero_si128(); 256];
                        for (i, &v) in w.iter().enumerate() {
                            let x = std::mem::transmute::<F128, __m128i>(v);
                            for j in 0..1 << i {
                                row[j + (1 << i)] = _mm_xor_si128(row[j], x);
                            }
                        }
                        row
                    })
                    .collect(),
            )
        }
    }
    #[inline(always)]
    pub fn eval(&self, bits: [[u8; N]; 4]) -> V {
        // SAFETY: all byte indices are in 0..256. Each YMM holds two F128s.
        unsafe {
            let mut acc = [_mm256_setzero_si256(); 2];
            for b in 0..N {
                let t = &self.0[b];
                for i in 0..2 {
                    let pair = _mm256_set_m128i(
                        t[bits[2 * i + 1][b] as usize],
                        t[bits[2 * i][b] as usize],
                    );
                    acc[i] = _mm256_xor_si256(acc[i], pair);
                }
            }
            V::load(&std::mem::transmute::<[__m256i; 2], [F128; 4]>(acc))
        }
    }
}

/// Extract the same bit of 32 successive 16-bit instances into one mask.
/// Each YMM contains eight such masks, one for each adjacent wire.
#[inline(always)]
pub fn planes(words: &[[u64; 8]]) -> [__m256i; 16] {
    assert_eq!(words.len(), 8);
    // SAFETY: every position contains two unaligned 32-byte inputs.
    unsafe {
        let mut out = [[0i32; 8]; 16];
        for (i, w) in words.iter().enumerate() {
            let a = _mm256_loadu_si256(w.as_ptr().cast());
            let b = _mm256_loadu_si256(w.as_ptr().add(4).cast());
            let m = _mm256_set1_epi16(255);
            let mut lo = _mm256_permute4x64_epi64::<0xd8>(_mm256_packus_epi16(
                _mm256_and_si256(a, m),
                _mm256_and_si256(b, m),
            ));
            let mut hi = _mm256_permute4x64_epi64::<0xd8>(_mm256_packus_epi16(
                _mm256_srli_epi16::<8>(a),
                _mm256_srli_epi16::<8>(b),
            ));
            for bit in (0..8).rev() {
                out[bit][i] = _mm256_movemask_epi8(lo);
                out[8 + bit][i] = _mm256_movemask_epi8(hi);
                lo = _mm256_add_epi8(lo, lo);
                hi = _mm256_add_epi8(hi, hi);
            }
        }
        std::mem::transmute::<[[i32; 8]; 16], [__m256i; 16]>(out)
    }
}

/// Transpose eight masks on eight wires for consecutive writes to weight buckets.
#[inline(always)]
pub fn transpose(m: [__m256i; 8]) -> [__m256i; 8] {
    // SAFETY: this module is only compiled with AVX2.
    unsafe {
        let mut a = m;
        for i in (0..8).step_by(2) {
            a[i] = _mm256_unpacklo_epi32(m[i], m[i + 1]);
            a[i + 1] = _mm256_unpackhi_epi32(m[i], m[i + 1]);
        }
        let mut b = a;
        for i in [0, 4] {
            b[i] = _mm256_unpacklo_epi64(a[i], a[i + 2]);
            b[i + 1] = _mm256_unpackhi_epi64(a[i], a[i + 2]);
            b[i + 2] = _mm256_unpacklo_epi64(a[i + 1], a[i + 3]);
            b[i + 3] = _mm256_unpackhi_epi64(a[i + 1], a[i + 3]);
        }
        for i in 0..4 {
            a[i] = _mm256_permute2x128_si256::<0x20>(b[i], b[i + 4]);
            a[i + 4] = _mm256_permute2x128_si256::<0x31>(b[i], b[i + 4]);
        }
        a
    }
}
