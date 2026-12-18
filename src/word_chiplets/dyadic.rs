//! Aligned public tilings on both sides of the universal K-linear word map.
use super::{
    matrix::{MatrixPullback, multiply_extension_word},
    primary::{PrimaryLayout, intervals},
    tiling::*,
};
use crate::{E, Error, ErrorPath, Result};
use serde::Serialize;
use std::cmp::Reverse;

const IMAGE_BLOCK_WORDS: usize = 1 << 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SecondaryTile {
    pub component: u32,
    pub invocation: u32,
    pub visit_start: u32,
    pub visit_log: u8,
    pub dense_offset: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DyadicChipletShape {
    pub signature: Signature,
    pub live_instances: usize,
    pub padded_instances: usize,
    pub tiles: Vec<SecondaryTile>,
}

/// Both layouts are derived from the fixed program and public counts. No
/// verifier-selected or witness-selected routing table is accepted here.
#[derive(Clone, Debug)]
pub struct WordLayout<'program> {
    pub(super) components: &'program [ComponentImages],
    pub(super) primary: PrimaryLayout,
    pub(super) shapes: Vec<DyadicChipletShape>,
}

impl<'program> WordLayout<'program> {
    pub fn compile(
        registry: &Registry,
        components: &'program [ComponentImages],
        counts: &[u32],
    ) -> Result<Self> {
        if components.len() != counts.len() {
            return Err(invalid("dyadic component/count directory mismatch"));
        }
        for component in components {
            component.validate(registry)?;
        }
        let widths: Vec<_> = components.iter().map(|c| c.matrix.witness_words).collect();
        let primary = PrimaryLayout::compile(&widths, counts)?;
        let mut shapes: Vec<_> = registry
            .signatures()
            .iter()
            .map(|&signature| DyadicChipletShape {
                signature,
                live_instances: 0,
                padded_instances: 1,
                tiles: vec![],
            })
            .collect();
        for (component, (images, &count)) in components.iter().zip(counts).enumerate() {
            if images.invocations.len() > u32::MAX as usize {
                return Err(invalid("dyadic invocation count exceeds u32"));
            }
            for (invocation, call) in images.invocations.iter().enumerate() {
                let shape = &mut shapes[registry
                    .signatures()
                    .binary_search_by_key(&call.chiplet, |s| s.id)
                    .unwrap()];
                for block in intervals(count) {
                    shape.tiles.push(SecondaryTile {
                        component: component as u32,
                        invocation: invocation as u32,
                        visit_start: block.start,
                        visit_log: block.log_size,
                        dense_offset: 0,
                    });
                }
            }
        }
        for shape in &mut shapes {
            shape.tiles.sort_unstable_by_key(|tile| {
                (
                    Reverse(tile.visit_log),
                    tile.component,
                    tile.invocation,
                    tile.visit_start,
                )
            });
            let mut cursor = 0usize;
            for tile in &mut shape.tiles {
                let size = 1usize << tile.visit_log;
                if cursor % size != 0 {
                    return Err(invalid("secondary tile offset is not aligned"));
                }
                tile.dense_offset = cursor;
                cursor = cursor
                    .checked_add(size)
                    .ok_or_else(|| invalid("dyadic chiplet size overflow"))?;
            }
            shape.live_instances = cursor;
            shape.padded_instances = cursor
                .max(1)
                .checked_next_power_of_two()
                .ok_or_else(|| invalid("dyadic chiplet padding overflow"))?;
            shape
                .padded_instances
                .checked_mul(usize::from(shape.signature.ports))
                .ok_or_else(|| invalid("dyadic chiplet port size overflow"))?;
        }
        Ok(Self {
            components,
            primary,
            shapes,
        })
    }

