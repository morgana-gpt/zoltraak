// Word-native evaluation of a 64-row Boolean affine map, with little-endian
// source bits and output row lanes. No witness values enter these plans.
use std::collections::BTreeMap;

#[derive(Debug, Default)]
struct SourceWord {
    index: usize,
    direct: u64,
    left: Vec<(u8, u64)>,
    right: Vec<(u8, u64)>,
    broadcast: Vec<(u8, u64)>,
}

#[derive(Debug, Default)]
pub(super) struct WordAffine {
    constant: u64,
    sources: Vec<SourceWord>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Statistics {
    pub source_words: usize,
    pub shift_masks: usize,
    pub broadcasts: usize,
}

impl WordAffine {
    /// Missing rows are zero. Repeated input-bit terms cancel even when a
    /// caller supplies noncanonical affine rows.
    pub(super) fn compile<'a>(rows: impl IntoIterator<Item = Option<(bool, &'a [usize])>>) -> Self {
        let mut constant = 0;
        let mut words = BTreeMap::<usize, BTreeMap<u8, u64>>::new();
        for (lane, row) in rows.into_iter().take(64).enumerate() {
            let Some((affine, columns)) = row else {
                continue;
            };
            if affine {
                constant |= 1u64 << lane;
            }
            for &column in columns {
                *words
                    .entry(column / 64)
                    .or_default()
                    .entry((column % 64) as u8)
                    .or_default() ^= 1u64 << lane;
            }
        }
        let mut sources = Vec::with_capacity(words.len());
        for (index, bits) in words {
            let mut source = SourceWord {
                index,
                ..Default::default()
            };
            let mut shifts = BTreeMap::<i8, u64>::new();
            for (bit, mut lanes) in bits {
                if lanes.count_ones() >= 4 {
                    source.broadcast.push((bit, lanes));
                    continue;
                }
                while lanes != 0 {
                    let lane = lanes.trailing_zeros() as u8;
                    *shifts.entry(lane as i8 - bit as i8).or_default() ^= 1u64 << lane;
                    lanes &= lanes - 1;
                }
            }
            for (delta, mask) in shifts.into_iter().filter(|(_, mask)| *mask != 0) {
                match delta {
                    0 => source.direct = mask,
                    1..=63 => source.left.push((delta as u8, mask)),
                    _ => source.right.push((delta.unsigned_abs(), mask)),
                }
            }
            if source.direct != 0
                || !source.left.is_empty()
                || !source.right.is_empty()
                || !source.broadcast.is_empty()
            {
                sources.push(source);
            }
        }
        Self { constant, sources }
    }

    /// Read each required native witness word once; no bit planes or transpose.
    #[inline]
    pub(super) fn evaluate(&self, read: impl Fn(usize) -> u64) -> u64 {
        let mut value = self.constant;
        for source in &self.sources {
            let word = read(source.index);
            if source.direct != 0 {
                value ^= word & source.direct;
            }
            for &(shift, mask) in &source.left {
                value ^= (word << shift) & mask;
            }
            for &(shift, mask) in &source.right {
                value ^= (word >> shift) & mask;
            }
            for &(bit, mask) in &source.broadcast {
                value ^= 0u64.wrapping_sub((word >> bit) & 1) & mask;
            }
        }
        value
    }

    /// Apply each static transform to a contiguous column. Resolving the
    /// source once per plan word leaves simple SIMD-friendly inner loops.
    pub(super) fn evaluate_column<'a>(
        &self,
        destination: &mut [u64],
        first: usize,
        read: impl Fn(usize) -> &'a [u64],
    ) {
        destination.fill(self.constant);
        for source in &self.sources {
            let words = read(source.index).get(first..).unwrap_or_default();
            if source.direct == u64::MAX {
                for (value, &word) in destination.iter_mut().zip(words) {
                    *value ^= word;
                }
            } else if source.direct != 0 {
                for (value, &word) in destination.iter_mut().zip(words) {
                    *value ^= word & source.direct;
                }
            }
            for &(shift, mask) in &source.left {
                for (value, &word) in destination.iter_mut().zip(words) {
                    *value ^= (word << shift) & mask;
                }
            }
            for &(shift, mask) in &source.right {
                for (value, &word) in destination.iter_mut().zip(words) {
                    *value ^= (word >> shift) & mask;
                }
            }
            for &(bit, mask) in &source.broadcast {
                for (value, &word) in destination.iter_mut().zip(words) {
                    *value ^= 0u64.wrapping_sub((word >> bit) & 1) & mask;
                }
            }
        }
    }

    pub(super) fn statistics(&self) -> Statistics {
        Statistics {
            source_words: self.sources.len(),
            shift_masks: self
                .sources
                .iter()
                .map(|source| {
                    usize::from(source.direct != 0) + source.left.len() + source.right.len()
                })
                .sum(),
            broadcasts: self
                .sources
                .iter()
                .map(|source| source.broadcast.len())
                .sum(),
        }
    }
}
