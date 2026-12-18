//! Exact repeated-map adjoint from existing local word functionals.
//!
//! The only large output is the primary coefficient table. Zero image rows
//! generate no weights, affine constants use exact live-range mass, and other
//! rows stream through bounded scratch. K coefficients remain outside Phi.
use crate::word_chiplets::{
    bit_bridge::WordFunctional,
    dyadic::DyadicChipletShape,
    factored::ImageTerm,
    matrix::{multiply_extension_word, MatrixPullback},
    repeated_map::{RepeatedBlock, RepeatedMap},
    tiling::ChipletId,
    weight_table::multiply,
};
use crate::{Error, ErrorPath, Result, E};
use std::{collections::BTreeMap, time::Instant};
#[path = "repeated_column_groups.rs"]
mod column_groups;

const SCRATCH_WORDS: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub(super) struct RepeatedRouting {
    pub chiplet: ChipletId,
    pub first: usize,
}

/// Diagnostic only; no field enters the statement or transcript.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct RepeatedAdjointProfile {
    pub plan_ms: f64,
    pub output_allocation_ms: f64,
    pub scratch_allocation_ms: f64,
    pub weight_generation_ms: f64,
    pub affine_mass_ms: f64,
    pub transpose_ms: f64,
    pub input_terms: usize,
    pub public_rows: usize,
    pub zero_rows_skipped: usize,
    pub constant_only_rows: usize,
    pub zero_visit_blocks: usize,
    pub generated_weight_values: u64,
    pub zero_weight_values_avoided: u64,
    pub transposed_values: u64,
    pub source_words: usize,
    pub output_capacity_bytes: usize,
    pub scratch_capacity_bytes: usize,
    pub grouping_plan_ms: f64,
    pub grouping_terms_budget: usize,
    pub grouping_selected_blocks: usize,
    pub grouping_fallback_blocks: usize,
    pub grouping_original_functions: u64,
    pub grouping_generated_functions: u64,
    pub grouping_function_values_avoided: u64,
    pub grouping_original_scatter_values: u64,
    pub grouping_scatter_values: u64,
    pub grouping_plan_peak_nonzeros: usize,
    pub grouping_plan_peak_payload_bytes: usize,
}

fn invalid(detail: &'static str) -> Error {
    Error::new(
        ErrorPath::Description,
        crate::ErrorType::MustNotHappen,
        detail,
    )
}
fn clock() -> Option<Instant> {
    cfg!(feature = "prover").then(Instant::now)
}
fn elapsed(start: Option<Instant>) -> f64 {
    start.map_or(0., |start| start.elapsed().as_secs_f64() * 1000.)
}
fn parts(term: &ImageTerm) -> (ChipletId, u16, &[E]) {
    match term {
        ImageTerm::Point(term) => (term.chiplet, term.port, &term.point),
        ImageTerm::Additive {
            chiplet,
            port,
            functional,
            ..
        } => (*chiplet, *port, functional.point()),
    }
}
fn weights(term: &ImageTerm, first: usize, output: &mut [E]) -> Result<()> {
    match term {
        ImageTerm::Point(term) => term.weights_range_into(first, output),
        ImageTerm::Additive {
            scale, functional, ..
        } => additive_weights(functional, *scale, first, output),
    }
}
fn additive_weights(
    functional: &WordFunctional,
    scale: E,
    first: usize,
    output: &mut [E],
) -> Result<()> {
    functional
        .weights_range_into(first, output)
        .map_err(|_| invalid("repeated additive weight interval"))?;
    for value in output {
        *value = multiply(*value, scale);
    }
    Ok(())
}
fn mass(term: &ImageTerm, first: usize, count: usize) -> Result<E> {
    match term {
        ImageTerm::Point(term) => term.sum_range(first, count),
        ImageTerm::Additive {
            scale, functional, ..
        } => Ok(multiply(
            *scale,
            functional
                .sum_range(first, count)
                .map_err(|_| invalid("repeated additive range mass"))?,
        )),
    }
}