    pub fn primary(&self) -> &PrimaryLayout {
        &self.primary
    }
    pub fn shapes(&self) -> &[DyadicChipletShape] {
        &self.shapes
    }
    pub fn pack_primary(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<u64>> {
        self.primary.pack(frames)
    }

    pub fn materialize(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<DenseChiplet>> {
        self.primary.validate_frames(frames)?;
        Ok(self
            .shapes
            .iter()
            .map(|shape| {
                let mut ports =
                    vec![vec![0; shape.padded_instances]; usize::from(shape.signature.ports)];
                for tile in &shape.tiles {
                    let component = &self.components[tile.component as usize];
                    let invocation = &component.invocations[tile.invocation as usize];
                    for (out, &row) in ports.iter_mut().zip(&invocation.image_rows) {
                        let expression = &component.matrix.rows[row as usize];
                        for visit in 0..1usize << tile.visit_log {
                            out[tile.dense_offset + visit] = expression.evaluate_validated(
                                &frames[tile.component as usize][tile.visit_start as usize + visit],
                            );
                        }
                    }
                }
                DenseChiplet {
                    id: shape.signature.id,
                    ports,
                }
            })
            .collect())
    }

    /// Apply the affine matrix and secondary routing directly from the
    /// already packed primary words. A source column is contiguous within
    /// every public visit tile; no component-frame reconstruction is needed.
    pub fn materialize_from_primary(&self, words: &[u64]) -> Result<Vec<DenseChiplet>> {
        if words.len() != self.primary.word_count() {
            return Err(invalid(
                "packed image source length disagrees with primary layout",
            ));
        }
        let mut images = Vec::with_capacity(self.shapes.len());
        for shape in &self.shapes {
            // Separate zero allocations avoid copying a large zero vector
            // when cloning an outer Vec. Unwritten padding remains zero.
            let mut ports: Vec<Vec<u64>> = (0..shape.signature.ports)
                .map(|_| vec![0; shape.padded_instances])
                .collect();
            for tile in &shape.tiles {
                let component = &self.components[tile.component as usize];
                let invocation = &component.invocations[tile.invocation as usize];
                let count = 1usize << tile.visit_log;
                for (port, &row) in ports.iter_mut().zip(&invocation.image_rows) {
                    let expression = &component.matrix.rows[row as usize];
                    if expression.terms.is_empty() && expression.constant == 0 {
                        continue;
                    }
                    // Most source rows have at most four terms. Keep their
                    // validated source offsets on the stack, including in
                    // highly fragmented public layouts.
                    let mut local_terms = [(0usize, 0u64); 4];
                    let mut large_terms = Vec::new();
                    for (index, term) in expression.terms.iter().enumerate() {
                        let base = self.primary.source_base(
                            tile.component,
                            term.column,
                            tile.visit_start,
                            tile.visit_log,
                        )?;
                        if base.checked_add(count).is_none_or(|end| end > words.len()) {
                            return Err(invalid("packed image source tile exceeds primary words"));
                        }
                        if expression.terms.len() <= local_terms.len() {
                            local_terms[index] = (base, term.coefficient);
                        } else {
                            large_terms.push((base, term.coefficient));
                        }
                    }
                    let terms = if expression.terms.len() <= local_terms.len() {
                        &local_terms[..expression.terms.len()]
                    } else {
                        large_terms.as_slice()
                    };
                    let destination = &mut port[tile.dense_offset..tile.dense_offset + count];
                    let write = |block: usize, destination: &mut [u64]| {
                        write_primary_image_block(
                            destination,
                            words,
                            terms,
                            expression.constant,
                            block * IMAGE_BLOCK_WORDS,
                        );
                    };
                    #[cfg(feature = "prover")]
                    if count >= 4 * IMAGE_BLOCK_WORDS {
                        parallel::chunks_mut(destination, IMAGE_BLOCK_WORDS, write);
                    } else {
                        write(0, destination);
                    }
                    #[cfg(not(feature = "prover"))]
                    write(0, destination);
                }
            }
            images.push(DenseChiplet {
                id: shape.signature.id,
                ports,
            });
        }
        Ok(images)
    }

    /// One streaming adjoint in the new physical primary order. Tile alignment
    /// makes each source word's entire visit block contiguous in both tables.
    pub fn pullback_to_primary(&self, weights: &[DenseWeights]) -> Result<MatrixPullback> {
        if weights.len() != self.shapes.len() {
            return Err(invalid("dyadic functional directory mismatch"));
        }
        for (shape, weights) in self.shapes.iter().zip(weights) {
            if weights.id != shape.signature.id
                || weights.ports.len() != usize::from(shape.signature.ports)
                || weights
                    .ports
                    .iter()
                    .any(|port| port.len() != shape.padded_instances)
            {
                return Err(invalid("dyadic dense functional shape mismatch"));
            }
        }
        let mut out = MatrixPullback {
            constant: E::ZERO,
            words: vec![E::ZERO; self.primary.word_count()],
        };
        for (shape, weights) in self.shapes.iter().zip(weights) {
            for tile in &shape.tiles {
                let component = &self.components[tile.component as usize];
                let invocation = &component.invocations[tile.invocation as usize];
                let size = 1usize << tile.visit_log;
                for (port, &row) in weights.ports.iter().zip(&invocation.image_rows) {
                    let weights = &port[tile.dense_offset..tile.dense_offset + size];
                    let expression = &component.matrix.rows[row as usize];
                    if expression.constant != 0 {
                        out.constant += multiply_extension_word(
                            weights.iter().copied().sum(),
                            expression.constant,
                        );
                    }
                    for term in &expression.terms {
                        let base = self.primary.source_base(
                            tile.component,
                            term.column,
                            tile.visit_start,
                            tile.visit_log,
                        )?;
                        for (out, &weight) in out.words[base..base + size].iter_mut().zip(weights) {
                            *out += multiply_extension_word(weight, term.coefficient);
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    pub(super) fn shape_index(&self, chiplet: ChipletId) -> Result<usize> {
        self.shapes
            .binary_search_by_key(&chiplet, |shape| shape.signature.id)
            .map_err(|_| invalid("dyadic functional refers to unknown chiplet"))
    }
}

fn write_primary_image_block(
    destination: &mut [u64],
    words: &[u64],
    terms: &[(usize, u64)],
    constant: u64,
    offset: usize,
) {
    use super::matrix::multiply_words;
    match terms {
        [(base, 1)] if constant == 0 => {
            destination.copy_from_slice(&words[base + offset..base + offset + destination.len()]);
        }
        [(first, 1), (second, 1)] => {
            for (index, value) in destination.iter_mut().enumerate() {
                *value = constant ^ words[first + offset + index] ^ words[second + offset + index];
            }
        }
        [(first, 1), (second, 1), (third, 1)] => {
            for (index, value) in destination.iter_mut().enumerate() {
                *value = constant
                    ^ words[first + offset + index]
                    ^ words[second + offset + index]
                    ^ words[third + offset + index];
            }
        }
        _ => {
            destination.fill(constant);
            for &(base, coefficient) in terms {
                let source = &words[base + offset..base + offset + destination.len()];
                if coefficient == 1 {
                    for (out, &value) in destination.iter_mut().zip(source) {
                        *out ^= value;
                    }
                } else {
                    for (out, &value) in destination.iter_mut().zip(source) {
                        *out ^= multiply_words(coefficient, value);
                    }
                }
            }
        }
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}
