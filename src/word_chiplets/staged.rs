//! Explicit local-word frontier -> T2 -> M -> T1 -> ordinary PCS reductions.
//! This first version finishes existing local IOPs before the extra frontier
//! sumcheck. It does not claim native/ring operation-checking rounds are shared.
use super::{
    dyadic::WordLayout,
    factored::ImageTerm,
    functional::Rank1Term,
    tiling::{ChipletId, DenseChiplet},
};
use crate::{E, Error, ErrorPath, Result};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordEvaluation {
    pub point: Vec<E>,
    pub value: E,
}
/// Independently bound ordinary local claims routed directly into T2.
/// A caller must retain a whole local claim in the frontier if it has any
/// additive term; this interface does not split one local scalar target.
pub struct NativeEvaluations<'a> {
    pub terms: &'a [Rank1Term],
    pub target: E,
}

/// Scratch/time accounting for the separately keyed fused transport only.
#[derive(Clone, Debug, serde::Serialize, Default)]
pub struct FusedSecondaryProfile {
    pub coefficient_plan_ms: f64,
    pub coefficient_materialization_ms: f64,
    pub image_materialization_ms: f64,
    pub sumcheck_ms: f64,
    pub original_functionals: usize,
    pub routing_pieces: usize,
    pub live_image_words: usize,
    pub initial_weight_capacity_bytes: usize,
    pub initial_image_capacity_bytes: usize,
    pub retained_state_bytes: usize,
    pub visit_rounds: usize,
    pub row_rounds: usize,
    pub component_rounds: usize,
    pub round_degree: usize,
    pub native_aggregate_batch_challenges: usize,
    pub extra_grinding_bits: usize,
}

