//! Ring-switch a chiplet's Boolean slice claims to a K-word functional.
//!
//! If `s[i] = sum_u eq(r,u) bit_i(D[u])`, additivity of Phi over GF(2)
//! gives `sum_i X^i Phi(s[i]) = sum_u Phi(eq(r,u)) D[u]`. The right side
//! is K-linear in the word image D and can be pulled back through the public
//! secondary tiling and universal K-linear matrix.
//!
//! The 64 slices must already be bound by the chiplet reduction and transcript
//! before sampling Phi. This module does not prove a chiplet relation or
//! authenticate the resulting word functional: those remain caller obligations.
use crate::{E, K};

pub const MAP_WIDTH: usize = 8;
pub const MAP_CHALLENGES: usize = 2 * MAP_WIDTH;
pub const WORD_BITS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeError {
    SuffixTooWide,
    PointWidthMismatch,
    PrefixOutsideDomain,
}

/// The pinned two-stage additive map, including its 64 Frobenius coefficients.
/// A constructor from explicit challenges is useful algebraically; in a proof,
/// use Fiat-Shamir challenges sampled only after every slice claim is fixed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RingMap {
    f: [E; MAP_WIDTH],
    g: [E; MAP_WIDTH],
    coefficients: [E; WORD_BITS],
    // Phi is GF(2)-linear. A fixed 8 KiB table applies it with 32 nibble
    // lookups and XORs, rather than 16 field products per image word.
    nibbles: [[E; 16]; 32],
}

impl RingMap {
    pub fn from_challenges(challenges: [E; MAP_CHALLENGES]) -> Self {
        let f: [E; MAP_WIDTH] = challenges[..MAP_WIDTH].try_into().unwrap();
        let g: [E; MAP_WIDTH] = challenges[MAP_WIDTH..].try_into().unwrap();
        let coefficients = leanvm_verifier::ring_switch::ring_coefficients(&f, &g)
            .try_into()
            .unwrap();
        let nibbles = std::array::from_fn(|position| {
            let basis: [E; 4] = std::array::from_fn(|bit| {
                let i = 4 * position + bit;
                let value = if i < 64 {
                    E::new(1u64 << i, 0)
                } else {
                    E::new(0, 1u64 << (i - 64))
                };
                apply_stages(value, &f, &g)
            });
            let mut table = [E::ZERO; 16];
            for mask in 1usize..16 {
                let bit = mask.trailing_zeros() as usize;
                table[mask] = table[mask ^ (1 << bit)] + basis[bit];
            }
            table
        });
        Self {
            f,
            g,
            coefficients,
            nibbles,
        }
    }

    /// Phi(v) = sum_p f[p] (sum_b g[b] v^(2^b))^(2^(8p)).
    pub fn apply(&self, value: E) -> E {
        let mut out = E::ZERO;
        for (limb, word) in [value.c0, value.c1].into_iter().enumerate() {
            for i in 0..16 {
                out += self.nibbles[16 * limb + i][((word >> (4 * i)) & 15) as usize];
            }
        }
        out
    }

    pub fn target(&self, slices: &[E; WORD_BITS]) -> E {
        leanvm_verifier::ring_switch::ring_target(slices, &self.f, &self.g)
    }

    /// Algebraic reduction only. It neither reads nor verifies the slice claim.
    pub fn reduce(
        &self,
        point: Vec<E>,
        slices: &[E; WORD_BITS],
    ) -> Result<(E, WordFunctional), BridgeError> {
        self.reduce_scaled(point, slices, E::ONE)
    }

    /// Reduce a slice claim already multiplied by `input_scale`.
    /// For several ports combined before normalization, apply `target` once
    /// to the combined slices and return one `word_functional` per port.
    pub fn reduce_scaled(
        &self,
        point: Vec<E>,
        slices: &[E; WORD_BITS],
        input_scale: E,
    ) -> Result<(E, WordFunctional), BridgeError> {
        Ok((
            self.target(slices),
            self.word_functional(point, input_scale)?,
        ))
    }

    /// q(u) = Phi(input_scale * eq(point,u)). In general this is different
    /// from input_scale * Phi(eq(point,u)): Phi is only GF(2)-linear.
    pub fn word_functional(
        &self,
        point: Vec<E>,
        input_scale: E,
    ) -> Result<WordFunctional, BridgeError> {
        if point.len() >= usize::BITS as usize {
            return Err(BridgeError::SuffixTooWide);
        }
        let mut power = input_scale;
        let coefficients = std::array::from_fn(|i| {
            let c = self.coefficients[i] * power;
            power = power.square();
            c
        });
        Ok(WordFunctional {
            point,
            input_scale,
            coefficients,
            map: self.clone(),
        })
    }
}

