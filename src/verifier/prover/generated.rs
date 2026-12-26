//! Borrow WG2 output for ordinary RS64 components. These are prover hints.
//! The verifier always contracts its own sparse tensor against the commitment.
use super::*;
use zoltraak_witness_runtime::allocation::{ComponentRange, Images};

#[derive(Clone, Copy)]
pub struct Wg2<'a> {
    pub components: &'a [ComponentRange],
    pub images: &'a Images<Box<[u64]>>,
    /// Exact bit lengths per tuple, in each side's declaration order.
    pub tuple_bits: &'a [[&'a [usize]; 2]],
}

#[derive(Clone, Copy)]
pub(super) struct Generated<'a> {
    range: ComponentRange,
    images: &'a Images<Box<[u64]>>,
    tuples: [&'a [usize]; 2],
}

impl<'a> Wg2<'a> {
    /// All ordinary components must have images. Consecutive producers
    /// can borrow separate allocations without copying their image buffers.
    pub(super) fn collect(batches: &[Self], s: &Shape) -> Result<Vec<Generated<'a>>> {
        let mut out = Vec::with_capacity(s.program.components.len());
        for batch in batches {
            batch.append(s, &mut out)?;
        }
        shape::ensure(
            out.len() == s.program.components.len(),
            "WG2 component count",
        )?;
        Ok(out)
    }

    fn append(self, s: &Shape, out: &mut Vec<Generated<'a>>) -> Result<()> {
        let program = s.program;
        shape::ensure(
            self.components.len() <= program.components.len() - out.len()
                && self.tuple_bits.len() == self.components.len(),
            "WG2 requires a matching component-packed program",
        )?;
        for (&range, &tuples) in self.components.iter().zip(self.tuple_bits) {
            let i = out.len();
            let spec = program.components[i];
            out.push(Generated {
                range,
                images: self.images,
                tuples,
            });
            let (base, stride) = (range.base, range.stride);
            let fits = |offset: usize, step: usize, len: usize| {
                step.checked_mul(range.count)
                    .and_then(|n| offset.checked_add(n))
                    .is_some_and(|end| end <= len)
            };
            // The recursive verifier adds calls to the same Keccak component
            // as the affine prefix. Its frames are packed after WG2 generation.
            let shared_keccak = spec.keccak && self.components.len() < program.components.len();
            let count = s.statement.counts[i] as usize;
            shape::ensure(
                (range.count == count || (shared_keccak && range.count < count))
                    && fits(base.witness, stride.witness, self.images.witness.len()),
                "WG2 witness range",
            )?;
            if spec.custom() {
                let expected = if spec.keccak { 50 } else { 16 };
                shape::ensure(stride.witness == expected, "WG2 custom frame")?;
                continue;
            }
            shape::ensure(
                stride.witness <= (1usize << s.x()) / 64
                    && stride.boolean <= (1usize << s.a()) / 64
                    && stride.field % 2 == 0
                    && stride.field / 2 <= 1usize << s.a()
                    && self
                        .images
                        .boolean
                        .iter()
                        .all(|v| fits(base.boolean, stride.boolean, v.len()))
                    && self
                        .images
                        .field
                        .iter()
                        .all(|v| fits(base.field, stride.field, v.len())),
                "WG2 gate layout",
            )?;
            for side in 0..2 {
                let widths = tuples[side];
                let total = widths
                    .iter()
                    .try_fold(0usize, |n, &bits| n.checked_add(bits));
                shape::ensure(
                    widths.len() == spec.slots[side] as usize
                        && widths
                            .iter()
                            .all(|n| n.div_ceil(64) <= program.tuple_words as usize)
                        && total.map(|n| n.div_ceil(64)) == Some(stride.permutation[side])
                        && fits(
                            base.permutation[side],
                            stride.permutation[side],
                            self.images.permutation[side].len(),
                        ),
                    "WG2 permutation layout",
                )?;
            }
        }
        Ok(())
    }
}