#[derive(Clone, Debug, serde::Serialize, Default)]
pub struct StagedProfile {
    pub fused_secondary: Option<FusedSecondaryProfile>,
    pub plan_compile_ms: f64,
    pub local_frontier_ms: f64,
    pub canonical_gather_ms: f64,
    pub secondary_coefficients_ms: f64,
    pub secondary_sumcheck_ms: f64,
    pub visit_projection_ms: f64,
    pub matrix_coefficients_ms: f64,
    pub matrix_sumcheck_ms: f64,
    pub primary_coefficients_ms: f64,
    pub primary_sumcheck_ms: f64,
    pub canonical_image_words: usize,
    pub projected_source_words: usize,
    pub primary_tiles: usize,
    pub secondary_tiles: usize,
    pub matrix_nonzeros: usize,
    pub frontier_ports: usize,
    pub native_direct_terms: usize,
    pub frontier_prefix_capacity_bytes: usize,
    pub frontier_word_copy_bytes_avoided: usize,
    pub image_prefix_capacity_bytes: usize,
    pub secondary_dense_coefficient_bytes_avoided: usize,
    pub secondary_canonical_copy_bytes_avoided: usize,
    pub secondary_field_capacity_bound_bytes: usize,
    pub projected_capacity_bytes: usize,
    pub primary_prefix_capacity_bytes: usize,
    pub primary_dense_coefficient_bytes_avoided: usize,
    pub primary_field_capacity_bound_bytes: usize,
}
struct Plan {
    rows: Vec<(usize, usize)>,
    index: BTreeMap<(usize, usize), usize>,
    used: Vec<BTreeSet<usize>>,
    visit_bits: usize,
    row_bits: usize,
    column_bits: usize,
    component_bits: usize,
}
fn bits(n: usize) -> usize {
    n.max(1).next_power_of_two().ilog2() as usize
}
fn invalid(s: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, s)
}
fn rejected(s: &'static str) -> Error {
    Error::new(ErrorPath::Verification, crate::ErrorType::ProofRejected, s)
}
fn mul(a: E, b: E) -> E {
    super::weight_table::multiply(a, b)
}
fn eq(point: &[E], address: usize) -> E {
    point.iter().enumerate().fold(E::ONE, |x, (i, &r)| {
        mul(x, if address >> i & 1 == 0 { E::ONE + r } else { r })
    })
}
fn kernel(a: &[E], b: &[E]) -> E {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .fold(E::ONE, |p, (&a, &b)| mul(p, E::ONE + a + b))
}
fn prefix_product(low: &[E], high: &[E], bound: usize) -> E {
    if bound == 1usize << low.len() {
        return low
            .iter()
            .zip(high)
            .fold(E::ONE, |p, (&a, &b)| mul(p, a + b));
    }
    let (mut less, mut equal) = (E::ZERO, E::ONE);
    for i in (0..low.len()).rev() {
        less = mul(less, low[i] + high[i]);
        if bound >> i & 1 != 0 {
            less += mul(equal, low[i]);
            equal = mul(equal, high[i]);
        } else {
            equal = mul(equal, low[i]);
        }
    }
    less
}
fn prefix_mass(point: &[E], bound: usize) -> E {
    prefix_product(
        &point.iter().map(|&x| E::ONE + x).collect::<Vec<_>>(),
        point,
        bound,
    )
}
fn point_prefix_mle(source: &[E], query: &[E], bound: usize) -> E {
    assert!(query.len() >= source.len());
    let lo: Vec<_> = source
        .iter()
        .zip(query)
        .map(|(&a, &b)| mul(E::ONE + a, E::ONE + b))
        .collect();
    let hi: Vec<_> = source.iter().zip(query).map(|(&a, &b)| mul(a, b)).collect();
    mul(
        prefix_product(&lo, &hi, bound),
        eq(&query[source.len()..], 0),
    )
}
impl Plan {
    fn compile(layout: &WordLayout<'_>) -> Self {
        let mut used = vec![BTreeSet::new(); layout.components.len()];
        for (c, component) in layout.components.iter().enumerate() {
            for call in &component.invocations {
                used[c].extend(call.image_rows.iter().map(|&r| r as usize));
            }
        }
        let rows: Vec<_> = used
            .iter()
            .enumerate()
            .flat_map(|(c, rows)| rows.iter().map(move |&r| (c, r)))
            .collect();
        let index = rows
            .iter()
            .copied()
            .enumerate()
            .map(|(i, key)| (key, i))
            .collect();
        Self {
            rows,
            index,
            used,
            visit_bits: bits(layout.primary.counts().iter().copied().max().unwrap_or(0) as usize),
            row_bits: bits(
                layout
                    .components
                    .iter()
                    .map(|c| c.matrix.rows.len())
                    .max()
                    .unwrap_or(0),
            ),
            column_bits: bits(layout.primary.widths().iter().copied().max().unwrap_or(0) as usize),
            component_bits: bits(layout.components.len()),
        }
    }
    fn secondary_at(&self, layout: &WordLayout<'_>, terms: &[Rank1Term], point: &[E]) -> Result<E> {
        let (visit, rest) = point.split_at(self.visit_bits);
        let (row, component) = rest.split_at(self.row_bits);
        let mut out = E::ZERO;
        for term in terms {
            let shape = &layout.shapes[layout.shape_index(term.chiplet)?];
            for tile in &shape.tiles {
                let free = tile.visit_log as usize;
                let call = &layout.components[tile.component as usize].invocations
                    [tile.invocation as usize];
                let source_row = call.image_rows[term.port as usize] as usize;
                let image_high = eq(&term.point[free..], tile.dense_offset >> free);
                let source_high = eq(&visit[free..], tile.visit_start as usize >> free);
                let weight = mul(
                    kernel(&term.point[..free], &visit[..free]),
                    mul(image_high, source_high),
                );
                out += mul(
                    term.scale,
                    mul(
                        weight,
                        mul(eq(row, source_row), eq(component, tile.component as usize)),
                    ),
                );
            }
        }
        Ok(out)
    }
    fn affine_at(&self, layout: &WordLayout<'_>, image_point: &[E]) -> E {
        let (visit, rest) = image_point.split_at(self.visit_bits);
        let (row, component) = rest.split_at(self.row_bits);
        let mut out = E::ZERO;
        for (c, rows) in self.used.iter().enumerate() {
            let live = prefix_mass(visit, layout.primary.counts()[c] as usize);
            let scale = mul(eq(component, c), live);
            for &r in rows {
                out += mul(
                    mul(scale, eq(row, r)),
                    E::new(layout.components[c].matrix.rows[r].constant, 0),
                );
            }
        }
        out
    }
    fn matrix_at(&self, layout: &WordLayout<'_>, image_point: &[E], source_point: &[E]) -> E {
        let row = &image_point[self.visit_bits..self.visit_bits + self.row_bits];
        let output_component = &image_point[self.visit_bits + self.row_bits..];
        let (column, input_component) = source_point.split_at(self.column_bits);
        let mut out = E::ZERO;
        for (c, rows) in self.used.iter().enumerate() {
            let scale = mul(eq(output_component, c), eq(input_component, c));
            for &r in rows {
                let scale = mul(scale, eq(row, r));
                for entry in &layout.components[c].matrix.rows[r].terms {
                    out += mul(
                        mul(scale, eq(column, entry.column as usize)),
                        E::new(entry.coefficient, 0),
                    );
                }
            }
        }
        out
    }
    fn primary_at(&self, layout: &WordLayout<'_>, source_point: &[E], compact: &[E]) -> E {
        let (visit, rest) = source_point.split_at(self.visit_bits);
        let (column, component) = rest.split_at(self.column_bits);
        let mut out = E::ZERO;
        for tile in layout.primary.tiles() {
            let (v, w) = (tile.visit_log as usize, tile.word_log as usize);
            let mut weight = eq(component, tile.component as usize);
            weight = mul(weight, eq(&visit[v..], tile.visit_start as usize >> v));
            weight = mul(weight, eq(&column[w..], tile.word_start as usize >> w));
            weight = mul(weight, kernel(&visit[..v], &compact[..v]));
            weight = mul(weight, kernel(&column[..w], &compact[v..v + w]));
            weight = mul(weight, eq(&compact[v + w..], tile.source_offset >> (v + w)));
            out += weight;
        }
        out
    }
}
fn term_location(term: &ImageTerm) -> (ChipletId, u16, &[E]) {
    match term {
        ImageTerm::Point(t) => (t.chiplet, t.port, &t.point),
        ImageTerm::Additive {
            chiplet,
            port,
            functional,
            ..
        } => (*chiplet, *port, functional.point()),
    }
}
fn groups(layout: &WordLayout<'_>, terms: &[ImageTerm]) -> Result<(Vec<(usize, u16)>, usize)> {
    let mut keys = BTreeSet::new();
    let mut record_bits = 0;
    for term in terms {
        let (id, port, point) = term_location(term);
        let shape = layout.shape_index(id)?;
        let s = &layout.shapes[shape];
        if port >= s.signature.ports || point.len() < bits(s.live_instances) || point.len() > 24 {
            return Err(invalid("invalid staged image term"));
        }
        if s.live_instances == 0 {
            return Err(invalid("staged term refers to empty chiplet"));
        }
        keys.insert((shape, port));
        record_bits = record_bits.max(point.len());
    }
    Ok((keys.into_iter().collect(), record_bits))
}
fn validate_native(layout: &WordLayout<'_>, native: &NativeEvaluations<'_>) -> Result<()> {
    if native.terms.is_empty() && native.target != E::ZERO {
        return Err(invalid("empty native staged claim has nonzero target"));
    }
    for term in native.terms {
        let shape = &layout.shapes[layout.shape_index(term.chiplet)?];
        if term.port >= shape.signature.ports
            || shape.live_instances == 0
            || term.point.len() < bits(shape.live_instances)
            || term.point.len() > 24
        {
            return Err(invalid("invalid native staged image term"));
        }
        // A valid public layout guarantees these bounds from live_instances,
        // but check explicitly before secondary kernels slice the point.
        for tile in &shape.tiles {
            let free = tile.visit_log as usize;
            if free > term.point.len()
                || tile
                    .dense_offset
                    .checked_add(1usize << free)
                    .is_none_or(|end| end > (1usize << term.point.len()))
            {
                return Err(invalid(
                    "native staged point does not cover its secondary tile",
                ));
            }
        }
    }
    Ok(())
}

