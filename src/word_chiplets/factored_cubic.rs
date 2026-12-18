//! The existing cubic sumcheck with public tensor weights kept separate.
//!
//! This is a private prover representation after Boolean RS64. It changes no
//! packing, challenge order, full polynomial, verifier or transcript encoding.
use crate::{Error, ErrorPath, ErrorType, Result};
use primitives::{
    field::{F128, F128Unreduced},
    multilinear::poly_eval,
    transcript::ProverState,
};

pub type Triple = [F128; 3];
const ZERO: Triple = [F128::ZERO; 3];
const LOW_BLOCK_BITS: usize = 7;
fn invalid(message: &'static str) -> Error {
    Error::new(ErrorPath::Statement, ErrorType::MustNotHappen, message)
}

/// Boolean values of a product of disjoint affine factors, truncated to a
/// public prefix. Factors above that prefix still contribute their zero leaf.
fn product_prefix(factors: &[[F128; 2]], count: usize) -> Vec<F128> {
    if count == 0 {
        return vec![];
    }
    let mut out = vec![F128::ONE];
    for &[a, b] in factors {
        let old = out.len();
        let next = (old * 2).min(count);
        out.resize(next, F128::ZERO);
        for i in 0..old {
            let v = out[i];
            out[i] = a * v;
            if i + old < next {
                out[i + old] = b * v;
            }
        }
    }
    out
}

/// Owned data plus the exact public leaf pairs of its cubic weight.
/// A caller supplies the same running claim that its verifier holds.
pub struct FactoredCubic {
    values: Vec<Triple>,
    factors: Vec<[F128; 2]>,
    axis: usize,
    scale: F128,
    claim: F128,
    original_count: usize,
    split: usize,
    stride: usize,
    row_weights: Vec<F128>,
}
impl FactoredCubic {
    pub fn new(values: Vec<Triple>, factors: Vec<[F128; 2]>, claim: F128) -> Result<Self> {
        if factors.len() > 24 || values.len() > 1usize << factors.len() {
            return Err(invalid("factored cubic data exceeds its public cube"));
        }
        let original_count = values.len();
        let split = factors.len().min(LOW_BLOCK_BITS);
        let stride = 1usize << split;
        let row_weights = product_prefix(&factors[split..], original_count.div_ceil(stride));
        Ok(Self {
            values,
            factors,
            axis: 0,
            scale: F128::ONE,
            claim,
            original_count,
            split,
            stride,
            row_weights,
        })
    }
    pub fn rounds(&self) -> usize {
        self.factors.len() - self.axis
    }
    pub fn claim(&self) -> F128 {
        self.claim
    }
    pub fn data_capacity_bytes(&self) -> usize {
        self.values.capacity() * std::mem::size_of::<Triple>()
    }
    pub fn public_capacity_bytes(&self) -> usize {
        self.factors.capacity() * std::mem::size_of::<[F128; 2]>()
            + self.row_weights.capacity() * 16
    }
    fn live_row(&self, row: usize) -> usize {
        self.original_count
            .saturating_sub(row * self.stride)
            .min(self.stride)
            .div_ceil(1usize << self.axis)
    }
    /// Weighted constant/quadratic residual moments; the optional linear
    /// moment handles a zero leaf without division. No weight column is built.
    fn moments<const LINEAR: bool>(&self) -> [F128; 3] {
        if self.values.is_empty() || self.scale == F128::ZERO {
            return [F128::ZERO; 3];
        }
        if self.axis < self.split {
            let remaining = &self.factors[self.axis + 1..self.split];
            let low = product_prefix(remaining, 1usize << remaining.len());
            parallel::map_reduce(
                self.row_weights.len(),
                || [F128::ZERO; 3],
                |row| {
                    let scale = self.scale * self.row_weights[row];
                    if scale == F128::ZERO {
                        return [F128::ZERO; 3];
                    }
                    let start = row * self.stride;
                    let live = self.live_row(row);
                    row_moments::<LINEAR>(&self.values[start..start + live], &low)
                        .map(|x| scale * x)
                },
                |a, b| std::array::from_fn(|i| a[i] + b[i]),
            )
        } else {
            // The high phase has at most ceil(original_count/128) triples.
            // Its short public lookup is factored into low and high blocks.
            let remaining = &self.factors[self.axis + 1..];
            let low_bits = remaining.len().min(8);
            let pairs = self.values.len().div_ceil(2);
            let block = 1usize << low_bits;
            let jobs = pairs.div_ceil(block);
            let low = product_prefix(&remaining[..low_bits], block);
            let high = product_prefix(&remaining[low_bits..], jobs);
            parallel::map_reduce(
                jobs,
                || [F128::ZERO; 3],
                |job| {
                    let scale = self.scale * high[job];
                    if scale == F128::ZERO {
                        return [F128::ZERO; 3];
                    }
                    let start = 2 * job * block;
                    let end = self.values.len().min(start + 2 * block);
                    row_moments::<LINEAR>(&self.values[start..end], &low).map(|x| scale * x)
                },
                |a, b| std::array::from_fn(|i| a[i] + b[i]),
            )
        }
    }
    /// The same full cubic coefficients as the old dense table. The incoming
    /// claim is generally nonzero after RS64 polynomial evaluation.
    pub fn message(&self) -> Result<[F128; 4]> {
        if self.rounds() == 0 {
            return Err(invalid("factored cubic has no remaining round"));
        }
        let [leaf0, leaf1] = self.factors[self.axis];
        let slope = leaf0 + leaf1;
        let mut h = if leaf1 == F128::ZERO {
            self.moments::<true>()
        } else {
            self.moments::<false>()
        };
        if leaf1 != F128::ZERO {
            h[1] = (self.claim + slope * h[0]) * leaf1.inv() + h[2];
        }
        Ok([
            leaf0 * h[0],
            leaf0 * h[1] + slope * h[0],
            leaf0 * h[2] + slope * h[1],
            slope * h[2],
        ])
    }
    /// Bind only a/b/c. The first seven coordinates stay in their original
    /// fixed blocks, then only the collapsed block heads need compaction.
    pub fn bind(&mut self, r: F128, polynomial: [F128; 4]) -> Result<()> {
        if self.rounds() == 0 {
            return Err(invalid("factored cubic bind exceeds its public cube"));
        }
        if self.axis < self.split {
            let divisor = 1usize << self.axis;
            parallel::chunks_mut(&mut self.values, self.stride, |_, row| {
                let live = row.len().div_ceil(divisor);
                bind_prefix(row, live, r);
            });
        } else {
            const CHUNK: usize = 4096;
            let old_len = self.values.len();
            parallel::chunks_mut(&mut self.values, CHUNK, |_, row| {
                let live = row.len();
                bind_prefix(row, live, r);
            });
            for job in 1..old_len.div_ceil(CHUNK) {
                let start = job * CHUNK;
                let length = (old_len - start).min(CHUNK).div_ceil(2);
                self.values
                    .copy_within(start..start + length, job * (CHUNK / 2));
            }
            self.values.truncate(old_len.div_ceil(2));
        }
        let [a, b] = self.factors[self.axis];
        self.scale *= a + r * (a + b);
        self.claim = poly_eval(&polynomial, r);
        self.axis += 1;
        if self.axis == self.split && self.split != 0 {
            let rows = self.original_count.div_ceil(self.stride);
            for row in 1..rows {
                self.values[row] = self.values[row * self.stride];
            }
            self.values.truncate(rows);
        }
        Ok(())
    }
    pub fn terminal(&self) -> Result<[F128; 4]> {
        if self.rounds() != 0 {
            return Err(invalid("factored cubic terminal requested before binding"));
        }
        let [a, b, c] = self.values.first().copied().unwrap_or(ZERO);
        Ok([self.scale, a, b, c])
    }
}

