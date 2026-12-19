//! Native whole-word source columns. No instance-bit planes are constructed.
use primitives::field::{F64, F128};

pub(crate) struct WordInput {
    /// Logical boundary between Boolean bit columns and native field columns.
    pub boolean_end: usize,
    pub bit_columns: usize,
    pub source_columns: usize,
    /// Boolean word columns first, followed by native base-field columns.
    pub words: Vec<Vec<u64>>,
}
impl WordInput {
    #[inline]
    pub fn column(&self, column: usize) -> &[u64] {
        self.words.get(column).map_or(&[], Vec::as_slice)
    }

    #[inline]
    pub fn word(&self, column: usize, instance: usize) -> u64 {
        self.words
            .get(column)
            .and_then(|v| v.get(instance))
            .copied()
            .unwrap_or(0)
    }
    #[inline]
    pub fn bit(&self, column: usize, instance: usize) -> bool {
        column < self.boolean_end && self.word(column / 64, instance) >> (column % 64) & 1 != 0
    }
    pub fn native_column(&self, column: usize) -> &[u64] {
        if column < self.boolean_end {
            return &[];
        }
        self.words
            .get(self.bit_columns.div_ceil(64) + column - self.boolean_end)
            .map_or(&[], Vec::as_slice)
    }
    pub fn projections(&self, eq: &[F128], limit: usize) -> Vec<F128> {
        let boolean_words = self.bit_columns.div_ceil(64);
        let bits = parallel::map_collect(boolean_words, |column| {
            // Eight byte buckets accumulate the full instance weights. Only
            // their final reduction visits the 64 bit positions.
            let mut buckets = vec![F128::ZERO; 8 * 256];
            for (&word, &weight) in self.words[column].iter().zip(eq) {
                if word == 0 {
                    continue;
                }
                for byte in 0..8 {
                    buckets[byte * 256 + ((word >> (8 * byte)) as usize & 255)] += weight;
                }
            }
            std::array::from_fn::<_, 64, _>(|bit| {
                let byte = bit / 8;
                let mask = 1 << (bit % 8);
                (0..256)
                    .filter(|value| value & mask != 0)
                    .fold(F128::ZERO, |sum, value| sum + buckets[byte * 256 + value])
            })
        });
        let mut out: Vec<_> = bits
            .into_iter()
            .flatten()
            .take(self.bit_columns.min(limit))
            .collect();
        if limit > self.boolean_end {
            out.extend(
                self.words[boolean_words..]
                    .iter()
                    .take(
                        self.source_columns
                            .saturating_sub(self.boolean_end)
                            .min(limit.saturating_sub(self.boolean_end)),
                    )
                    .map(|words| {
                        words
                            .iter()
                            .zip(eq)
                            .fold(F128::ZERO, |sum, (&word, &weight)| {
                                sum + weight.mul_base(F64(word))
                            })
                    }),
            );
        }
        out
    }
}