fn routed_coefficients(
    plan: &Plan,
    layout: &WordLayout<'_>,
    terms: &[ImageTerm],
) -> Result<super::fused_coefficients::RoutedCoefficients> {
    use super::fused_coefficients::{
        Dimensions, LocalFunctional, RoutePiece, RoutedCoefficients, RowShape,
    };
    groups(layout, terms)?;
    let dimensions = Dimensions {
        visit_bits: u8::try_from(plan.visit_bits)
            .map_err(|_| invalid("fused visit width overflow"))?,
        row_bits: u8::try_from(plan.row_bits).map_err(|_| invalid("fused row width overflow"))?,
        component_bits: u8::try_from(plan.component_bits)
            .map_err(|_| invalid("fused component width overflow"))?,
    };
    let rows = plan
        .rows
        .iter()
        .map(|&(component, row)| RowShape {
            component: component as u32,
            row: row as u32,
            live_visits: layout.primary.counts()[component],
        })
        .collect();
    let mut functions = Vec::with_capacity(terms.len());
    let mut pieces = vec![];
    for term in terms {
        let (id, port, point) = term_location(term);
        let function = functions.len();
        functions.push(match term {
            ImageTerm::Point(term) => LocalFunctional::ordinary(point.to_vec(), term.scale),
            ImageTerm::Additive {
                scale, functional, ..
            } => LocalFunctional {
                point: point.to_vec(),
                scale: *scale,
                coefficients: *functional.coefficients(),
            },
        });
        let shape = &layout.shapes[layout.shape_index(id)?];
        for tile in &shape.tiles {
            let call =
                &layout.components[tile.component as usize].invocations[tile.invocation as usize];
            pieces.push(RoutePiece {
                functional: function,
                component: tile.component,
                row: call.image_rows[port as usize],
                local_visit_start: tile.visit_start,
                dense_start: u64::try_from(tile.dense_offset)
                    .map_err(|_| invalid("fused dense offset overflow"))?,
                visit_log: tile.visit_log,
            });
        }
    }
    RoutedCoefficients::new(dimensions, rows, functions, pieces)
}

