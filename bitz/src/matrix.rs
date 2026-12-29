// Adapted from worldfnd/BitZ 266d87f, MIT, Copyright 2026 World Foundation. See LICENSE-BITZ.
//! Bit matrices in memory order, and the transpose between them.

use rayon::prelude::*;
use std::{
    borrow::Cow,
    ops::{BitAnd, BitXor, BitXorAssign, Deref, Not, Shl, Shr},
};

/// Each strided load moves 16 bytes. The transpose switches to narrower
/// words for shorter axes.
pub(crate) type Word = u128;
/// Bits in a [`Word`].
const BITS: usize = Word::BITS as usize;

/// Packed bits read as `xs[dim1][dim2]`: bit `(i1, i2)` is bit
/// `(i1 << log2(dim2)) | i2` of the words, least significant bit first. Each
/// `xs[i1]` is contiguous, so that is what reads fast; [`BitMatrix::transpose`]
/// swaps which axis that is.
///
/// A row shorter than a word shares it with its neighbours. Transposition
/// allocates an owned matrix and leaves the borrowed input intact.
#[derive(Debug, Clone)]
pub struct BitMatrix<'a> {
    packed: Cow<'a, [Word]>,
    log_dim2: usize,
}

impl<'a> BitMatrix<'a> {
    /// Wraps `packed` as `xs[dim1][2^log_dim2]`. The words must hold a power
    /// of two bits, at least `dim2` of them.
    pub(crate) fn new(packed: impl Into<Cow<'a, [Word]>>, log_dim2: usize) -> Self {
        let packed = packed.into();
        let bits = packed.len() * BITS;
        // Compared as logs: `1 << log_dim2` overflows from `usize::BITS` on,
        // and a release build masks the shift instead of panicking.
        assert!(
            bits.is_power_of_two() && log_dim2 <= bits.ilog2() as usize,
            "{bits} bits do not split into rows of 2^{log_dim2}"
        );
        Self { packed, log_dim2 }
    }

    /// Swaps the axes, returning an owned copy: bit `(i2, i1)` of the result
    /// is bit `(i1, i2)` of `self` for every `i1` and `i2`.
    ///
    /// # Constraints
    ///
    /// - **Both axes**: at least `8`, since `bit_transpose` moves square
    ///   blocks of the widest word both axes fill, `u128` down to `u8`. Its
    ///   doc comment says where a version for a shorter `dim1` lives.
    /// - **Allocation**: always a full out-of-place copy -- a fresh owned
    ///   buffer the same size as the packed words (up to 4 GiB at `m = 35`),
    ///   whether `self` owned or borrowed them.
    /// - **Involution**: transposing the result returns the original bits.
    pub fn transpose(&self) -> BitMatrix<'static> {
        let (dim1, dim2) = (self.dim1(), self.dim2());
        // `dim1` is a power of two, so its trailing zeros are its log.
        let log_dim1 = dim1.trailing_zeros() as usize;
        BitMatrix::new(bit_transpose(&self.packed, dim1, dim2), log_dim1)
    }

    /// Transpose only the first `rows` rows. The packed output may have a
    /// non-power-of-two stride, so it cannot be represented by `BitMatrix`.
    pub(crate) fn transpose_prefix(&self, rows: usize) -> Vec<Word> {
        assert!(rows > 0 && rows <= self.dim1());
        if rows == self.dim1() {
            return self.transpose().packed.into_owned();
        }
        let bits = rows * self.dim2();
        assert!(bits.is_multiple_of(BITS));
        bit_transpose(&self.packed[..bits / BITS], rows, self.dim2())
    }

    /// The outer, strided axis.
    pub fn dim1(&self) -> usize {
        (self.packed.len() * BITS) >> self.log_dim2
    }

    /// The inner, contiguous axis.
    pub fn dim2(&self) -> usize {
        1 << self.log_dim2
    }

    pub fn log_dim2(&self) -> usize {
        self.log_dim2
    }

    /// The same words read as `xs[dim1][2^log_dim2]`. No bit moves: bit
    /// `(i1 << log_dim2) | i2` stays where it is, only the split between
    /// `dim1` and `dim2` changes. `log_dim2` is at most the words' total
    /// number of index bits.
    pub fn reshape(self, log_dim2: usize) -> Self {
        Self::new(self.packed, log_dim2)
    }
}

/// Transposes `xs[dim1][dim2]`, `dim2` contiguous and both in bits, into an
/// owned `[dim2][dim1]`, one square block at a time.
///
/// The block is the widest word both axes are whole multiples of: a [`Word`]
/// whenever they can be, otherwise the words are read in place as `u64` down
/// to `u8` and the same kernel runs at that width. An axis of 1, 2 or 4 bits
/// fills no word. For a short `dim1`, commit
/// 336e8097225aca4f8146f35594740b0e5054d839 has a version that reaches those
/// too (`bit_transpose_blocks` and `rotate_bit_index` in this file): it
/// gathers `BITS / dim1` words of each row into one block and interleaves
/// them by rotating the bit index.
fn bit_transpose(xs: &[Word], dim1: usize, dim2: usize) -> Vec<Word> {
    assert_eq!(xs.len() * BITS, dim1 * dim2);

    let mut out = bytemuck::zeroed_vec(xs.len());
    // The lowest set bit of `dim1 | dim2` is the largest power of two both
    // are multiples of; or-ing in `BITS` caps it at a `Word`.
    match 1usize << (dim1 | dim2 | BITS).trailing_zeros() {
        8 => transpose_blocks::<u8, 8>(xs, &mut out, dim1, dim2),
        16 => transpose_blocks::<u16, 16>(xs, &mut out, dim1, dim2),
        32 => transpose_blocks::<u32, 32>(xs, &mut out, dim1, dim2),
        64 => transpose_blocks::<u64, 64>(xs, &mut out, dim1, dim2),
        BITS => transpose_blocks::<Word, BITS>(xs, &mut out, dim1, dim2),
        _ => panic!("{dim1} x {dim2} bits is not whole words along both axes"),
    }

    out
}