/// Public q(u) = Phi(alpha * eq(r,u)). Its MLE has 64 rank-one Frobenius terms:
/// q(t) = sum_k c[k] alpha^(2^k) product_j (1 + r[j]^(2^k) + t[j]).
/// This is a word functional; it is not an arbitrary bit-plane opening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordFunctional {
    point: Vec<E>,
    input_scale: E,
    coefficients: [E; WORD_BITS],
    map: RingMap,
}

impl WordFunctional {
    /// Combine only the inputs of one unchanged Phi/equality kernel. Outer
    /// batching and image coefficients are deliberately not part of this API.
    /// Both stored forms of the input scale are updated, so later MLE methods
    /// retain exactly the same invariant as `RingMap::word_functional`.
    pub fn try_add_inputs(&self, other: &Self) -> Option<Self> {
        if !self.shares_input_kernel(other) {
            return None;
        }
        Some(Self {
            point: self.point.clone(),
            input_scale: self.input_scale + other.input_scale,
            coefficients: std::array::from_fn(|i| self.coefficients[i] + other.coefficients[i]),
            map: self.map.clone(),
        })
    }

    pub(crate) fn shares_input_kernel(&self, other: &Self) -> bool {
        self.point == other.point && self.map == other.map
    }

    /// The additive map whose Boolean address weights are
    /// `apply_input(eq(point, address))`. This is not its MLE at a field point.
    pub fn apply_input(&self, value: E) -> E {
        self.map
            .apply(super::weight_table::multiply(self.input_scale, value))
    }

    pub fn point(&self) -> &[E] {
        &self.point
    }

    pub fn coefficients(&self) -> &[E; WORD_BITS] {
        &self.coefficients
    }

    pub fn input_scale(&self) -> E {
        self.input_scale
    }

    pub fn domain_size(&self) -> usize {
        1usize << self.point.len()
    }

    /// Weight at one Boolean word address. Addresses outside the cube reject.
    pub fn weight(&self, address: usize) -> Result<E, BridgeError> {
        if address >= self.domain_size() {
            return Err(BridgeError::PrefixOutsideDomain);
        }
        Ok(self
            .map
            .apply(self.input_scale * eq_index(&self.point, address)))
    }

    /// Materialize only a requested live prefix, for an initial implementation
    /// of the public matrix adjoint. There is no word-to-64-bit table here.
    pub fn weights_prefix(&self, live_words: usize) -> Result<Vec<E>, BridgeError> {
        if live_words > self.domain_size() {
            return Err(BridgeError::PrefixOutsideDomain);
        }
        let mut weights =
            super::weight_table::scaled_eq_prefix(&self.point, live_words, self.input_scale);
        for weight in &mut weights {
            *weight = self.map.apply(*weight);
        }
        Ok(weights)
    }

    /// Exact coefficients on a requested address interval, preserving the
    /// original input scale and all fixed high selectors inside Phi.
    pub fn weights_range(&self, start: usize, length: usize) -> Result<Vec<E>, BridgeError> {
        let mut weights =
            super::weight_table::scaled_eq_range(&self.point, start, length, self.input_scale)
                .ok_or(BridgeError::PrefixOutsideDomain)?;
        for weight in &mut weights {
            *weight = self.map.apply(*weight);
        }
        Ok(weights)
    }

    /// Reuse caller-owned bounded scratch; invalid ranges leave it untouched.
    pub fn weights_range_into(&self, start: usize, output: &mut [E]) -> Result<(), BridgeError> {
        super::weight_table::scaled_eq_range_into(&self.point, start, output, self.input_scale)
            .ok_or(BridgeError::PrefixOutsideDomain)?;
        for weight in output {
            *weight = self.map.apply(*weight);
        }
        Ok(())
    }

    /// Additivity gives sum_i Phi(alpha·eq(r,i)) = Phi(alpha·sum_i eq(r,i)).
    /// Any image-row constant or outer E batch scale remains outside Phi.
    pub fn sum_range(&self, start: usize, length: usize) -> Result<E, BridgeError> {
        let mass =
            super::weight_table::scaled_eq_range_sum(&self.point, start, length, self.input_scale)
                .ok_or(BridgeError::PrefixOutsideDomain)?;
        Ok(self.map.apply(mass))
    }

    /// Evaluate the full public weight MLE without building its dense table.
    pub fn mle_at(&self, point: &[E]) -> Result<E, BridgeError> {
        self.prefix_mle_at(point, self.domain_size())
    }