fn stream<F, I>(
    mut fill: F,
    block: &RepeatedBlock,
    first_dense: usize,
    columns: I,
    words: &mut [E],
    scratch: &mut Vec<E>,
    profile: &mut RepeatedAdjointProfile,
) -> Result<()>
where
    F: FnMut(usize, &mut [E]) -> Result<()>,
    I: Iterator<Item = (u32, u64)> + Clone,
{
    if scratch.is_empty() {
        let stage = clock();
        scratch.resize(SCRATCH_WORDS, E::ZERO);
        profile.scratch_capacity_bytes = scratch.capacity() * std::mem::size_of::<E>();
        profile.scratch_allocation_ms += elapsed(stage);
    }
    let destinations = columns.clone().count();
    for first in (0..block.visits as usize).step_by(SCRATCH_WORDS) {
        let length = (block.visits as usize - first).min(SCRATCH_WORDS);
        let values = &mut scratch[..length];
        let stage = clock();
        #[cfg(feature = "prover")]
        let span = tracing::info_span!("Repeated adjoint weight generation").entered();
        fill(first_dense + first, values)?;
        #[cfg(feature = "prover")]
        drop(span);
        profile.weight_generation_ms += elapsed(stage);
        profile.generated_weight_values = profile
            .generated_weight_values
            .saturating_add(length as u64);
        let stage = clock();
        #[cfg(feature = "prover")]
        let span = tracing::info_span!("Repeated adjoint transpose").entered();
        for (column, coefficient) in columns.clone() {
            for (offset, &value) in values.iter().enumerate() {
                let address = block.source_offset
                    + (first + offset) as u64 * block.source_visit_stride
                    + u64::from(column);
                words[address as usize] += multiply_extension_word(value, coefficient);
            }
        }
        #[cfg(feature = "prover")]
        drop(span);
        profile.transpose_ms += elapsed(stage);
        profile.transposed_values = profile
            .transposed_values
            .saturating_add((length as u64).saturating_mul(destinations as u64));
    }
    Ok(())
}

