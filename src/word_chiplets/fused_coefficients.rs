//! Public coefficient MLE after routing local word functionals through T2 only.
//! The remaining image-to-M-to-T1 authentication is a separate obligation.
use crate::{E, Error, ErrorPath, ErrorType, Result};
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dimensions {
    pub visit_bits: u8,
    pub row_bits: u8,
    pub component_bits: u8,
}
impl Dimensions {
    pub fn coordinates(self) -> usize {
        usize::from(self.visit_bits) + usize::from(self.row_bits) + usize::from(self.component_bits)
    }
    fn validate(self) -> Result<()> {
        if self.visit_bits > 32 || self.row_bits > 32 || self.component_bits > 32 {
            return Err(invalid("canonical routed axes exceed u32 address widths"));
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowShape {
    pub component: u32,
    pub row: u32,
    pub live_visits: u32,
}
/// q(u)=scale*sum_i coefficients[i]*eq(point,u)^(2^i). Coefficients
/// may describe an ordinary equality (only coefficient zero is one) or an
/// additive/F2-linear bridge. No affine offset is added to the ring map.
#[derive(Clone, Debug)]
pub struct LocalFunctional {
    pub point: Vec<E>,
    pub scale: E,
    pub coefficients: [E; 64],
}
impl LocalFunctional {
    pub fn ordinary(point: Vec<E>, scale: E) -> Self {
        let mut coefficients = [E::ZERO; 64];
        coefficients[0] = E::ONE;
        Self {
            point,
            scale,
            coefficients,
        }
    }
    fn active_coefficients(&self) -> usize {
        self.coefficients
            .iter()
            .rposition(|&x| x != E::ZERO)
            .map_or(0, |i| i + 1)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoutePiece {
    pub functional: usize,
    pub component: u32,
    pub row: u32,
    pub local_visit_start: u32,
    pub dense_start: u64,
    pub visit_log: u8,
}
#[derive(Clone, Debug)]
pub struct RoutedCoefficients {
    dimensions: Dimensions,
    rows: Vec<RowShape>,
    functions: Vec<LocalFunctional>,
    pieces: Vec<RoutePiece>,
    row_indices: BTreeMap<(u32, u32), usize>,
    row_pieces: Vec<Vec<usize>>,
}
fn invalid(message: &'static str) -> Error {
    Error::new(ErrorPath::Statement, ErrorType::MustNotHappen, message)
}
#[inline]
fn mul(a: E, b: E) -> E {
    super::weight_table::multiply(a, b)
}
fn fits(bits: u8, address: u32) -> bool {
    u64::from(address) < (1u64 << bits)
}
fn equality_at_address(point: &[E], address: u64) -> E {
    point
        .iter()
        .enumerate()
        .fold(E::ONE, |product, (bit, &coordinate)| {
            mul(
                product,
                if address >> bit & 1 == 0 {
                    E::ONE + coordinate
                } else {
                    coordinate
                },
            )
        })
}
impl RoutedCoefficients {
    pub fn new(
        dimensions: Dimensions,
        mut rows: Vec<RowShape>,
        functions: Vec<LocalFunctional>,
        pieces: Vec<RoutePiece>,
    ) -> Result<Self> {
        dimensions.validate()?;
        rows.sort_unstable_by_key(|r| (r.component, r.row));
        let mut row_indices = BTreeMap::new();
        for (index, row) in rows.iter().enumerate() {
            if !fits(dimensions.component_bits, row.component)
                || !fits(dimensions.row_bits, row.row)
                || u64::from(row.live_visits) > (1u64 << dimensions.visit_bits)
                || row_indices
                    .insert((row.component, row.row), index)
                    .is_some()
            {
                return Err(invalid(
                    "canonical row shape is duplicate or outside its axes",
                ));
            }
        }
        if functions.iter().any(|f| f.point.len() >= 64) {
            return Err(invalid("local functional point exceeds address width"));
        }
        let mut row_pieces = vec![vec![]; rows.len()];
        for (index, piece) in pieces.iter().enumerate() {
            let function = functions
                .get(piece.functional)
                .ok_or_else(|| invalid("unknown routed local functional"))?;
            let row_index = *row_indices
                .get(&(piece.component, piece.row))
                .ok_or_else(|| invalid("routed piece has no canonical row"))?;
            if piece.visit_log > dimensions.visit_bits
                || usize::from(piece.visit_log) > function.point.len()
            {
                return Err(invalid(
                    "routed tile exceeds visit or local point dimensions",
                ));
            }
            let size = 1u64 << piece.visit_log;
            let local = u64::from(piece.local_visit_start);
            if local % size != 0
                || piece.dense_start % size != 0
                || local
                    .checked_add(size)
                    .is_none_or(|end| end > u64::from(rows[row_index].live_visits))
                || piece
                    .dense_start
                    .checked_add(size)
                    .is_none_or(|end| end > (1u64 << function.point.len()))
            {
                return Err(invalid(
                    "routed tile is misaligned or outside a live prefix",
                ));
            }
            row_pieces[row_index].push(index);
        }
        Ok(Self {
            dimensions,
            rows,
            functions,
            pieces,
            row_indices,
            row_pieces,
        })
    }
    pub fn dimensions(&self) -> Dimensions {
        self.dimensions
    }
    pub fn rows(&self) -> &[RowShape] {
        &self.rows
    }
    pub fn pieces(&self) -> &[RoutePiece] {
        &self.pieces
    }
    pub fn functions(&self) -> &[LocalFunctional] {
        &self.functions
    }
    pub fn live_words(&self) -> Result<usize> {
        self.rows.iter().try_fold(0usize, |sum, row| {
            sum.checked_add(row.live_visits as usize)
                .ok_or_else(|| invalid("canonical live image count overflows usize"))
        })
    }
    pub fn row_index(&self, component: u32, row: u32) -> Option<usize> {
        self.row_indices.get(&(component, row)).copied()
    }
    /// Exact multilinear extension of the Boolean routed coefficient table.
    /// It never evaluates Phi(eq(r,z)) as a shortcut at an off-cube point.
    pub fn evaluate(&self, point: &[E]) -> Result<E> {
        if point.len() != self.dimensions.coordinates() {
            return Err(invalid("canonical coefficient point width mismatch"));
        }
        let (visit, rest) = point.split_at(self.dimensions.visit_bits as usize);
        let (row, component) = rest.split_at(self.dimensions.row_bits as usize);
        let mut kernels: BTreeMap<(usize, u8), [E; 64]> = BTreeMap::new();
        let mut total = E::ZERO;
        for piece in &self.pieces {
            let function = &self.functions[piece.functional];
            let active = function.active_coefficients();
            if active == 0 || function.scale == E::ZERO {
                continue;
            }
            let free = piece.visit_log as usize;
            let kernel = kernels
                .entry((piece.functional, piece.visit_log))
                .or_insert_with(|| {
                    let mut powers = function.point[..free].to_vec();
                    let mut values = [E::ZERO; 64];
                    for value in &mut values[..active] {
                        *value = powers
                            .iter()
                            .zip(&visit[..free])
                            .fold(E::ONE, |product, (&r, &z)| mul(product, E::ONE + r + z));
                        for power in &mut powers {
                            *power = mul(*power, *power);
                        }
                    }
                    values
                });
            let mut high = equality_at_address(&function.point[free..], piece.dense_start >> free);
            let mut inner = E::ZERO;
            for (&coefficient, &kernel) in function.coefficients[..active]
                .iter()
                .zip(&kernel[..active])
            {
                inner += mul(coefficient, mul(high, kernel));
                high = mul(high, high);
            }
            let selectors = mul(
                equality_at_address(component, u64::from(piece.component)),
                mul(
                    equality_at_address(row, u64::from(piece.row)),
                    equality_at_address(&visit[free..], u64::from(piece.local_visit_start) >> free),
                ),
            );
            total += mul(selectors, mul(function.scale, inner));
        }
        Ok(total)
    }
}

#[cfg(feature = "prover")]
mod materialize {
    use super::*;
    use primitives::field::F128;
    fn native(x: E) -> F128 {
        F128::new(x.c0, x.c1)
    }
    enum AdditiveMap {
        Linear(F128),
        Nibbles(Box<[[F128; 16]; 32]>),
    }
    impl AdditiveMap {
        fn new(coefficients: &[E; 64]) -> Self {
            if coefficients[1..].iter().all(|&x| x == E::ZERO) {
                return Self::Linear(native(coefficients[0]));
            }
            let coefficients = coefficients.map(native);
            let mut images = [F128::ZERO; 128];
            for (bit, image) in images.iter_mut().enumerate() {
                let mut power = if bit < 64 {
                    F128::new(1u64 << bit, 0)
                } else {
                    F128::new(0, 1u64 << (bit - 64))
                };
                for &coefficient in &coefficients {
                    *image += coefficient * power;
                    power = power * power;
                }
            }
            let tables = std::array::from_fn(|position| {
                let mut table = [F128::ZERO; 16];
                for mask in 1usize..16 {
                    let bit = mask.trailing_zeros() as usize;
                    table[mask] = table[mask ^ (1 << bit)] + images[4 * position + bit];
                }
                table
            });
            Self::Nibbles(Box::new(tables))
        }
        fn apply(&self, value: F128) -> F128 {
            match self {
                Self::Linear(coefficient) => *coefficient * value,
                Self::Nibbles(tables) => {
                    let mut out = F128::ZERO;
                    for (limb, word) in [value.c0, value.c1].into_iter().enumerate() {
                        for nibble in 0..16 {
                            out +=
                                tables[16 * limb + nibble][((word >> (4 * nibble)) & 15) as usize];
                        }
                    }
                    out
                }
            }
        }
    }
    const PREFIX_CACHE_BYTES: usize = 16 << 20;
    const WEIGHT_BLOCK_ENTRIES: usize = 4096;
    type PrefixKey = (Vec<(u64, u64)>, usize);
    fn prefix_key(point: &[E], length: usize) -> PrefixKey {
        (point.iter().map(|r| (r.c0, r.c1)).collect(), length)
    }

    /// Immutable shared tensors selected before the global block dispatch.
    /// Unselected tensors are evaluated only on a block-sized intersection.
    struct PrefixTables {
        tables: BTreeMap<PrefixKey, Vec<E>>,
        groups: usize,
        requested_words: u128,
        unique_words: u128,
        retained_bytes: usize,
    }
    impl PrefixTables {
        fn prepare(functions: &[LocalFunctional], pieces: &[RoutePiece], limit: usize) -> Self {
            let mut requests: BTreeMap<PrefixKey, (usize, usize)> = BTreeMap::new();
            let mut requested_words = 0u128;
            for (index, piece) in pieces.iter().enumerate() {
                let free = piece.visit_log as usize;
                let length = 1usize << free;
                requested_words += length as u128;
                let key = prefix_key(&functions[piece.functional].point[..free], length);
                requests.entry(key).or_insert((0, index)).0 += 1;
            }
            let unique_words = requests.keys().map(|key| key.1 as u128).sum();
            // Selection depends only on exact point identity and public tensor
            // geometry. This affects prover scratch/work, never the statement.
            let mut repeated: Vec<_> = requests
                .iter()
                .filter(|(_, (uses, _))| *uses > 1)
                .map(|(key, &(uses, first))| {
                    (((uses - 1) as u128) * key.1 as u128, first, key.clone())
                })
                .collect();
            repeated.sort_by_key(|(saved, first, _)| (std::cmp::Reverse(*saved), *first));
            let mut tables = BTreeMap::new();
            let mut retained_bytes = 0usize;
            for (_, first, key) in repeated {
                let Some(expected_bytes) = key.1.checked_mul(std::mem::size_of::<E>()) else {
                    continue;
                };
                if expected_bytes > limit.saturating_sub(retained_bytes) {
                    continue;
                }
                let piece = &pieces[first];
                let point = &functions[piece.functional].point[..piece.visit_log as usize];
                let tensor = super::super::weight_table::scaled_eq_prefix(point, key.1, E::ONE);
                let Some(bytes) = tensor.capacity().checked_mul(std::mem::size_of::<E>()) else {
                    continue;
                };
                if bytes <= limit.saturating_sub(retained_bytes) {
                    retained_bytes += bytes;
                    tables.insert(key, tensor);
                }
            }
            Self {
                tables,
                groups: requests.len(),
                requested_words,
                unique_words,
                retained_bytes,
            }
        }
    }
    struct PreparedPiece<'a> {
        piece: &'a RoutePiece,
        function: &'a LocalFunctional,
        cached_low: Option<&'a [E]>,
        high: F128,
        scale: F128,
    }
    struct WeightBlock<'a> {
        row: usize,
        first_visit: usize,
        weights: &'a mut [F128],
    }

    impl RoutedCoefficients {
        pub fn materialize_native(&self) -> Vec<Vec<F128>> {
            self.materialize_native_with_cache_limit(PREFIX_CACHE_BYTES)
        }
        /// A scratch miss uses a bounded dyadic intersection tensor. No cache
        /// budget is an acceptance condition, and each Q entry is unchanged.
        pub fn materialize_native_with_cache_limit(&self, cache_limit: usize) -> Vec<Vec<F128>> {
            use std::sync::atomic::{AtomicUsize, Ordering};
            let maps: Vec<_> =
                tracing::info_span!("Fused coefficient map preparation").in_scope(|| {
                    self.functions
                        .iter()
                        .map(|f| AdditiveMap::new(&f.coefficients))
                        .collect()
                });
            let prefixes = tracing::info_span!("Fused coefficient prefix table preparation")
                .in_scope(|| PrefixTables::prepare(&self.functions, &self.pieces, cache_limit));
            let _geometry = tracing::info_span!(
                "Fused coefficient prefix geometry",
                original_functionals = self.functions.len(),
                routing_pieces = self.pieces.len(),
                low_prefix_groups = prefixes.groups,
                generated_prefix_words =
                    u64::try_from(prefixes.requested_words).unwrap_or(u64::MAX),
                unique_prefix_words = u64::try_from(prefixes.unique_words).unwrap_or(u64::MAX),
                selected_prefix_groups = prefixes.tables.len(),
                retained_prefix_bytes = prefixes.retained_bytes,
                cache_limit_bytes = cache_limit
            )
            .entered();
            let contexts: Vec<_> =
                tracing::info_span!("Fused coefficient piece setup").in_scope(|| {
                    self.pieces
                        .iter()
                        .map(|piece| {
                            let function = &self.functions[piece.functional];
                            let free = piece.visit_log as usize;
                            let key = prefix_key(&function.point[..free], 1usize << free);
                            PreparedPiece {
                                piece,
                                function,
                                cached_low: prefixes.tables.get(&key).map(Vec::as_slice),
                                high: native(equality_at_address(
                                    &function.point[free..],
                                    piece.dense_start >> free,
                                )),
                                scale: native(function.scale),
                            }
                        })
                        .collect()
                });
            let dispatcher = tracing::dispatcher::get_default(Clone::clone);
            tracing::info_span!("Fused coefficient rows wall").in_scope(|| {
                let mut rows = tracing::info_span!("Fused coefficient zero allocation wall")
                    .in_scope(|| {
                        parallel::map_collect(self.rows.len(), |row_index| {
                            tracing::dispatcher::with_default(&dispatcher, || {
                                let live = self.rows[row_index].live_visits as usize;
                                tracing::info_span!(
                                    "Fused coefficient allocation worker row",
                                    row = row_index,
                                    live_words = live
                                )
                                .in_scope(|| {
                                    let mut weights = Vec::with_capacity(live.next_multiple_of(2));
                                    weights.resize(live, F128::ZERO);
                                    weights
                                })
                            })
                        })
                    });
                let mut blocks = Vec::new();
                for (row, weights) in rows.iter_mut().enumerate() {
                    for (block, weights) in weights.chunks_mut(WEIGHT_BLOCK_ENTRIES).enumerate() {
                        blocks.push(WeightBlock {
                            row,
                            first_visit: block * WEIGHT_BLOCK_ENTRIES,
                            weights,
                        });
                    }
                }
                let cached_intersections = AtomicUsize::new(0);
                let fallback_tensors = AtomicUsize::new(0);
                let fallback_words = AtomicUsize::new(0);
                let largest_fallback = AtomicUsize::new(0);
                let outcome = tracing::info_span!(
                    "Fused coefficient global block outcome",
                    blocks = blocks.len(),
                    cached_intersections = tracing::field::Empty,
                    fallback_tensors = tracing::field::Empty,
                    fallback_words = tracing::field::Empty,
                    largest_fallback_words = tracing::field::Empty,
                    retained_prefix_bytes = prefixes.retained_bytes,
                    cache_limit_bytes = cache_limit
                );
                let diagnostic = !outcome.is_disabled();
                tracing::info_span!("Fused coefficient global block application wall").in_scope(
                    || {
                        // Every job owns a distinct mutable slice, including slices
                        // from different rows. Contributions inside it remain ordered.
                        parallel::chunks_mut(&mut blocks, 1, |_, jobs| {
                            let block = &mut jobs[0];
                            let block_end = block.first_visit + block.weights.len();
                            for &piece_index in &self.row_pieces[block.row] {
                                let context = &contexts[piece_index];
                                let piece = context.piece;
                                let piece_begin = piece.local_visit_start as usize;
                                let piece_end = piece_begin + (1usize << piece.visit_log);
                                let begin = block.first_visit.max(piece_begin);
                                let end = block_end.min(piece_end);
                                if begin >= end {
                                    continue;
                                }
                                let offset = begin - piece_begin;
                                let length = end - begin;
                                let outputs = &mut block.weights
                                    [begin - block.first_visit..end - block.first_visit];
                                if let Some(low) = context.cached_low {
                                    if diagnostic {
                                        cached_intersections.fetch_add(1, Ordering::Relaxed);
                                    }
                                    for (out, &weight) in
                                        outputs.iter_mut().zip(&low[offset..offset + length])
                                    {
                                        *out += context.scale
                                            * maps[piece.functional]
                                                .apply(context.high * native(weight));
                                    }
                                } else {
                                    // Dyadic route intervals and aligned blocks have
                                    // dyadic nonempty intersections, including tails.
                                    debug_assert!(length.is_power_of_two());
                                    debug_assert_eq!(offset % length, 0);
                                    let free = length.ilog2() as usize;
                                    let dense_begin = piece.dense_start + offset as u64;
                                    let high = native(equality_at_address(
                                        &context.function.point[free..],
                                        dense_begin >> free,
                                    ));
                                    let low = super::super::weight_table::scaled_eq_prefix(
                                        &context.function.point[..free],
                                        length,
                                        E::ONE,
                                    );
                                    if diagnostic {
                                        fallback_tensors.fetch_add(1, Ordering::Relaxed);
                                        fallback_words.fetch_add(length, Ordering::Relaxed);
                                        largest_fallback.fetch_max(length, Ordering::Relaxed);
                                    }
                                    for (out, weight) in outputs.iter_mut().zip(low) {
                                        *out += context.scale
                                            * maps[piece.functional].apply(high * native(weight));
                                    }
                                }
                            }
                        });
                    },
                );
                outcome.record(
                    "cached_intersections",
                    cached_intersections.load(Ordering::Relaxed),
                );
                outcome.record("fallback_tensors", fallback_tensors.load(Ordering::Relaxed));
                outcome.record("fallback_words", fallback_words.load(Ordering::Relaxed));
                outcome.record(
                    "largest_fallback_words",
                    largest_fallback.load(Ordering::Relaxed),
                );
                drop(blocks);
                rows
            })
        }
    }
}