/// [`bit_transpose`] in `N x N` blocks of the `N`-bit word `W`.
fn transpose_blocks<W: BlockWord, const N: usize>(
    xs: &[Word],
    out: &mut [Word],
    dim1: usize,
    dim2: usize,
) {
    const { assert!(N == 8 * size_of::<W>()) };
    // Read in place: on a little-endian target, bit `i` of the words is bit
    // `i` of the narrower words too.
    const { assert!(cfg!(target_endian = "little")) };
    let xs: &[W] = bytemuck::cast_slice(xs);
    let out: &mut [W] = bytemuck::cast_slice_mut(out);
    let dim1_words = dim1 / N;
    let dim2_words = dim2 / N;

    // g1 innermost, so consecutive blocks write neighbouring words of the
    // same output rows while those lines are still cached, and it is the
    // input that is revisited after a sweep; the other way round measured
    // ~10% slower on a 2^13-column table.
    let stripe = |(g2, rows): (usize, &mut [W])| {
        let mut block = [W::zeroed(); N];
        for g1 in 0..dim1_words {
            for (a, word) in block.iter_mut().enumerate() {
                *word = xs[(g1 * N + a) * dim2_words + g2];
            }

            transpose_bit_block(&mut block);

            for (o, &word) in block.iter().enumerate() {
                rows[o * dim1_words + g1] = word;
            }
        }
    };
    // Each stripe owns N full output rows. Give a job at least 64 KiB
    // so the narrow matrices don't have to schedule a job for each row.
    let words = N * dim1_words;
    let stripes = ((64 << 10) / (words * size_of::<W>())).max(1);
    if dim2_words < 2 * stripes || rayon::current_num_threads() == 1 {
        out.chunks_exact_mut(words).enumerate().for_each(stripe);
    } else {
        out.par_chunks_exact_mut(words)
            .enumerate()
            .with_min_len(stripes)
            .for_each(stripe);
    }
}

/// An unsigned word [`transpose_bit_block`] can work in.
trait BlockWord:
    bytemuck::Pod
    + Send
    + Sync
    + BitAnd<Output = Self>
    + BitXor<Output = Self>
    + BitXorAssign
    + Not<Output = Self>
    + Shl<usize, Output = Self>
    + Shr<usize, Output = Self>
{
}

impl BlockWord for u8 {}
impl BlockWord for u16 {}
impl BlockWord for u32 {}
impl BlockWord for u64 {}
impl BlockWord for u128 {}

/// Transposes an `N x N` bit matrix stored as `N` words of `N` bits: after
/// the call, bit `j` of word `i` is what bit `i` of word `j` held before it,
/// for every `i, j`.
///
/// The recursive-doubling bit-matrix transpose (Hacker's Delight, 2nd ed.,
/// §7-3), generalized from its usual 64x64 form to any word width, `u128`
/// being the lane width `F128` packs bits into. `O(n log n)` word operations
/// rather than the `O(n^2)` of moving one bit at a time.
fn transpose_bit_block<W: BlockWord, const N: usize>(a: &mut [W; N]) {
    let mut j = N / 2;
    // The low half of the word.
    let mut mask = !W::zeroed() >> j;
    while j > 0 {
        let mut k = 0;
        while k < N {
            let t = ((a[k] >> j) ^ a[k | j]) & mask;
            a[k | j] ^= t;
            a[k] ^= t << j;
            k = ((k | j) + 1) & !j;
        }
        j >>= 1;
        mask ^= mask << j;
    }
}
impl Deref for BitMatrix<'_> {
    type Target = [u128];
    fn deref(&self) -> &Self::Target {
        &self.packed
    }
}

#[test]
fn transpose_matches_bit_indices() {
    // Exercise every block width and multiple independent output stripes.
    for (dim1, dim2) in [
        (8usize, 32usize),
        (16, 32),
        (64, 32),
        (64, 128),
        (1024, 2048),
    ] {
        let input: Vec<_> = (0..dim1 * dim2 / BITS)
            .map(|i| (i as u128 + 1).wrapping_mul(0x243f6a8885a308d3_13198a2e03707344))
            .collect();
        let output = bit_transpose(&input, dim1, dim2);
        for i in 0..dim1 * dim2 {
            let j = (i % dim2) * dim1 + i / dim2;
            assert_eq!(
                input[i / BITS] >> (i % BITS) & 1,
                output[j / BITS] >> (j % BITS) & 1
            );
        }
    }
}
