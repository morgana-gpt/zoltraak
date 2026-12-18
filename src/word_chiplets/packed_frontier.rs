//! One packed first word-frontier response, followed by half-sized field tables.
//! Input scales stay inside Phi; outer batches and sampled mixtures stay out.
use super::{
    bit_bridge::WordFunctional, factored::ImageTerm, primary::intervals, staged_prefix::Pair,
};
use crate::kernels::packed::BitColumnWeights;
use crate::verifier::prover::tiles::Piece;
use crate::{E, Error, ErrorPath, Result};
use primitives::{
    field::{F64, F128, F128Unreduced},
    multilinear::eq_table_serial,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
fn native(x: E) -> F128 {
    F128::new(x.c0, x.c1)
}
fn scalar(x: F128) -> E {
    E::new(x.c0, x.c1)
}
fn invalid(s: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, s)
}
fn point(term: &ImageTerm) -> &[E] {
    match term {
        ImageTerm::Point(t) => &t.point,
        ImageTerm::Additive { functional, .. } => functional.point(),
    }
}
fn suffix(point: &[E]) -> (E, &[E]) {
    point
        .split_first()
        .map_or((E::ZERO, &[]), |(&head, tail)| (head, tail))
}
fn key(point: &[E]) -> Vec<(u64, u64)> {
    point.iter().map(|x| (x.c0, x.c1)).collect()
}
fn eq(point: &[E], index: usize) -> F128 {
    point.iter().enumerate().fold(F128::ONE, |out, (i, &r)| {
        out * if index >> i & 1 == 0 {
            F128::ONE + native(r)
        } else {
            native(r)
        }
    })
}
fn apply(functional: &WordFunctional, x: F128) -> F128 {
    native(functional.apply_input(scalar(x)))
}

/// Two interleaved K lanes, with all equality factors applied to bit slices
/// before Phi. No N-word coefficient/even/odd tables are constructed.
fn paired_slices(words: &[u64], point: &[E]) -> [[F128; 64]; 2] {
    if words.is_empty() {
        return [[F128::ZERO; 64]; 2];
    }
    let low_bits = point.len().min(10);
    let low: Vec<_> = point[..low_bits].iter().copied().map(native).collect();
    let mut low = eq_table_serial(&low);
    low.resize(low.len().max(64), F128::ZERO);
    let map = BitColumnWeights::new(&low);
    let size = 1usize << low_bits;
    let blocks = words.len().div_ceil(2).div_ceil(size);
    let high: Vec<_> = point[low_bits..].iter().copied().map(native).collect();
    let high = crate::kernels::packed::eq_prefix(&high, blocks);
    let sums = parallel::fold_reduce(
        blocks,
        || [[F128Unreduced::ZERO; 64]; 2],
        |out, block| {
            let start = 2 * size * block;
            let data = &words[start..words.len().min(start + 2 * size)];
            for lane in 0..2 {
                let values = match low_bits {
                    0..=6 => map.fold_interleaved::<8, 2>(data, lane),
                    7 => map.fold_interleaved::<16, 2>(data, lane),
                    8 => map.fold_interleaved::<32, 2>(data, lane),
                    9 => map.fold_interleaved::<64, 2>(data, lane),
                    _ => map.fold_interleaved::<128, 2>(data, lane),
                };
                for bit in 0..64 {
                    out[lane][bit] ^= high[block].mul_unreduced(values[bit]);
                }
            }
        },
        |mut a, b| {
            for lane in 0..2 {
                for bit in 0..64 {
                    a[lane][bit] ^= b[lane][bit];
                }
            }
            a
        },
    );
    sums.map(|s| s.map(F128Unreduced::reduce))
}

struct NibbleMap {
    tables: [[F128; 16]; 32],
}
impl NibbleMap {
    fn new(images: [F128; 128]) -> Self {
        Self {
            tables: std::array::from_fn(|position| {
                let mut row = [F128::ZERO; 16];
                for mask in 1usize..16 {
                    let bit = mask.trailing_zeros() as usize;
                    row[mask] = row[mask ^ (1 << bit)] + images[4 * position + bit];
                }
                row
            }),
        }
    }
    fn apply(&self, x: F128) -> F128 {
        let mut out = F128::ZERO;
        for (limb, word) in [x.c0, x.c1].into_iter().enumerate() {
            for nibble in 0..16 {
                out += self.tables[16 * limb + nibble][((word >> (4 * nibble)) & 15) as usize];
            }
        }
        out
    }
}
fn basis(bit: usize) -> F128 {
    if bit < 64 {
        F128::new(1u64 << bit, 0)
    } else {
        F128::new(0, 1u64 << (bit - 64))
    }
}
struct UpdateGroup<'a> {
    point: &'a [E],
    linear: F128,
    images: Option<[F128; 128]>,
    correction: F128,
}