#[inline]
fn row_moments<const LINEAR: bool>(values: &[Triple], weights: &[F128]) -> [F128; 3] {
    let mut out = [F128Unreduced::ZERO; 3];
    for (pair, &weight) in weights.iter().enumerate().take(values.len().div_ceil(2)) {
        let a = values[2 * pair];
        let b = values.get(2 * pair + 1).copied().unwrap_or(ZERO);
        out[0] ^= weight.mul_unreduced(a[0] * a[1] + a[2]);
        out[2] ^= weight.mul_unreduced((a[0] + b[0]) * (a[1] + b[1]));
        if LINEAR {
            out[1] ^= weight.mul_unreduced(a[0] * b[1] + b[0] * a[1] + a[2] + b[2]);
        }
    }
    out.map(F128Unreduced::reduce)
}
#[inline]
fn bind_prefix(values: &mut [Triple], live: usize, r: F128) {
    for i in 0..live.div_ceil(2) {
        let a = values[2 * i];
        let b = if 2 * i + 1 < live {
            values[2 * i + 1]
        } else {
            ZERO
        };
        values[i] = std::array::from_fn(|j| a[j] + r * (a[j] + b[j]));
    }
}

pub(crate) fn prove(
    values: Vec<Triple>,
    factors: Vec<[F128; 2]>,
    claim: F128,
    ps: &mut ProverState,
) -> Result<(Vec<F128>, [F128; 4])> {
    let mut state = FactoredCubic::new(values, factors, claim)?;
    let mut point = Vec::with_capacity(state.rounds());
    let _span = tracing::info_span!("Word factored cubic product sumcheck").entered();
    while state.rounds() != 0 {
        let p = tracing::info_span!("Word factored cubic response").in_scope(|| state.message())?;
        // Full polynomial, unchanged serializer and challenge position.
        ps.add_round_poly(&p, false);
        let r = ps.sample();
        point.push(r);
        tracing::info_span!("Word factored cubic binds").in_scope(|| state.bind(r, p))?;
    }
    Ok((point, state.terminal()?))
}