    /// Evaluate the weight MLE after masking absent word positions to zero.
    /// The prefix condition matters: the full-cube rank-one formula cannot
    /// simply be used for a ragged vector whose missing coefficients are zero.
    pub fn prefix_mle_at(&self, point: &[E], live_words: usize) -> Result<E, BridgeError> {
        if point.len() != self.point.len() {
            return Err(BridgeError::PointWidthMismatch);
        }
        if live_words > self.domain_size() {
            return Err(BridgeError::PrefixOutsideDomain);
        }
        let mut frobenius = self.point.clone();
        let mut out = E::ZERO;
        for &coefficient in &self.coefficients {
            let low: Vec<_> = frobenius
                .iter()
                .zip(point)
                .map(|(&a, &b)| (E::ONE + a) * (E::ONE + b))
                .collect();
            let high: Vec<_> = frobenius.iter().zip(point).map(|(&a, &b)| a * b).collect();
            out += coefficient * prefix_product(&low, &high, live_words);
            for value in &mut frobenius {
                *value = value.square();
            }
        }
        Ok(out)
    }

    /// Reference word dot product, including implicit zero padding. Actual
    /// authentication is performed by the caller's word commitment opening.
    pub fn evaluate_words(&self, words: &[u64]) -> Result<E, BridgeError> {
        if words.len() > self.domain_size() {
            return Err(BridgeError::PrefixOutsideDomain);
        }
        Ok(words
            .iter()
            .enumerate()
            .fold(E::ZERO, |sum, (address, &word)| {
                sum + self
                    .map
                    .apply(self.input_scale * eq_index(&self.point, address))
                    * K(word)
            }))
    }
}

fn apply_stages(value: E, f: &[E; MAP_WIDTH], g: &[E; MAP_WIDTH]) -> E {
    let mut power = value;
    let mut psi = E::ZERO;
    for &g in g {
        psi += g * power;
        power = power.square();
    }
    let mut out = E::ZERO;
    for &f in f {
        out += f * psi;
        for _ in 0..MAP_WIDTH {
            psi = psi.square();
        }
    }
    out
}

fn eq_index(point: &[E], address: usize) -> E {
    point.iter().enumerate().fold(E::ONE, |out, (i, &r)| {
        out * if address >> i & 1 == 0 { E::ONE + r } else { r }
    })
}

/// Sum_{u < bound} product_i (if u_i = 0 { low_i } else { high_i }).
fn prefix_product(low: &[E], high: &[E], bound: usize) -> E {
    debug_assert_eq!(low.len(), high.len());
    if bound == 1usize << low.len() {
        return low
            .iter()
            .zip(high)
            .fold(E::ONE, |out, (&a, &b)| out * (a + b));
    }
    let mut less = E::ZERO;
    let mut equal = E::ONE;
    for i in (0..low.len()).rev() {
        less *= low[i] + high[i];
        if bound >> i & 1 != 0 {
            less += equal * low[i];
            equal *= high[i];
        } else {
            equal *= low[i];
        }
    }
    less
}

/// Reference slice folding from words: 64 output scalars, not 64·N bit cells.
/// A chiplet reduction must bind the equivalent slice claims itself.
pub fn slice_claims(words: &[u64], point: &[E]) -> Result<[E; WORD_BITS], BridgeError> {
    if point.len() >= usize::BITS as usize {
        return Err(BridgeError::SuffixTooWide);
    }
    if words.len() > 1usize << point.len() {
        return Err(BridgeError::PrefixOutsideDomain);
    }
    let mut slices = [E::ZERO; WORD_BITS];
    for (address, &word) in words.iter().enumerate() {
        let weight = eq_index(point, address);
        let mut bits = word;
        while bits != 0 {
            slices[bits.trailing_zeros() as usize] += weight;
            bits &= bits - 1;
        }
    }
    Ok(slices)
}

/// The exact sampling sequence used by the pinned native ring-switch helper.
/// It is written here to retain the structured coefficients, which that
/// helper's opaque evaluator does not expose. All slice messages, including
/// those of other chiplets sharing this map, must have been read first.
pub fn read_map(
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<RingMap, leanvm_verifier::VerifierError> {
    transcript.grind_check(leanvm_verifier::BATCH_GRINDING_BITS)?;
    let challenges = std::array::from_fn(|_| transcript.sample());
    Ok(RingMap::from_challenges(challenges))
}

/// Prover mirror of `read_map`; it consumes no slice data itself.
#[cfg(feature = "prover")]
pub fn sample_map(transcript: &mut primitives::transcript::ProverState) -> RingMap {
    {
        let _span = tracing::info_span!("Word ring map grind").entered();
        transcript.grind(leanvm_verifier::BATCH_GRINDING_BITS);
    }
    let challenges = std::array::from_fn(|_| {
        let [a, b] = transcript.sample().to_limbs();
        E::new(a, b)
    });
    tracing::info_span!("Word ring map construction")
        .in_scope(|| RingMap::from_challenges(challenges))
}
