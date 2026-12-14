// SPDX-License-Identifier: MIT OR Apache-2.0
use primitives::field::F128;
const SKIP: usize = 4;
/// The pattern index of a binary assignment.
pub(crate) fn ternary(b: usize) -> usize {
    (0..SKIP).fold(0, |acc, k| acc + (b >> k & 1) * 3usize.pow(k as u32))
}

/// Digits a weight splits into, and the values of one.
const DIGIT_BITS: usize = 8;
const DIGITS: usize = 128 / DIGIT_BITS;
// `add_rows` sums a digit's buckets into its two nibbles.
const _: () = assert!(DIGIT_BITS == 8);
/// The packs of a part of a block position, and the words of their products: with AVX2 the whole
/// position, three registers with AVX-512 and six without; elsewhere a quarter, a block's worth of
/// which stays in cache.
#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
pub(crate) const PART: usize = 32;
#[cfg(not(all(target_arch = "x86_64", target_feature = "avx2")))]
pub(crate) const PART: usize = 8;
pub(crate) const PART_WORDS: usize = 48 * PART / 64;
// `pack` reads four products to three words and `add` XORs whole vectors, so `PART` divides by four
// and `PART_WORDS` by each arm's lane count. A `PART` that broke either would drop products or store
// past the array rather than fail to build.
const _: () = assert!(PART.is_multiple_of(4));
#[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
const _: () = assert!(PART_WORDS.is_multiple_of(8));
#[cfg(all(
    target_arch = "x86_64",
    target_feature = "avx2",
    not(target_feature = "avx512f")
))]
const _: () = assert!(PART_WORDS.is_multiple_of(4));
#[cfg(target_arch = "aarch64")]
const _: () = assert!(PART_WORDS.is_multiple_of(2));

/// The products of a part of a block position's packs, 48 bits each, grouped while every digit
/// of the weights groups the block's positions.
#[derive(Clone, Copy)]
#[cfg_attr(
    all(target_arch = "x86_64", target_feature = "avx512f"),
    repr(C, align(64))
)]
#[cfg_attr(
    not(all(target_arch = "x86_64", target_feature = "avx512f")),
    repr(C, align(16))
)]
pub(crate) struct Part(pub(crate) [u64; PART_WORDS]);

impl Part {
    pub(crate) const ZERO: Self = Self([0; PART_WORDS]);

