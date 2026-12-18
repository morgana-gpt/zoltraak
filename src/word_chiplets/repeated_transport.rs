//! Tight frame-major source records and one compact repeated affine map.
//! No dyadic source/target tiles are constructed on this transport path.
use super::*;
use crate::{
    description::FieldAffine,
    word_chiplets::{
        matrix::MatrixPullback,
        repeated_map::{RepeatedBlock, RepeatedMap},
    },
};

pub(super) enum TransportLayout<'a> {
    Dyadic(WordLayout<'a>),
    Repeated(RepeatedLayout),
}
impl<'a> TransportLayout<'a> {
    pub fn compile(
        registry: &Registry,
        components: &'a [ComponentImages],
        counts: &[u32],
        repeated: bool,
    ) -> Result<Self> {
        if repeated {
            Ok(Self::Repeated(RepeatedLayout::compile(
                registry, components, counts,
            )?))
        } else {
            Ok(Self::Dyadic(WordLayout::compile(
                registry, components, counts,
            )?))
        }
    }
    pub fn dyadic(&self) -> Result<&WordLayout<'a>> {
        match self {
            Self::Dyadic(layout) => Ok(layout),
            Self::Repeated(_) => Err(invalid("repeated transport cannot use dyadic closing")),
        }
    }
    pub fn shapes(&self) -> &[DyadicChipletShape] {
        match self {
            Self::Dyadic(layout) => layout.shapes(),
            Self::Repeated(layout) => &layout.shapes,
        }
    }
    pub fn pack_primary(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<u64>> {
        match self {
            Self::Dyadic(layout) => layout.pack_primary(frames),
            Self::Repeated(layout) => layout.pack(frames),
        }
    }
    #[cfg(feature = "prover")]
    pub fn materialize_from_primary(&self, words: &[u64]) -> Result<Vec<DenseChiplet>> {
        match self {
            Self::Dyadic(layout) => layout.materialize_from_primary(words),
            Self::Repeated(layout) => layout.materialize(words),
        }
    }
    pub fn pullback_to_primary(&self, weights: Vec<DenseWeights>) -> Result<MatrixPullback> {
        match self {
            Self::Dyadic(layout) => layout.pullback_to_primary(&weights),
            Self::Repeated(layout) => layout.pullback(weights),
        }
    }
    pub fn pullback_terms(
        &self,
        terms: &[ImageTerm],
    ) -> Result<(MatrixPullback, RepeatedAdjointProfile)> {
        match self {
            Self::Repeated(layout) => super::repeated_adjoint::pullback(
                &layout.map,
                &layout.routing,
                &layout.shapes,
                terms,
            ),
            Self::Dyadic(_) => Err(invalid(
                "dyadic transport cannot use repeated functional adjoint",
            )),
        }
    }
}

