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
            program.profile.boolean == BooleanBackend::Rs64Component
                && self.components.len() <= program.components.len() - out.len()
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
            if spec.keccak {
                shape::ensure(stride.witness == 50, "WG2 Keccak frame")?;
                continue;
            }
            shape::ensure(
                spec.view == View::Bit
                    && spec
                        .boolean_words
                        .is_none_or(|n| n as usize == stride.witness)
                    && stride.witness <= (1usize << s.x()) / 64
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
        let coefficients = &gamma[..bits.div_ceil(64)];
        for (i, out) in dst.iter_mut().enumerate() {
            let offset = base + stride * i + start / 64;
            let mut value = beta;
            for (j, &g) in coefficients.iter().enumerate() {
                let take = (bits - 64 * j).min(64);
                let mut word = image[offset + j] >> shift;
                if shift + take > 64 {
                    word |= image[offset + j + 1] << (64 - shift);
                }
                word &= u64::MAX >> (64 - take);
                value += g.mul_base(F64(word));
            }
            *out = value;
        }
    }
}