impl Generated<'_> {
    pub fn frames(&self) -> (&[u64], usize) {
        let start = self.range.base.witness;
        let width = self.range.stride.witness;
        (
            &self.images.witness[start..start + self.range.count * width],
            width,
        )
    }

    pub fn field_rows(&self, channel: usize) -> Vec<tables::Values> {
        let r = self.range;
        let words = &self.images.field[channel][r.base.field..];
        (0..r.stride.field / 2)
            .map(|row| {
                let column = (0..r.count)
                    .map(|i| {
                        let j = i * r.stride.field + 2 * row;
                        native(E::new(words[j], words[j + 1]))
                    })
                    .collect();
                tables::Values::Fields(column)
            })
            .collect()
    }

    pub fn groups(&self) -> usize {
        self.range.stride.boolean
    }

    pub fn boolean(&self, row: usize, channel: usize, first: usize, out: &mut [u64]) {
        let r = self.range;
        let words = &self.images.boolean[channel][r.base.boolean..];
        for (i, dst) in out.iter_mut().enumerate() {
            *dst = words[(first + i) * r.stride.boolean + row];
        }
    }

    /// Tuple boundaries need not be word-aligned. Never absorb padding from
    /// the next slot into the last word of this one.
    pub fn fingerprints(
        &self,
        side: usize,
        slot: usize,
        gamma: &[F128],
        beta: F128,
        first: usize,
        dst: &mut [F128],
    ) {
        let widths = self.tuples[side];
        let start: usize = widths[..slot].iter().sum();
        let bits = widths[slot];
        let shift = start % 64;
        let stride = self.range.stride.permutation[side];
        let base = self.range.base.permutation[side] + first * stride;
        let image = &self.images.permutation[side];
        let weights = &gamma[..bits.div_ceil(64)];
        let Some((&last, full)) = weights.split_last() else {
            dst.fill(beta);
            return;
        };
        // Handle the last word separately so the inner loop always consumes
        // complete words. Reduce the accumulator just once per tuple.
        let take = bits - 64 * full.len();
        let mask = u64::MAX >> (64 - take);
        for (i, out) in dst.iter_mut().enumerate() {
            let offset = base + stride * i + start / 64;
            let words = &image[offset..][..(shift + bits).div_ceil(64)];
            let mut last_word = words[full.len()] >> shift;
            if shift + take > 64 {
                last_word |= words[full.len() + 1] << (64 - shift);
            }
            let mut sum = last.mul_base_unreduced(F64(last_word & mask));
            if shift == 0 {
                for (&g, &word) in full.iter().zip(words) {
                    sum ^= g.mul_base_unreduced(F64(word));
                }
            } else {
                for (&g, pair) in full.iter().zip(words.windows(2)) {
                    let word = (pair[0] >> shift) | (pair[1] << (64 - shift));
                    sum ^= g.mul_base_unreduced(F64(word));
                }
            }
            *out = beta + sum.reduce();
        }
    }
}

#[test]
fn generated_fingerprints_respect_unaligned_slot_boundaries() {
    use zoltraak_witness_runtime::allocation::Layout;

    let beta = F128::new(13, 17);
    let gamma = std::array::from_fn::<_, 18, _>(|i| F128::new(i as u64 + 1, i as u64 * 7));
    for shift in 0usize..64 {
        for bits in (0..=130).chain([323, 360, 424, 511, 512, 513, 1152]) {
            let widths = [64 + shift, bits];
            let stride = (widths[0] + bits).div_ceil(64);
            let mut images = Images::default();
            images.permutation[1] = (0..1 + 3 * stride)
                .map(|i| (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15))
                .collect();
            let mut range = ComponentRange {
                count: 3,
                base: Layout::ZERO,
                stride: Layout::ZERO,
            };
            range.base.permutation[1] = 1;
            range.stride.permutation[1] = stride;
            let generated = Generated {
                range,
                images: &images,
                tuples: [&[], &widths],
            };
            let mut actual = [F128::ZERO; 2];
            generated.fingerprints(1, 1, &gamma, beta, 1, &mut actual);
            for (i, value) in actual.into_iter().enumerate() {
                let row = &images.permutation[1][1 + (i + 1) * stride..];
                let mut words = [0u64; 18];
                for bit in 0..bits {
                    let j = widths[0] + bit;
                    words[bit / 64] |= ((row[j / 64] >> (j % 64)) & 1) << (bit % 64);
                }
                let expected = gamma
                    .iter()
                    .zip(words)
                    .fold(beta, |v, (&g, w)| v + g.mul_base(F64(w)));
                assert_eq!(value, expected, "shift={shift}, bits={bits}");
            }
        }
    }
}