    /// Four pairs of six-byte products concatenate to 48 bytes in each
    /// 128-bit lane. Reassemble the two streams in pack order at the end.
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx2",
        not(target_feature = "avx512f")
    ))]
    #[inline(always)]
    pub(crate) fn pack(products: &[u64; PART]) -> Self {
        use std::arch::x86_64::*;
        // SAFETY: PART is 32. Each group reads exactly four YMM registers
        // and emits three. The shuffle drops the unused top 16 bits.
        unsafe {
            let mask = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, -1, -1, -1, -1,
            ));
            let mut out = Self::ZERO;
            for (p, q) in products
                .as_chunks::<16>()
                .0
                .iter()
                .zip(out.0.as_chunks_mut::<12>().0.iter_mut())
            {
                let load = |i: usize| {
                    _mm256_shuffle_epi8(_mm256_loadu_si256(p.as_ptr().add(4 * i).cast()), mask)
                };
                let (a, b, c, d) = (load(0), load(1), load(2), load(3));
                let x = _mm256_permute2x128_si256::<0x20>(a, c);
                let y = _mm256_permute2x128_si256::<0x31>(a, c);
                let z = _mm256_permute2x128_si256::<0x20>(b, d);
                let t = _mm256_permute2x128_si256::<0x31>(b, d);
                let lo = _mm256_or_si256(x, _mm256_slli_si256::<12>(y));
                let mid = _mm256_or_si256(_mm256_srli_si256::<4>(y), _mm256_slli_si256::<8>(z));
                let hi = _mm256_or_si256(_mm256_srli_si256::<8>(z), _mm256_slli_si256::<4>(t));
                let dst = q.as_mut_ptr().cast::<__m256i>();
                _mm256_storeu_si256(dst, _mm256_permute2x128_si256::<0x20>(lo, mid));
                _mm256_storeu_si256(dst.add(1), _mm256_permute2x128_si256::<0x30>(hi, lo));
                _mm256_storeu_si256(dst.add(2), _mm256_permute2x128_si256::<0x31>(mid, hi));
            }
            out
        }
    }

    #[cfg(not(all(
        target_arch = "x86_64",
        target_feature = "avx2",
        not(target_feature = "avx512f")
    )))]
    /// Product `q` at bits `48 * q ..`: four products to three words.
    #[inline(always)]
    pub(crate) fn pack(products: &[u64; PART]) -> Self {
        let mut out = [0u64; PART_WORDS];
        for (out, p) in out
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(products.as_chunks::<4>().0)
        {
            *out = [
                p[0] | p[1] << 48,
                p[1] >> 16 | p[2] << 32,
                p[2] >> 32 | p[3] << 16,
            ];
        }
        Self(out)
    }

    #[inline(always)]
    fn add(&mut self, other: &Self) {
        #[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
        // SAFETY: both parts are three registers, aligned to 64, and AVX-512 is enabled at compile time.
        unsafe {
            use core::arch::x86_64::*;
            let (dst, src) = (
                self.0.as_mut_ptr().cast::<__m512i>(),
                other.0.as_ptr().cast::<__m512i>(),
            );
            for i in 0..PART_WORDS / 8 {
                let x = _mm512_xor_si512(
                    _mm512_load_si512(dst.add(i).cast()),
                    _mm512_load_si512(src.add(i).cast()),
                );
                _mm512_store_si512(dst.add(i).cast(), x);
            }
        }
        #[cfg(all(
            target_arch = "x86_64",
            target_feature = "avx2",
            not(target_feature = "avx512f")
        ))]
        // SAFETY: both parts are six registers, and AVX2 is enabled at compile time.
        unsafe {
            use core::arch::x86_64::*;
            let (dst, src) = (self.0.as_mut_ptr(), other.0.as_ptr());
            for i in (0..PART_WORDS).step_by(4) {
                let (d, s) = (dst.add(i).cast::<__m256i>(), src.add(i).cast::<__m256i>());
                _mm256_storeu_si256(
                    d,
                    _mm256_xor_si256(_mm256_loadu_si256(d), _mm256_loadu_si256(s)),
                );
            }
        }
        // Left to itself, the compiler XORs the words in general registers.
        #[cfg(target_arch = "aarch64")]
        // SAFETY: both parts are six words, and aarch64 always has NEON.
        unsafe {
            use core::arch::aarch64::*;
            let (dst, src) = (self.0.as_mut_ptr(), other.0.as_ptr());
            for i in (0..PART_WORDS).step_by(2) {
                vst1q_u64(
                    dst.add(i),
                    veorq_u64(vld1q_u64(dst.add(i)), vld1q_u64(src.add(i))),
                );
            }
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "avx2"),
            target_arch = "aarch64"
        )))]
        for (x, y) in self.0.iter_mut().zip(&other.0) {
            *x ^= y;
        }
    }
}

/// Digit `d` of a weight.
#[inline(always)]
fn digit(weight: F128, d: usize) -> usize {
    let w = weight.to_limbs();
    (w[d / 8] >> (DIGIT_BITS * (d % 8))) as usize & ((1 << DIGIT_BITS) - 1)
}

/// The positions grouped by each digit of their weight: those whose digit `d` is `v` are
/// `order[d][starts[d][v]..starts[d][v + 1]]`.
pub(crate) struct Groups {
    // Compact indices as in recursion.fast #256. A Keccak layer has 1600 wires.
    order: Vec<Vec<u16>>,
    starts: Vec<[u16; (1 << DIGIT_BITS) + 1]>,
}

impl Groups {
    pub(crate) fn new(weights: &[F128]) -> Self {
        assert!(u16::try_from(weights.len()).is_ok());
        let mut order = vec![vec![0u16; weights.len()]; DIGITS];
        let mut starts = vec![[0u16; (1 << DIGIT_BITS) + 1]; DIGITS];
        for (d, (order, starts)) in order.iter_mut().zip(&mut starts).enumerate() {
            let digits: Vec<usize> = weights.iter().map(|&w| digit(w, d)).collect();
            for &v in &digits {
                starts[v + 1] += 1;
            }
            for v in 0..1 << DIGIT_BITS {
                starts[v + 1] += starts[v];
            }
            let mut next = *starts;
            for (p, &v) in digits.iter().enumerate() {
                order[next[v] as usize] = p as u16;
                next[v] += 1;
            }
        }
        Self { order, starts }
    }