pub(super) struct RepeatedLayout {
    widths: Vec<u32>,
    counts: Vec<u32>,
    // Reuse only signature/count metadata. The legacy `tiles` member is EMPTY.
    shapes: Vec<DyadicChipletShape>,
    map: RepeatedMap,
    routing: Vec<RepeatedRouting>,
}
impl RepeatedLayout {
    pub fn compile(
        registry: &Registry,
        components: &[ComponentImages],
        counts: &[u32],
    ) -> Result<Self> {
        if components.len() != counts.len() {
            return Err(invalid("repeated component/count directory"));
        }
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
        let mut source_offsets = Vec::with_capacity(components.len());
        let mut source_len = 0usize;
        for (component, &count) in components.iter().zip(counts) {
            component.validate(registry)?;
            source_offsets.push(source_len);
            source_len = source_len
                .checked_add(
                    (component.matrix.witness_words as usize)
                        .checked_mul(count as usize)
                        .ok_or_else(|| invalid("repeated source size overflow"))?,
                )
                .ok_or_else(|| invalid("repeated source size overflow"))?;
            for invocation in &component.invocations {
                let index = registry
                    .signatures()
                    .binary_search_by_key(&invocation.chiplet, |signature| signature.id)
                    .map_err(|_| invalid("unknown repeated chiplet"))?;
                shapes[index].live_instances = shapes[index]
                    .live_instances
                    .checked_add(count as usize)
                    .ok_or_else(|| invalid("repeated chiplet count overflow"))?;
            }
        }
        let mut target_offsets = Vec::with_capacity(shapes.len());
        let mut target_len = 0usize;
        for shape in &mut shapes {
            shape.padded_instances = shape
                .live_instances
                .max(1)
                .checked_next_power_of_two()
                .ok_or_else(|| invalid("repeated chiplet padding overflow"))?;
            target_offsets.push(target_len);
            target_len = target_len
                .checked_add(
                    shape
                        .padded_instances
                        .checked_mul(usize::from(shape.signature.ports))
                        .ok_or_else(|| invalid("repeated target size overflow"))?,
                )
                .ok_or_else(|| invalid("repeated target size overflow"))?;
        }
        let mut offsets = vec![0usize; shapes.len()];
        let mut blocks = vec![];
        let mut routing = vec![];
        for (component_index, (component, &count)) in components.iter().zip(counts).enumerate() {
            for invocation in &component.invocations {
                let index = registry
                    .signatures()
                    .binary_search_by_key(&invocation.chiplet, |signature| signature.id)
                    .map_err(|_| invalid("unknown repeated chiplet"))?;
                let rows = invocation
                    .image_rows
                    .iter()
                    .map(|&row| {
                        let affine = &component.matrix.rows[row as usize];
                        FieldAffine {
                            constant: [affine.constant, 0],
                            terms: affine
                                .terms
                                .iter()
                                .map(|term| (term.column, [term.coefficient, 0]))
                                .collect(),
                        }
                    })
                    .collect();
                routing.push(RepeatedRouting {
                    chiplet: invocation.chiplet,
                    first: offsets[index],
                });
                blocks.push(RepeatedBlock {
                    source_offset: source_offsets[component_index] as u64,
                    source_visit_stride: u64::from(component.matrix.witness_words),
                    source_width: component.matrix.witness_words,
                    target_offset: (target_offsets[index] + offsets[index]) as u64,
                    target_visit_stride: 1,
                    target_row_stride: shapes[index].padded_instances as u64,
                    visits: count,
                    rows,
                });
                offsets[index] = offsets[index]
                    .checked_add(count as usize)
                    .ok_or_else(|| invalid("repeated invocation offset overflow"))?;
            }
        }
        let map = RepeatedMap {
            source_len: source_len as u64,
            target_len: target_len as u64,
            blocks,
        };
        map.prepare()?.as_k()?;
        Ok(Self {
            widths: components
                .iter()
                .map(|component| component.matrix.witness_words)
                .collect(),
            counts: counts.to_vec(),
            shapes,
            map,
            routing,
        })
    }
    fn pack(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<u64>> {
        if frames.len() != self.widths.len() {
            return Err(invalid("repeated frame directory"));
        }
        let mut words = Vec::with_capacity(self.map.source_len as usize);
        for ((frames, &width), &count) in frames.iter().zip(&self.widths).zip(&self.counts) {
            if frames.len() != count as usize
                || frames.iter().any(|frame| frame.len() != width as usize)
            {
                return Err(invalid("repeated frame width or visit count"));
            }
            for frame in frames {
                words.extend_from_slice(frame);
            }
        }
        Ok(words)
    }
    #[cfg(feature = "prover")]
    fn materialize(&self, words: &[u64]) -> Result<Vec<DenseChiplet>> {
        let mut dense: Vec<_> = self
            .shapes
            .iter()
            .map(|shape| DenseChiplet {
                id: shape.signature.id,
                ports: vec![vec![0; shape.padded_instances]; usize::from(shape.signature.ports)],
            })
            .collect();
        let mut segments: Vec<_> = dense
            .iter_mut()
            .flat_map(|table| table.ports.iter_mut().map(Vec::as_mut_slice))
            .collect();
        self.map
            .prepare()?
            .as_k()?
            .apply_words_into_segments(words, &mut segments)?;
        Ok(dense)
    }
    fn pullback(&self, weights: Vec<DenseWeights>) -> Result<MatrixPullback> {
        if weights.len() != self.shapes.len() {
            return Err(invalid("repeated functional family directory"));
        }
        for (weights, shape) in weights.iter().zip(&self.shapes) {
            if weights.id != shape.signature.id
                || weights.ports.len() != usize::from(shape.signature.ports)
                || weights
                    .ports
                    .iter()
                    .any(|port| port.len() != shape.padded_instances)
            {
                return Err(invalid("repeated functional shape"));
            }
        }
        #[cfg(feature = "prover")]
        {
            let weights: Vec<_> = weights
                .into_iter()
                .flat_map(|table| table.ports.into_iter().flatten())
                .map(|value| primitives::field::F128::new(value.c0, value.c1))
                .collect();
            let pulled = self.map.prepare()?.as_k()?.adjoint_native(&weights)?;
            Ok(MatrixPullback {
                words: pulled
                    .words
                    .into_iter()
                    .map(|value| E::new(value.c0, value.c1))
                    .collect(),
                constant: E::new(pulled.constant.c0, pulled.constant.c1),
            })
        }
        #[cfg(not(feature = "prover"))]
        {
            let weights: Vec<_> = weights
                .into_iter()
                .flat_map(|table| table.ports.into_iter().flatten())
                .collect();
            self.map.prepare()?.as_k()?.adjoint(&weights)
        }
    }
}