const PREFIX_CACHE_BYTES: usize = 16 << 20;
type PrefixKey = (Vec<(u64, u64)>, usize);

/// Prover-only sharing of exactly identical equality prefixes. Only planned
/// repeated uses are retained; a full/disabled cache computes the old prefix.
pub(super) struct EqualityPrefixCache {
    uses: BTreeMap<PrefixKey, usize>,
    tables: BTreeMap<PrefixKey, Arc<Vec<E>>>,
    limit: usize,
    retained_bytes: usize,
    peak_bytes: usize,
    hits: usize,
    misses: usize,
}
impl EqualityPrefixCache {
    pub fn for_ports(ports: &[PackedFrontierPort<'_>]) -> Self {
        Self::with_limit(ports, PREFIX_CACHE_BYTES)
    }
    pub fn with_limit(ports: &[PackedFrontierPort<'_>], limit: usize) -> Self {
        let mut uses = BTreeMap::new();
        for port in ports {
            let half = port.words.len().div_ceil(2);
            let unique: BTreeSet<_> = port
                .terms
                .iter()
                .map(|term| {
                    let (_, high) = suffix(point(term));
                    (key(high), half)
                })
                .collect();
            for key in unique {
                *uses.entry(key).or_insert(0usize) += 1;
            }
        }
        Self {
            uses,
            tables: BTreeMap::new(),
            limit,
            retained_bytes: 0,
            peak_bytes: 0,
            hits: 0,
            misses: 0,
        }
    }
    fn get(&mut self, point: &[E], length: usize) -> Arc<Vec<E>> {
        let key = (key(point), length);
        let remaining = self.uses.get_mut(&key).map_or(0, |uses| {
            *uses = uses.saturating_sub(1);
            *uses
        });
        if let Some(values) = self.tables.get(&key).cloned() {
            self.hits += 1;
            if remaining == 0 {
                let old = self.tables.remove(&key).unwrap();
                self.retained_bytes -= old.capacity() * std::mem::size_of::<E>();
            }
            return values;
        }
        self.misses += 1;
        let values = Arc::new(super::weight_table::scaled_eq_prefix(point, length, E::ONE));
        let bytes = values.capacity() * std::mem::size_of::<E>();
        if remaining != 0 && bytes <= self.limit.saturating_sub(self.retained_bytes) {
            self.retained_bytes += bytes;
            self.peak_bytes = self.peak_bytes.max(self.retained_bytes);
            self.tables.insert(key, values.clone());
        }
        values
    }
    pub fn statistics(&self) -> (usize, usize, usize) {
        (self.hits, self.misses, self.peak_bytes)
    }
}

/// Each task updates a disjoint weight block; every map remains independent.
fn add_weights(weights: &mut [F128], equality: &[E], apply: impl Fn(F128) -> F128 + Sync) {
    const BLOCK: usize = 4096;
    parallel::chunks_mut(weights, BLOCK, |block, outputs| {
        let start = block * BLOCK;
        let end = start + outputs.len();
        for (out, &weight) in outputs.iter_mut().zip(&equality[start..end]) {
            *out += apply(native(weight));
        }
    });
}

pub(super) struct PackedFrontierPort<'a> {
    words: &'a [u64],
    terms: Vec<&'a ImageTerm>,
}
impl<'a> PackedFrontierPort<'a> {
    pub fn new(words: &'a [u64], terms: Vec<&'a ImageTerm>) -> Result<Self> {
        for &term in &terms {
            let p = point(term);
            if p.len() > 24 || words.len() > 1usize << p.len() {
                return Err(invalid("packed frontier port exceeds its coefficient cube"));
            }
        }
        Ok(Self { words, terms })
    }
    pub fn first_coefficients(&self) -> [F128; 3] {
        if self.words.is_empty() {
            return [F128::ZERO; 3];
        }
        let mut ordinary = vec![];
        for &term in &self.terms {
            if let ImageTerm::Point(t) = term {
                for block in intervals(self.words.len() as u32) {
                    let free = block.log_size as usize;
                    ordinary.push(Piece {
                        base: block.start as usize,
                        point: t.point[..free].iter().copied().map(native).collect(),
                        scale: native(t.scale) * eq(&t.point[free..], block.start as usize >> free),
                    });
                }
            }
        }
        let mut polynomial = super::implicit_tiles::packed_message(&ordinary, self.words);
        let mut projections: BTreeMap<Vec<(u64, u64)>, [[F128; 64]; 2]> = BTreeMap::new();
        for &term in &self.terms {
            if let ImageTerm::Additive {
                scale, functional, ..
            } = term
            {
                let (p0, high) = suffix(functional.point());
                let slices = projections.entry(key(high)).or_insert_with(|| {
                    tracing::info_span!("Word frontier paired slice projection")
                        .in_scope(|| paired_slices(self.words, high))
                });
                let (mut constant, mut quadratic) = (F128::ZERO, F128::ZERO);
                for bit in 0..64 {
                    constant += apply(functional, (F128::ONE + native(p0)) * slices[0][bit])
                        .mul_base(F64(1u64 << bit));
                    quadratic += apply(functional, slices[0][bit] + slices[1][bit])
                        .mul_base(F64(1u64 << bit));
                }
                if self.words.len() % 2 != 0 {
                    let last = self.words.len() / 2;
                    quadratic += apply(functional, native(p0) * eq(high, last))
                        .mul_base(F64(*self.words.last().unwrap()));
                }
                polynomial[0] += native(*scale) * constant;
                polynomial[2] += native(*scale) * quadratic;
            }
        }
        polynomial
    }
    /// Build one updated map per distinct high suffix, never two old-Phi
    /// evaluations per record. All source high selectors stay in the map input.
    #[allow(dead_code)]
    pub fn bind_first(self, r: F128) -> Pair {
        let mut cache = EqualityPrefixCache::with_limit(&[], 0);
        self.bind_first_cached(r, &mut cache)
    }
    pub fn bind_first_cached(self, r: F128, cache: &mut EqualityPrefixCache) -> Pair {
        let half = self.words.len().div_ceil(2);
        let padded = half.next_multiple_of(2);
        let mut weights = tracing::info_span!("Word frontier first-bind weight allocation")
            .in_scope(|| {
                let mut weights = vec![F128::ZERO; padded];
                weights.truncate(half);
                weights
            });
        let groups = {
            let _span = tracing::info_span!("Word frontier first-bind map images").entered();
            let mut groups: BTreeMap<Vec<(u64, u64)>, UpdateGroup<'a>> = BTreeMap::new();
            for &term in &self.terms {
                let (p0, high) = suffix(point(term));
                let p0 = native(p0);
                let group = groups.entry(key(high)).or_insert_with(|| UpdateGroup {
                    point: high,
                    linear: F128::ZERO,
                    images: None,
                    correction: F128::ZERO,
                });
                match term {
                    ImageTerm::Point(t) => {
                        let scale = native(t.scale);
                        group.linear += scale * (F128::ONE + p0 + r);
                        if self.words.len() % 2 != 0 {
                            group.correction += scale * r * p0 * eq(high, half - 1);
                        }
                    }
                    ImageTerm::Additive {
                        scale, functional, ..
                    } => {
                        let scale = native(*scale);
                        let images = group.images.get_or_insert([F128::ZERO; 128]);
                        for (bit, image) in images.iter_mut().enumerate() {
                            let value = basis(bit);
                            *image += scale
                                * (apply(functional, (F128::ONE + p0) * value)
                                    + r * apply(functional, value));
                        }
                        if self.words.len() % 2 != 0 {
                            group.correction +=
                                scale * r * apply(functional, p0 * eq(high, half - 1));
                        }
                    }
                }
            }
            groups
        };
        for group in groups.into_values() {
            let eqs = tracing::info_span!("Word frontier first-bind equality prefix")
                .in_scope(|| cache.get(group.point, half));
            if let Some(mut images) = group.images {
                let map =
                    tracing::info_span!("Word frontier first-bind nibble tables").in_scope(|| {
                        for (bit, image) in images.iter_mut().enumerate() {
                            *image += group.linear * basis(bit);
                        }
                        NibbleMap::new(images)
                    });
                tracing::info_span!("Word frontier first-bind weight application").in_scope(|| {
                    add_weights(&mut weights, &eqs, |weight| map.apply(weight));
                });
            } else {
                tracing::info_span!("Word frontier first-bind weight application").in_scope(|| {
                    add_weights(&mut weights, &eqs, |weight| group.linear * weight);
                });
            }
            if self.words.len() % 2 != 0 {
                weights[half - 1] += group.correction;
            }
        }
        let mut values = tracing::info_span!("Word frontier first-bind values").in_scope(|| {
            parallel::map_collect(padded, |i| {
                if i >= half {
                    return F128::ZERO;
                }
                let a = self.words[2 * i];
                let b = self.words.get(2 * i + 1).copied().unwrap_or(0);
                F128::from(F64(a)) + r.mul_base(F64(a ^ b))
            })
        });
        values.truncate(half);
        Pair::field(weights, values)
    }
}