pub(super) fn pullback(
    map: &RepeatedMap,
    routing: &[RepeatedRouting],
    shapes: &[DyadicChipletShape],
    terms: &[ImageTerm],
) -> Result<(MatrixPullback, RepeatedAdjointProfile)> {
    let stage = clock();
    // Preserve the full canonical/bounds/coefficient admission, including dead
    // rows. Validate every term BEFORE structural-zero or zero-visit elision.
    map.prepare()?.as_k()?;
    if map.blocks.len() != routing.len() {
        return Err(invalid("repeated adjoint routing directory"));
    }
    let source_words = usize::try_from(map.source_len)
        .map_err(|_| invalid("repeated adjoint host source size"))?;
    let mut directory = BTreeMap::new();
    let mut target_base = 0usize;
    for shape in shapes {
        if !shape.padded_instances.is_power_of_two()
            || shape.live_instances > shape.padded_instances
        {
            return Err(invalid("repeated adjoint family shape"));
        }
        let ports = usize::from(shape.signature.ports);
        if directory
            .insert(
                shape.signature.id,
                (target_base, shape, vec![Vec::<&ImageTerm>::new(); ports]),
            )
            .is_some()
        {
            return Err(invalid("repeated adjoint duplicate family"));
        }
        target_base = target_base
            .checked_add(
                shape
                    .padded_instances
                    .checked_mul(ports)
                    .ok_or_else(|| invalid("repeated adjoint target size"))?,
            )
            .ok_or_else(|| invalid("repeated adjoint target size"))?;
    }
    if target_base as u64 != map.target_len {
        return Err(invalid("repeated adjoint target directory"));
    }
    for term in terms {
        let (id, port, point) = parts(term);
        let (_, shape, ports) = directory
            .get_mut(&id)
            .ok_or_else(|| invalid("repeated adjoint unknown term family"))?;
        if usize::from(port) >= ports.len()
            || point.len() >= usize::BITS as usize
            || shape.padded_instances > 1usize << point.len()
        {
            return Err(invalid("repeated adjoint term dimensions"));
        }
        ports[usize::from(port)].push(term);
    }
    let mut profile = RepeatedAdjointProfile {
        input_terms: terms.len(),
        source_words,
        public_rows: map.blocks.iter().map(|block| block.rows.len()).sum(),
        grouping_terms_budget: column_groups::MAX_TERMS,
        ..Default::default()
    };
    profile.plan_ms = elapsed(stage);
    let stage = clock();
    #[cfg(feature = "prover")]
    let span = tracing::info_span!("Repeated adjoint output allocation").entered();
    let mut words = Vec::new();
    words
        .try_reserve_exact(source_words)
        .map_err(|_| invalid("repeated adjoint output allocation"))?;
    words.resize(source_words, E::ZERO);
    profile.output_capacity_bytes = words.capacity() * std::mem::size_of::<E>();
    #[cfg(feature = "prover")]
    drop(span);
    profile.output_allocation_ms = elapsed(stage);
    let mut scratch = Vec::new();
    let mut constant = E::ZERO;
    for (block, route) in map.blocks.iter().zip(routing) {
        let (base, shape, ports) = directory
            .get(&route.chiplet)
            .ok_or_else(|| invalid("repeated adjoint unknown routed family"))?;
        let count = block.visits as usize;
        let end = route
            .first
            .checked_add(count)
            .ok_or_else(|| invalid("repeated adjoint live interval"))?;
        if end > shape.live_instances
            || block.rows.len() != ports.len()
            || block.target_visit_stride != 1
            || block.target_row_stride != shape.padded_instances as u64
        {
            return Err(invalid("repeated adjoint routed dimensions"));
        }
        // A dead block's nominal row start may be one past a live interval.
        if count == 0 {
            profile.zero_visit_blocks += 1;
            continue;
        }
        if block.target_offset
            != base
                .checked_add(route.first)
                .ok_or_else(|| invalid("repeated adjoint target offset"))? as u64
        {
            return Err(invalid("repeated adjoint target offset"));
        }
        for (row, row_terms) in block.rows.iter().zip(ports) {
            if row.constant == [0, 0] && row.terms.is_empty() {
                profile.zero_rows_skipped += 1;
                profile.zero_weight_values_avoided = profile
                    .zero_weight_values_avoided
                    .saturating_add((count as u64).saturating_mul(row_terms.len() as u64));
                continue;
            }
            if row.terms.is_empty() {
                profile.constant_only_rows += 1;
            }
            for &term in row_terms {
                if row.constant[0] != 0 {
                    let stage = clock();
                    #[cfg(feature = "prover")]
                    let span = tracing::info_span!("Repeated adjoint affine mass").entered();
                    constant +=
                        multiply_extension_word(mass(term, route.first, count)?, row.constant[0]);
                    #[cfg(feature = "prover")]
                    drop(span);
                    profile.affine_mass_ms += elapsed(stage);
                }
            }
        }
        let plan = if route.chiplet == crate::word_chiplets::protocol::ADD_CARRY {
            let stage = clock();
            #[cfg(feature = "prover")]
            let span = tracing::info_span!("Repeated adjoint column grouping plan").entered();
            let plan = column_groups::prepare(&block.rows, ports);
            #[cfg(feature = "prover")]
            drop(span);
            profile.grouping_plan_ms += elapsed(stage);
            if plan.is_none() {
                profile.grouping_fallback_blocks += 1;
            }
            plan
        } else {
            None
        };
        if let Some(plan) = plan {
            profile.grouping_selected_blocks += 1;
            profile.grouping_original_functions = profile
                .grouping_original_functions
                .saturating_add(plan.original_functions as u64);
            profile.grouping_generated_functions = profile
                .grouping_generated_functions
                .saturating_add(plan.groups.len() as u64);
            profile.grouping_function_values_avoided =
                profile.grouping_function_values_avoided.saturating_add(
                    ((plan.original_functions - plan.groups.len()) as u64)
                        .saturating_mul(count as u64),
                );
            profile.grouping_original_scatter_values =
                profile.grouping_original_scatter_values.saturating_add(
                    (plan.original_scatter_columns as u64).saturating_mul(count as u64),
                );
            profile.grouping_scatter_values = profile
                .grouping_scatter_values
                .saturating_add((plan.scatter_columns as u64).saturating_mul(count as u64));
            profile.grouping_plan_peak_nonzeros = profile
                .grouping_plan_peak_nonzeros
                .max(plan.original_scatter_columns);
            profile.grouping_plan_peak_payload_bytes = profile
                .grouping_plan_peak_payload_bytes
                .max(plan.payload_bytes);
            for group in &plan.groups {
                stream(
                    |first, output| additive_weights(&group.functional, group.scale, first, output),
                    block,
                    route.first,
                    group.columns.iter().map(|&column| (column, 1)),
                    &mut words,
                    &mut scratch,
                    &mut profile,
                )?;
            }
        } else {
            for (row, row_terms) in block.rows.iter().zip(ports) {
                if row.terms.is_empty() {
                    continue;
                }
                for &term in row_terms {
                    stream(
                        |first, output| weights(term, first, output),
                        block,
                        route.first,
                        row.terms.iter().map(|&(column, k)| (column, k[0])),
                        &mut words,
                        &mut scratch,
                        &mut profile,
                    )?;
                }
            }
        }
    }

    Ok((MatrixPullback { words, constant }, profile))
}