    /// `sum over positions of weight[j] (x) payloads[j]` into `rows`: row `DIGIT_BITS * d + i`
    /// sums the payloads whose weight has that bit set. Each group is summed in registers, so
    /// the payloads are only read, then added into the sums of its value's low nibble and of its
    /// high one, the latter kept in registers; those make the rows of the digit's low bits and of
    /// its high bits.
    pub(crate) fn add_rows(&self, payloads: &[Part], rows: &mut [Part; 128]) {
        assert_eq!(payloads.len(), self.order[0].len());
        for (rows, (order, starts)) in rows
            .as_chunks_mut::<DIGIT_BITS>()
            .0
            .iter_mut()
            .zip(self.order.iter().zip(&self.starts))
        {
            let mut low = [Part::ZERO; 16];
            let mut high: [Part; 16] = std::array::from_fn(|h| {
                let mut nibble = Part::ZERO;
                for (l, low) in low.iter_mut().enumerate() {
                    let v = 16 * h + l;
                    let mut acc = Part::ZERO;
                    for &p in &order[starts[v] as usize..starts[v + 1] as usize] {
                        // SAFETY: `order` holds positions.
                        acc.add(unsafe { payloads.get_unchecked(p as usize) });
                    }
                    nibble.add(&acc);
                    low.add(&acc);
                }
                nibble
            });
            for (sums, rows) in [&mut low, &mut high]
                .into_iter()
                .zip(rows.as_chunks_mut::<4>().0)
            {
                // Bit `i` of the nibble: the sums whose value has it, then fold it away.
                for (i, row) in rows.iter_mut().enumerate().rev() {
                    let (low, high) = sums[..2 << i].split_at_mut(1 << i);
                    let mut acc = Part::ZERO;
                    for (low, high) in low.iter_mut().zip(&*high) {
                        acc.add(high);
                        low.add(high);
                    }
                    *row = acc;
                }
            }
        }
    }
}

/// The round after a pass's next one, summed over the quads of rows `R0..R3` its pairs fold from, before the next
/// round's challenge is known: `F(R0)`, `F(R1)`, `Q(R0 + R1)`, `Q(R0 + R2)`, `Q(R1 + R3)` and
/// `Q(R0 + R1 + R2 + R3)`, with `F` a row's value at `0` and `Q` the quadratic part of `F`, the value at infinity
/// of a pair whose rows sum to its argument.
#[derive(Clone, Copy)]
pub struct Quad(pub [F128; 6]);

impl Quad {
    /// The round's values at `0` and at infinity once the round before it binds `r`.
    ///
    /// Its pairs are `A = R0 + r (R0 + R1)` and `B = R2 + r (R2 + R3)`. `F` is quadratic, so
    /// `F(X + r Y) = F(X) + r (F(X + Y) + F(X) + Q(Y)) + r^2 Q(Y)`, and likewise `Q` with `Q` for `F`: `F(A)` is
    /// that at `X = R0`, `Y = R0 + R1`, and `Q(A + B)` at `X = R0 + R2`, `Y = R0 + R1 + R2 + R3`.
    pub fn at(&self, r: F128) -> (F128, F128) {
        let [f0, f1, q01, q02, q13, q0123] = self.0;
        let r2 = r.square();
        (
            f0 + r * (f0 + f1 + q01) + r2 * q01,
            q02 + r * (q02 + q13 + q0123) + r2 * q0123,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consecutive_six_byte_products() {
        let p = std::array::from_fn(|i| (i as u64 + 1) * 0x0123456789ab);
        let packed = Part::pack(&p);
        let bytes: Vec<_> = packed.0.into_iter().flat_map(u64::to_le_bytes).collect();
        for (chunk, value) in bytes.as_chunks::<6>().0.iter().zip(p) {
            assert_eq!(chunk, &value.to_le_bytes()[..6]);
        }
    }
}