fn coefficient_at(
    layout: &WordLayout<'_>,
    terms: &[ImageTerm],
    key: (usize, u16),
    point: &[E],
) -> Result<E> {
    let shape = &layout.shapes[key.0];
    let mut out = E::ZERO;
    for term in terms {
        let (id, port, source) = term_location(term);
        if id != shape.signature.id || port != key.1 {
            continue;
        }
        out += match term {
            ImageTerm::Point(t) => mul(
                t.scale,
                point_prefix_mle(source, point, shape.live_instances),
            ),
            ImageTerm::Additive {
                scale, functional, ..
            } => mul(
                *scale,
                mul(
                    functional
                        .prefix_mle_at(&point[..source.len()], shape.live_instances)
                        .map_err(|_| invalid("staged ring prefix mismatch"))?,
                    eq(&point[source.len()..], 0),
                ),
            ),
        };
    }
    Ok(out)
}
fn read_rounds(
    t: &mut leanvm_verifier::transcript::Transcript<'_>,
    claim: &mut E,
    bits: usize,
) -> Result<Vec<E>> {
    let mut point = Vec::with_capacity(bits);
    for _ in 0..bits {
        let p = t.sumcheck_round_poly(3, *claim, None)?;
        let r = t.sample();
        *claim = crate::transcript::poly_eval(&p, r);
        point.push(r);
    }
    Ok(point)
}
/// Read the separately keyed staged transport after all local family claims.
pub fn read(
    layout: &WordLayout<'_>,
    terms: &[ImageTerm],
    target: E,
    t: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<WordEvaluation> {
    read_impl(layout, terms, target, None, t)
}

/// Read a separately keyed staged mode which sends whole ordinary local claims
/// directly to T2. The original staged reader and wire format remain available.
pub fn read_native_bypass(
    layout: &WordLayout<'_>,
    terms: &[ImageTerm],
    target: E,
    native: NativeEvaluations<'_>,
    t: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<WordEvaluation> {
    read_impl(layout, terms, target, Some(native), t)
}

/// One quadratic public-T2/ring reduction into the unchanged image suffix.
/// The caller binds this distinct format before the base word commitment.
pub fn read_fused_secondary(
    layout: &WordLayout<'_>,
    terms: &[ImageTerm],
    target: E,
    native: NativeEvaluations<'_>,
    t: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<WordEvaluation> {
    validate_native(layout, &native)?;
    if terms.is_empty() && target != E::ZERO {
        return Err(invalid("empty fused ring aggregate has nonzero target"));
    }
    let mut terms = terms.to_vec();
    let mut target = target;
    if !native.terms.is_empty() {
        // Both original aggregate targets and all terms are fixed before this
        // new mixture. Whole mixed local claims stay together in `terms`.
        let batch = t.sample();
        target += mul(batch, native.target);
        terms.extend(native.terms.iter().map(|term| {
            ImageTerm::Point(Rank1Term {
                scale: mul(batch, term.scale),
                ..term.clone()
            })
        }));
    }
    let plan = Plan::compile(layout);
    let coefficients = routed_coefficients(&plan, layout, &terms)?;
    let image = read_rounds(t, &mut target, coefficients.dimensions().coordinates())?;
    let image_value = t.next_scalar()?;
    if target != mul(coefficients.evaluate(&image)?, image_value) {
        return Err(rejected("fused canonical-image coefficient mismatch"));
    }
    // The terminal image value is authenticated by this mandatory suffix,
    // even if the routed coefficient happens to vanish at its query.
    read_image_suffix(&plan, layout, image, image_value, t)
}

fn read_impl(
    layout: &WordLayout<'_>,
    terms: &[ImageTerm],
    target: E,
    native_claims: Option<NativeEvaluations<'_>>,
    t: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<WordEvaluation> {
    if let Some(native) = &native_claims {
        validate_native(layout, native)?;
        if terms.is_empty() && target != E::ZERO {
            return Err(invalid("empty staged frontier has nonzero target"));
        }
    }
    let plan = Plan::compile(layout);
    let (keys, record_bits) = groups(layout, terms)?;
    let mut claim = target;
    let frontier = read_rounds(t, &mut claim, record_bits)?;
    let values = t.next_scalars(keys.len())?;
    let mut check = E::ZERO;
    for (&key, &value) in keys.iter().zip(&values) {
        check += mul(coefficient_at(layout, terms, key, &frontier)?, value);
    }
    if check != claim {
        return Err(rejected("staged local word frontier mismatch"));
    }
    let mut ordinary = Vec::with_capacity(keys.len());
    let mut target = E::ZERO;
    for (&(shape, port), &value) in keys.iter().zip(&values) {
        let scale = t.sample();
        target += mul(scale, value);
        ordinary.push(Rank1Term {
            chiplet: layout.shapes[shape].signature.id,
            port,
            scale,
            point: frontier.clone(),
        });
    }
    if let Some(native) = native_claims {
        if !native.terms.is_empty() {
            // Raw frontier values were fixed before this new transport batch.
            let scale = t.sample();
            target += mul(scale, native.target);
            ordinary.extend(native.terms.iter().map(|term| Rank1Term {
                scale: mul(scale, term.scale),
                ..term.clone()
            }));
        }
    }
    let image = read_rounds(
        t,
        &mut target,
        plan.visit_bits + plan.row_bits + plan.component_bits,
    )?;
    let image_value = t.next_scalar()?;
    if target != mul(plan.secondary_at(layout, &ordinary, &image)?, image_value) {
        return Err(rejected("staged secondary tiling mismatch"));
    }
    read_image_suffix(&plan, layout, image, image_value, t)
}

fn read_image_suffix(
    plan: &Plan,
    layout: &WordLayout<'_>,
    image: Vec<E>,
    image_value: E,
    t: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<WordEvaluation> {
    let mut target = image_value + plan.affine_at(layout, &image);
    let matrix_point = read_rounds(t, &mut target, plan.column_bits + plan.component_bits)?;
    let source_value = t.next_scalar()?;
    if target != mul(plan.matrix_at(layout, &image, &matrix_point), source_value) {
        return Err(rejected("staged word matrix mismatch"));
    }
    let mut source = image[..plan.visit_bits].to_vec();
    source.extend_from_slice(&matrix_point);
    let mut target = source_value;
    let compact = read_rounds(t, &mut target, bits(layout.primary.word_count().max(1)))?;
    let value = t.next_scalar()?;
    if target != mul(plan.primary_at(layout, &source, &compact), value) {
        return Err(rejected("staged primary tiling mismatch"));
    }
    Ok(WordEvaluation {
        point: compact,
        value,
    })
}

#[cfg(feature = "prover")]
mod prover {
    use super::super::staged_prefix::{self, Pair};
    use super::*;
    use primitives::{
        field::{F64, F128, F128Unreduced},
        transcript::ProverState,
    };
    use std::time::Instant;
    fn native(x: E) -> F128 {
        F128::new(x.c0, x.c1)
    }
    fn scalar(x: F128) -> E {
        E::new(x.c0, x.c1)
    }
    fn ms(t: Instant) -> f64 {
        t.elapsed().as_secs_f64() * 1000.
    }
    fn weights(term: &ImageTerm, n: usize) -> Result<Vec<F128>> {
        let w = match term {
            ImageTerm::Point(t) => t.weights_prefix(n)?,
            ImageTerm::Additive {
                scale, functional, ..
            } => functional
                .weights_prefix(n)
                .map_err(|_| invalid("staged ring weights mismatch"))?
                .into_iter()
                .map(|v| mul(*scale, v))
                .collect(),
        };
        Ok(w.into_iter().map(native).collect())
    }
    fn frontier(
        layout: &WordLayout<'_>,
        dense: &[DenseChiplet],
        terms: &[ImageTerm],
        target: E,
        ps: &mut ProverState,
    ) -> Result<(Vec<Rank1Term>, usize, usize, usize)> {
        let (keys, bits) = tracing::info_span!("Word frontier public grouping")
            .in_scope(|| groups(layout, terms))?;
        let (mut pairs, mut point, copy_avoided) = if bits == 0 {
            let mut pairs = Vec::with_capacity(keys.len());
            for &(shape, port) in &keys {
                let n = layout.shapes[shape].live_instances;
                let mut sum = vec![F128::ZERO; n];
                for term in terms {
                    let (id, p, _) = term_location(term);
                    if id == layout.shapes[shape].signature.id && p == port {
                        for (out, w) in sum.iter_mut().zip(weights(term, n)?) {
                            *out += w;
                        }
                    }
                }
                pairs.push(Pair::words(
                    sum,
                    dense[shape].ports[port as usize][..n].to_vec(),
                ));
            }
            (pairs, vec![], 0)
        } else {
            let prepared =
                tracing::info_span!("Word frontier packed port preparation").in_scope(|| {
                    keys.iter()
                        .map(|&(shape, port)| {
                            let matching = terms
                                .iter()
                                .filter(|term| {
                                    let (id, p, _) = term_location(term);
                                    id == layout.shapes[shape].signature.id && p == port
                                })
                                .collect();
                            super::super::packed_frontier::PackedFrontierPort::new(
                                &dense[shape].ports[port as usize]
                                    [..layout.shapes[shape].live_instances],
                                matching,
                            )
                        })
                        .collect::<Result<Vec<_>>>()
                })?;
            let mut polynomial =
                tracing::info_span!("Word frontier first response").in_scope(|| {
                    let mut polynomial = [F128::ZERO; 3];
                    for port in &prepared {
                        let p = port.first_coefficients();
                        for i in 0..3 {
                            polynomial[i] += p[i];
                        }
                    }
                    polynomial
                });
            // The full polynomial has the fixed endpoint sum. The unchanged
            // compressed serializer omits this reconstructible linear term.
            polynomial[1] = native(target) + polynomial[2];
            ps.add_round_poly(&polynomial, false);
            let r = ps.sample();
            let mut cache =
                super::super::packed_frontier::EqualityPrefixCache::for_ports(&prepared);
            let bind_span = tracing::info_span!(
                "Word frontier first bind",
                prefix_cache_hits = tracing::field::Empty,
                prefix_cache_misses = tracing::field::Empty,
                prefix_cache_peak_retained_bytes = tracing::field::Empty
            );
            let pairs = bind_span.in_scope(|| {
                prepared
                    .into_iter()
                    .map(|port| port.bind_first_cached(r, &mut cache))
                    .collect()
            });
            let (hits, misses, peak) = cache.statistics();
            bind_span.record("prefix_cache_hits", hits);
            bind_span.record("prefix_cache_misses", misses);
            bind_span.record("prefix_cache_peak_retained_bytes", peak);
            drop(cache);
            let copy = keys
                .iter()
                .map(|&(shape, _)| layout.shapes[shape].live_instances * 8)
                .sum();
            (pairs, vec![scalar(r)], copy)
        };
        let capacity = pairs.iter().map(Pair::capacity_bytes).sum();
        let remaining = bits - point.len();
        point.extend(
            tracing::info_span!("Word frontier later rounds")
                .in_scope(|| staged_prefix::prove(&mut pairs, remaining, ps)),
        );
        let ordinary =
            tracing::info_span!("Word frontier terminal values and batching").in_scope(|| {
                let values: Vec<_> = pairs.iter().map(|p| p.terminal().1).collect();
                ps.add_scalars(&values);
                // Values are all bound before independent transport batching weights.
                keys.iter()
                    .map(|&(shape, port)| Rank1Term {
                        chiplet: layout.shapes[shape].signature.id,
                        port,
                        scale: scalar(ps.sample()),
                        point: point.clone(),
                    })
                    .collect()
            });
        Ok((ordinary, keys.len(), capacity, copy_avoided))
    }
    fn canonical_views<'a>(
        plan: &Plan,
        layout: &WordLayout<'_>,
        dense: &'a [DenseChiplet],
    ) -> Vec<super::super::implicit_tiles::WordView<'a>> {
        use super::super::implicit_tiles::{WordSegment, WordView};
        plan.rows
            .iter()
            .map(|&(c, row)| {
                let (invocation, port) = layout.components[c]
                    .invocations
                    .iter()
                    .enumerate()
                    .find_map(|(i, call)| {
                        call.image_rows
                            .iter()
                            .position(|&r| r as usize == row)
                            .map(|p| (i, p))
                    })
                    .unwrap();
                let shape = layout
                    .shape_index(layout.components[c].invocations[invocation].chiplet)
                    .unwrap();
                let mut segments: Vec<_> = layout.shapes[shape]
                    .tiles
                    .iter()
                    .filter(|t| t.component as usize == c && t.invocation as usize == invocation)
                    .map(|tile| {
                        let n = 1usize << tile.visit_log;
                        WordSegment {
                            start: tile.visit_start as usize,
                            words: &dense[shape].ports[port]
                                [tile.dense_offset..tile.dense_offset + n],
                        }
                    })
                    .collect();
                segments.sort_unstable_by_key(|s| s.start);
                WordView {
                    live: layout.primary.counts()[c] as usize,
                    segments,
                }
            })
            .collect()
    }
    fn secondary_pieces(
        plan: &Plan,
        layout: &WordLayout<'_>,
        terms: &[Rank1Term],
    ) -> Result<Vec<Vec<crate::verifier::prover::tiles::Piece>>> {
        use crate::verifier::prover::tiles::Piece;
        let mut out: Vec<Vec<Piece>> = (0..plan.rows.len()).map(|_| vec![]).collect();
        for term in terms {
            let shape = &layout.shapes[layout.shape_index(term.chiplet)?];
            for tile in &shape.tiles {
                let call = &layout.components[tile.component as usize].invocations
                    [tile.invocation as usize];
                let row = call.image_rows[term.port as usize] as usize;
                let free = tile.visit_log as usize;
                let scale = mul(
                    term.scale,
                    eq(&term.point[free..], tile.dense_offset >> free),
                );
                out[plan.index[&(tile.component as usize, row)]].push(Piece {
                    base: tile.visit_start as usize,
                    point: term.point[..free].iter().copied().map(native).collect(),
                    scale: native(scale),
                });
            }
        }
        Ok(out)
    }
    fn secondary(
        plan: &Plan,
        layout: &WordLayout<'_>,
        terminals: &[(F128, F128)],
        mut point: Vec<E>,
        ps: &mut ProverState,
    ) -> (Vec<E>, E) {
        let mut row_weights: Vec<_> = layout
            .components
            .iter()
            .map(|c| vec![F128::ZERO; c.matrix.rows.len()])
            .collect();
        let mut row_values = row_weights.clone();
        for (&(c, row), &(a, b)) in plan.rows.iter().zip(terminals) {
            row_weights[c][row] = a;
            row_values[c][row] = b;
        }
        let mut pairs = Vec::with_capacity(row_weights.len());
        for (a, b) in row_weights.into_iter().zip(row_values) {
            pairs.push(Pair::field(a, b));
        }
        point.extend(staged_prefix::prove(&mut pairs, plan.row_bits, ps));
        let (a, b): (Vec<_>, Vec<_>) = pairs.iter().map(Pair::terminal).unzip();
        pairs.clear();
        pairs.push(Pair::field(a, b));
        point.extend(staged_prefix::prove(&mut pairs, plan.component_bits, ps));
        let value = scalar(pairs[0].terminal().1);
        ps.add_scalar(native(value));
        (point, value)
    }
    fn project(
        plan: &Plan,
        layout: &WordLayout<'_>,
        frames: &[Vec<Vec<u64>>],
        visit: &[E],
    ) -> Vec<Vec<F128>> {
        let n = layout.primary.counts().iter().copied().max().unwrap_or(0) as usize;
        let weights: Vec<_> = super::super::weight_table::scaled_eq_prefix(visit, n, E::ONE)
            .into_iter()
            .map(native)
            .collect();
        layout
            .primary
            .widths()
            .iter()
            .enumerate()
            .map(|(c, &width)| {
                (0..width as usize)
                    .map(|column| {
                        parallel::fold_reduce(
                            frames[c].len(),
                            || F128Unreduced::ZERO,
                            |sum, i| {
                                *sum ^= weights[i].mul_base_unreduced(F64(frames[c][i][column]));
                            },
                            |a, b| a ^ b,
                        )
                        .reduce()
                    })
                    .collect()
            })
            .collect()
    }
    fn matrix_weights(plan: &Plan, layout: &WordLayout<'_>, image: &[E]) -> Vec<Vec<F128>> {
        let row = &image[plan.visit_bits..plan.visit_bits + plan.row_bits];
        let component = &image[plan.visit_bits + plan.row_bits..];
        layout
            .primary
            .widths()
            .iter()
            .enumerate()
            .map(|(c, &width)| {
                let mut out = vec![F128::ZERO; width as usize];
                let component = native(eq(component, c));
                for &r in &plan.used[c] {
                    let scale = component * native(eq(row, r));
                    for e in &layout.components[c].matrix.rows[r].terms {
                        out[e.column as usize] += scale.mul_base(F64(e.coefficient));
                    }
                }
                out
            })
            .collect()
    }
    fn matrix(plan: &Plan, mut pairs: Vec<Pair>, ps: &mut ProverState) -> (Vec<E>, E) {
        let mut point = staged_prefix::prove(&mut pairs, plan.column_bits, ps);
        let (a, b): (Vec<_>, Vec<_>) = pairs.iter().map(Pair::terminal).unzip();
        let mut pairs = [Pair::field(a, b)];
        point.extend(staged_prefix::prove(&mut pairs, plan.component_bits, ps));
        let value = scalar(pairs[0].terminal().1);
        ps.add_scalar(native(value));
        (point, value)
    }
    fn primary_pieces(
        plan: &Plan,
        layout: &WordLayout<'_>,
        source: &[E],
    ) -> Vec<crate::verifier::prover::tiles::Piece> {
        use crate::verifier::prover::tiles::Piece;
        let (visit, rest) = source.split_at(plan.visit_bits);
        let (column, component) = rest.split_at(plan.column_bits);
        layout
            .primary
            .tiles()
            .iter()
            .map(|tile| {
                let (v, w) = (tile.visit_log as usize, tile.word_log as usize);
                let scale = mul(
                    eq(component, tile.component as usize),
                    mul(
                        eq(&visit[v..], tile.visit_start as usize >> v),
                        eq(&column[w..], tile.word_start as usize >> w),
                    ),
                );
                Piece {
                    base: tile.source_offset,
                    point: visit[..v]
                        .iter()
                        .chain(&column[..w])
                        .copied()
                        .map(native)
                        .collect(),
                    scale: native(scale),
                }
            })
            .collect()
    }
    pub(super) fn prove(
        layout: &WordLayout<'_>,
        frames: &[Vec<Vec<u64>>],
        words: Vec<u64>,
        dense: Vec<DenseChiplet>,
        terms: &[ImageTerm],
        target: E,
        native_claims: Option<NativeEvaluations<'_>>,
        ps: &mut ProverState,
    ) -> Result<(WordEvaluation, StagedProfile)> {
        if let Some(native) = &native_claims {
            validate_native(layout, native)?;
            if terms.is_empty() && target != E::ZERO {
                return Err(invalid("empty staged frontier has nonzero target"));
            }
        }
        let stage = Instant::now();
        let plan = Plan::compile(layout);
        let mut profile = StagedProfile {
            plan_compile_ms: ms(stage),
            canonical_image_words: plan
                .rows
                .iter()
                .map(|&(c, _)| layout.primary.counts()[c] as usize)
                .sum(),
            projected_source_words: layout.primary.widths().iter().map(|&x| x as usize).sum(),
            primary_tiles: layout.primary.tiles().len(),
            secondary_tiles: layout.shapes.iter().map(|s| s.tiles.len()).sum(),
            matrix_nonzeros: plan
                .used
                .iter()
                .enumerate()
                .map(|(c, rs)| {
                    rs.iter()
                        .map(|&r| layout.components[c].matrix.rows[r].terms.len())
                        .sum::<usize>()
                })
                .sum(),
            ..Default::default()
        };
        let stage = Instant::now();
        let (mut ordinary, ports, capacity, copy_avoided) =
            frontier(layout, &dense, terms, target, ps)?;
        if let Some(native) = native_claims {
            profile.native_direct_terms = native.terms.len();
            if !native.terms.is_empty() {
                // All raw frontier values are already transcript-bound.
                let scale = scalar(ps.sample());
                ordinary.extend(native.terms.iter().map(|term| Rank1Term {
                    scale: mul(scale, term.scale),
                    ..term.clone()
                }));
            }
        }
        profile.frontier_word_copy_bytes_avoided = copy_avoided;
        profile.frontier_ports = ports;
        profile.frontier_prefix_capacity_bytes = capacity;
        profile.local_frontier_ms = ms(stage);
        let stage = Instant::now();
        let views = canonical_views(&plan, layout, &dense);
        profile.canonical_gather_ms = ms(stage);
        let stage = Instant::now();
        let pieces = secondary_pieces(&plan, layout, &ordinary)?;
        let rows = pieces
            .into_iter()
            .zip(views)
            .map(|(pieces, words)| super::super::implicit_tiles::PackedRow { pieces, words })
            .collect();
        profile.secondary_dense_coefficient_bytes_avoided = profile.canonical_image_words * 16;
        profile.secondary_canonical_copy_bytes_avoided = profile.canonical_image_words * 8;
        profile.secondary_coefficients_ms = ms(stage);
        let stage = Instant::now();
        let (mut fields, mut visit) =
            super::super::implicit_tiles::begin_rows(rows, plan.visit_bits, ps);
        drop(dense);
        profile.image_prefix_capacity_bytes = fields.iter().map(|row| row.capacity_bytes()).sum();
        profile.secondary_field_capacity_bound_bytes =
            fields.iter().map(|row| row.field_bound_bytes()).sum();
        let remaining = plan.visit_bits - visit.len();
        visit.extend(super::super::implicit_tiles::continue_rows(
            &mut fields,
            remaining,
            ps,
        ));
        let terminals: Vec<_> = fields.iter().map(|row| row.terminal()).collect();
        drop(fields);
        let (image, _) = secondary(
            &plan,
            layout,
            &terminals,
            visit.into_iter().map(scalar).collect(),
            ps,
        );
        profile.secondary_sumcheck_ms = ms(stage);
        let result = image_suffix(&plan, layout, frames, words, image, ps, &mut profile)?;
        Ok((result, profile))
    }

    pub(super) fn prove_fused_secondary(
        layout: &WordLayout<'_>,
        frames: &[Vec<Vec<u64>>],
        words: Vec<u64>,
        dense: Vec<DenseChiplet>,
        terms: &[ImageTerm],
        target: E,
        native_claims: NativeEvaluations<'_>,
        ps: &mut ProverState,
    ) -> Result<(WordEvaluation, StagedProfile)> {
        use super::super::fused_prefix::{PrefixRow, SparseQuadratic};
        validate_native(layout, &native_claims)?;
        if terms.is_empty() && target != E::ZERO {
            return Err(invalid("empty fused ring aggregate has nonzero target"));
        }
        let mut target = target;
        let mut terms = terms.to_vec();
        let mut fused = FusedSecondaryProfile::default();
        if !native_claims.terms.is_empty() {
            // Original targets and whole term lists are fixed before mixing.
            let batch = scalar(ps.sample());
            target += mul(batch, native_claims.target);
            terms.extend(native_claims.terms.iter().map(|term| {
                ImageTerm::Point(Rank1Term {
                    scale: mul(batch, term.scale),
                    ..term.clone()
                })
            }));
            fused.native_aggregate_batch_challenges = 1;
        }
        let stage = Instant::now();
        let plan = Plan::compile(layout);
        let mut profile = StagedProfile {
            plan_compile_ms: ms(stage),
            projected_source_words: layout.primary.widths().iter().map(|&x| x as usize).sum(),
            primary_tiles: layout.primary.tiles().len(),
            secondary_tiles: layout.shapes.iter().map(|shape| shape.tiles.len()).sum(),
            matrix_nonzeros: plan
                .used
                .iter()
                .enumerate()
                .map(|(component, rows)| {
                    rows.iter()
                        .map(|&row| layout.components[component].matrix.rows[row].terms.len())
                        .sum::<usize>()
                })
                .sum(),
            ..Default::default()
        };
        let stage = Instant::now();
        let coefficients = routed_coefficients(&plan, layout, &terms)?;
        fused.coefficient_plan_ms = ms(stage);
        fused.original_functionals = coefficients.functions().len();
        fused.routing_pieces = coefficients.pieces().len();
        fused.live_image_words = coefficients.live_words()?;
        profile.canonical_image_words = fused.live_image_words;
        fused.visit_rounds = plan.visit_bits;
        fused.row_rounds = plan.row_bits;
        fused.component_rounds = plan.component_bits;
        fused.round_degree = 2;
        let stage = Instant::now();
        let views = canonical_views(&plan, layout, &dense);
        if views.len() != coefficients.rows().len()
            || plan
                .rows
                .iter()
                .zip(coefficients.rows())
                .any(|(&(c, r), row)| c != row.component as usize || r != row.row as usize)
        {
            return Err(invalid(
                "fused canonical row directory disagrees with image views",
            ));
        }
        let values = parallel::map_collect(views.len(), |index| {
            let view = &views[index];
            let mut out = Vec::with_capacity(view.live.next_multiple_of(2));
            out.extend((0..view.live).map(|visit| F128::from(F64(view.get(visit)))));
            out
        });
        drop(views);
        drop(dense);
        fused.image_materialization_ms = ms(stage);
        profile.canonical_gather_ms = fused.image_materialization_ms;
        fused.initial_image_capacity_bytes = values.iter().map(|row| row.capacity() * 16).sum();
        let stage = Instant::now();
        let weights = coefficients.materialize_native();
        fused.coefficient_materialization_ms = ms(stage);
        profile.secondary_coefficients_ms = fused.coefficient_materialization_ms;
        fused.initial_weight_capacity_bytes = weights.iter().map(|row| row.capacity() * 16).sum();
        let rows = coefficients
            .rows()
            .iter()
            .zip(weights)
            .zip(values)
            .map(|((row, weights), values)| PrefixRow {
                component: row.component,
                row: row.row,
                weights,
                values,
            })
            .collect();
        let mut state = SparseQuadratic::new(coefficients.dimensions(), rows, native(target))?;
        fused.retained_state_bytes = state.capacity_bytes();
        profile.image_prefix_capacity_bytes = fused.retained_state_bytes;
        let stage = Instant::now();
        let mut image = Vec::with_capacity(coefficients.dimensions().coordinates());
        while state.rounds() != 0 {
            let polynomial = tracing::info_span!("Fused canonical quadratic response")
                .in_scope(|| state.message())?;
            ps.add_round_poly(&polynomial, false);
            let challenge = ps.sample();
            image.push(scalar(challenge));
            tracing::info_span!("Fused canonical quadratic bind")
                .in_scope(|| state.bind(challenge, polynomial))?;
        }
        let (_, image_value) = state.terminal()?;
        ps.add_scalar(image_value);
        drop(state);
        fused.sumcheck_ms = ms(stage);
        profile.secondary_sumcheck_ms = fused.sumcheck_ms;
        profile.fused_secondary = Some(fused);
        let result = image_suffix(&plan, layout, frames, words, image, ps, &mut profile)?;
        Ok((result, profile))
    }

    fn image_suffix(
        plan: &Plan,
        layout: &WordLayout<'_>,
        frames: &[Vec<Vec<u64>>],
        words: Vec<u64>,
        image: Vec<E>,
        ps: &mut ProverState,
        profile: &mut StagedProfile,
    ) -> Result<WordEvaluation> {
        let stage = Instant::now();
        let values = project(plan, layout, frames, &image[..plan.visit_bits]);
        profile.visit_projection_ms = ms(stage);
        let stage = Instant::now();
        let weights = matrix_weights(plan, layout, &image);
        let pairs: Vec<_> = weights
            .into_iter()
            .zip(values)
            .map(|(a, b)| Pair::field(a, b))
            .collect();
        profile.projected_capacity_bytes = pairs.iter().map(Pair::capacity_bytes).sum();
        profile.matrix_coefficients_ms = ms(stage);
        let stage = Instant::now();
        let (matrix_point, _) = matrix(plan, pairs, ps);
        profile.matrix_sumcheck_ms = ms(stage);
        let mut source = image[..plan.visit_bits].to_vec();
        source.extend(matrix_point);
        let stage = Instant::now();
        let pieces = primary_pieces(plan, layout, &source);
        profile.primary_prefix_capacity_bytes = words.capacity() * 8
            + pieces.capacity() * std::mem::size_of::<crate::verifier::prover::tiles::Piece>()
            + pieces
                .iter()
                .map(|p| p.point.capacity() * 16)
                .sum::<usize>();
        profile.primary_dense_coefficient_bytes_avoided = words.len() * 16;
        profile.primary_field_capacity_bound_bytes = (words.len().div_ceil(2).next_multiple_of(2)
            + words.len().div_ceil(4).next_multiple_of(2))
            * 16;
        profile.primary_coefficients_ms = ms(stage);
        let stage = Instant::now();
        let (point, value) = super::super::implicit_tiles::prove(
            ps,
            bits(layout.primary.word_count().max(1)),
            pieces,
            words,
        );
        let point = point.into_iter().map(scalar).collect();
        let value = scalar(value);
        ps.add_scalar(native(value));
        profile.primary_sumcheck_ms = ms(stage);
        Ok(WordEvaluation { point, value })
    }
}
#[cfg(feature = "prover")]
pub fn prove(
    layout: &WordLayout<'_>,
    frames: &[Vec<Vec<u64>>],
    words: Vec<u64>,
    dense: Vec<DenseChiplet>,
    terms: &[ImageTerm],
    target: E,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<(WordEvaluation, StagedProfile)> {
    prover::prove(
        layout, frames, words, dense, terms, target, None, transcript,
    )
}

/// Prove the separately keyed whole-claim native bypass. Additive or mixed
/// local claims retain the complete target and list in `terms`.
#[cfg(feature = "prover")]
pub fn prove_native_bypass(
    layout: &WordLayout<'_>,
    frames: &[Vec<Vec<u64>>],
    words: Vec<u64>,
    dense: Vec<DenseChiplet>,
    terms: &[ImageTerm],
    target: E,
    native: NativeEvaluations<'_>,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<(WordEvaluation, StagedProfile)> {
    prover::prove(
        layout,
        frames,
        words,
        dense,
        terms,
        target,
        Some(native),
        transcript,
    )
}

/// Prove the keyed fused local-functional/T2 reduction, retaining the same
/// affine image-to-M-to-T1 and final committed-word opening obligations.
#[cfg(feature = "prover")]
pub fn prove_fused_secondary(
    layout: &WordLayout<'_>,
    frames: &[Vec<Vec<u64>>],
    words: Vec<u64>,
    dense: Vec<DenseChiplet>,
    terms: &[ImageTerm],
    target: E,
    native: NativeEvaluations<'_>,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<(WordEvaluation, StagedProfile)> {
    prover::prove_fused_secondary(
        layout, frames, words, dense, terms, target, native, transcript,
    )
}
