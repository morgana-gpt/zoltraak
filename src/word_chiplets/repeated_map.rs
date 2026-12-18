//! Compact repeated affine blocks, with exact deliberately nonsuccinct queries.
//!
//! A block adds the same small matrix for every live source record. Neither
//! application nor adjoint stores an expanded matrix. MLE queries enumerate
//! all visits/nonzeros, and create no proof hints or fast-verifier claim.
//! Scalar entries are genuine E coefficients, not Boolean bit projections.
#[cfg(not(feature = "prover"))]
use crate::K as WordField;
use crate::{
    description::FieldAffine, word_chiplets::matrix::MatrixPullback, Error, ErrorPath, Result, E,
};
#[cfg(feature = "prover")]
use primitives::field::F64 as WordField;
use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Mul};

/// Addresses are in scalar cells. Source columns within one record are
/// contiguous; target rows and visits have independent public strides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepeatedBlock {
    pub source_offset: u64,
    pub source_visit_stride: u64,
    pub source_width: u32,
    pub target_offset: u64,
    pub target_visit_stride: u64,
    pub target_row_stride: u64,
    pub visits: u32,
    /// Row constants and coefficients use the existing [low, high] E basis.
    /// Columns are strictly increasing, in range, with nonzero coefficients.
    pub rows: Vec<FieldAffine>,
}

/// Contributions of different blocks, rows or visits ADD at overlapping
/// target addresses. Constants form a separate affine vector, not a fake
/// committed constant-one input column.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepeatedMap {
    pub source_len: u64,
    pub target_len: u64,
    pub blocks: Vec<RepeatedBlock>,
}

#[derive(Clone, Copy, Debug)]
pub struct PreparedMap<'map> {
    map: &'map RepeatedMap,
}

/// Checked K-only coefficients/constants. The ordinary image path never
/// allocates F128 output cells or drops an E coefficient's high limb.
#[derive(Clone, Copy, Debug)]
pub struct PreparedKMap<'map> {
    prepared: PreparedMap<'map>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MleEvaluation<F = E> {
    /// Sum M[row,column] eq(row_point,row) eq(column_point,column).
    pub matrix: F,
    /// MLE of the separate affine constant vector at row_point.
    pub affine: F,
}

#[cfg(feature = "prover")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeAdjoint {
    pub words: Vec<primitives::field::F128>,
    pub constant: primitives::field::F128,
}

fn invalid(detail: &'static str) -> Error {
    Error::new(
        ErrorPath::Description,
        crate::ErrorType::MustNotHappen,
        detail,
    )
}

fn end(offset: u64, stride: u64, count: u64, width: u64) -> Result<u64> {
    if count == 0 {
        return Ok(offset);
    }
    (count - 1)
        .checked_mul(stride)
        .and_then(|last| offset.checked_add(last))
        .and_then(|last| last.checked_add(width))
        .ok_or_else(|| invalid("repeated map address overflow"))
}

impl RepeatedMap {
    pub fn validate(&self) -> Result<()> {
        for block in &self.blocks {
            for row in &block.rows {
                let mut previous = None;
                for &(column, coefficient) in &row.terms {
                    if column >= block.source_width
                        || coefficient == [0, 0]
                        || previous.is_some_and(|old| old >= column)
                    {
                        return Err(invalid("repeated map noncanonical local column"));
                    }
                    previous = Some(column);
                }
            }
            let source_end = end(
                block.source_offset,
                block.source_visit_stride,
                u64::from(block.visits),
                u64::from(block.source_width),
            )?;
            let rows = u64::try_from(block.rows.len())
                .map_err(|_| invalid("repeated map row count overflow"))?;
            let target_width = if rows == 0 {
                0
            } else {
                (rows - 1)
                    .checked_mul(block.target_row_stride)
                    .and_then(|last| last.checked_add(1))
                    .ok_or_else(|| invalid("repeated map target row overflow"))?
            };
            let target_end = end(
                block.target_offset,
                block.target_visit_stride,
                u64::from(block.visits),
                target_width,
            )?;
            if source_end > self.source_len || target_end > self.target_len {
                return Err(invalid("repeated map block exceeds declared domain"));
            }
        }
        Ok(())
    }
    pub fn prepare(&self) -> Result<PreparedMap<'_>> {
        self.validate()?;
        Ok(PreparedMap { map: self })
    }
    pub fn apply_words(&self, source: &[u64]) -> Result<Vec<u64>> {
        self.prepare()?.as_k()?.apply_words(source)
    }
    pub fn apply(&self, source: &[E]) -> Result<Vec<E>> {
        self.prepare()?.apply(source)
    }
    pub fn adjoint(&self, weights: &[E]) -> Result<MatrixPullback> {
        self.prepare()?.adjoint(weights)
    }
    pub fn evaluate_mle(&self, row_point: &[E], column_point: &[E]) -> Result<MleEvaluation> {
        self.prepare()?.evaluate_mle(row_point, column_point)
    }
}

fn zeros<F: MapScalar>(length: u64) -> Result<Vec<F>> {
    let length = usize::try_from(length).map_err(|_| invalid("repeated map host size overflow"))?;
    let mut values = Vec::new();
    values
        .try_reserve_exact(length)
        .map_err(|_| invalid("repeated map allocation exceeds host capacity"))?;
    values.resize(length, F::ZERO);
    Ok(values)
}

trait MapScalar: Copy + Add<Output = Self> + AddAssign + Mul<Output = Self> {
    const ZERO: Self;
    const ONE: Self;
    fn coefficient(value: [u64; 2]) -> Self;
    fn scale(self, coefficient: [u64; 2]) -> Self;
}
impl MapScalar for E {
    const ZERO: Self = E::ZERO;
    const ONE: Self = E::ONE;
    fn coefficient([low, high]: [u64; 2]) -> Self {
        E::new(low, high)
    }
    #[inline]
    fn scale(self, coefficient: [u64; 2]) -> Self {
        match coefficient {
            [0, 0] => Self::ZERO,
            [1, 0] => self,
            [low, 0] => self * crate::K(low),
            [low, high] => self * E::new(low, high),
        }
    }
}
#[cfg(feature = "prover")]
impl MapScalar for primitives::field::F128 {
    const ZERO: Self = Self::ZERO;
    const ONE: Self = Self::ONE;
    fn coefficient([low, high]: [u64; 2]) -> Self {
        Self::new(low, high)
    }
    #[inline]
    fn scale(self, coefficient: [u64; 2]) -> Self {
        match coefficient {
            [0, 0] => Self::ZERO,
            [1, 0] => self,
            [low, 0] => self.mul_base(primitives::field::F64(low)),
            [low, high] => self * Self::new(low, high),
        }
    }
}

fn apply<F: MapScalar>(map: &RepeatedMap, source: &[F]) -> Result<Vec<F>> {
    if source.len() as u64 != map.source_len {
        return Err(invalid("repeated map source length mismatch"));
    }
    let mut target = zeros(map.target_len)?;
    for block in &map.blocks {
        for visit in 0..u64::from(block.visits) {
            // Preparation checked the largest addresses. All loop addresses
            // below are therefore in range without repeated per-term checks.
            let source_base = block.source_offset + visit * block.source_visit_stride;
            let target_base = block.target_offset + visit * block.target_visit_stride;
            for (row_index, row) in block.rows.iter().enumerate() {
                let mut value = F::coefficient(row.constant);
                for &(column, coefficient) in &row.terms {
                    value += source[(source_base + u64::from(column)) as usize].scale(coefficient);
                }
                target[(target_base + row_index as u64 * block.target_row_stride) as usize] +=
                    value;
            }
        }
    }
    Ok(target)
}

fn adjoint<F: MapScalar>(map: &RepeatedMap, weights: &[F]) -> Result<(Vec<F>, F)> {
    if weights.len() as u64 != map.target_len {
        return Err(invalid("repeated map adjoint length mismatch"));
    }
    let mut words = zeros(map.source_len)?;
    let mut constant = F::ZERO;
    for block in &map.blocks {
        for visit in 0..u64::from(block.visits) {
            let source_base = block.source_offset + visit * block.source_visit_stride;
            let target_base = block.target_offset + visit * block.target_visit_stride;
            for (row_index, row) in block.rows.iter().enumerate() {
                let weight =
                    weights[(target_base + row_index as u64 * block.target_row_stride) as usize];
                if row.constant != [0, 0] {
                    constant += weight.scale(row.constant);
                }
                for &(column, coefficient) in &row.terms {
                    words[(source_base + u64::from(column)) as usize] += weight.scale(coefficient);
                }
            }
        }
    }
    Ok((words, constant))
}

fn domain(length: u64, bits: usize) -> Result<()> {
    if bits > u64::BITS as usize || (bits < 64 && length > 1u64 << bits) {
        return Err(invalid("repeated map MLE point does not cover domain"));
    }
    Ok(())
}
fn equality<F: MapScalar>(point: &[F], address: u64) -> F {
    point.iter().enumerate().fold(F::ONE, |weight, (bit, &r)| {
        weight
            * if address >> bit & 1 == 0 {
                F::ONE + r
            } else {
                r
            }
    })
}
fn mle<F: MapScalar>(
    map: &RepeatedMap,
    row_point: &[F],
    column_point: &[F],
) -> Result<MleEvaluation<F>> {
    domain(map.target_len, row_point.len())?;
    domain(map.source_len, column_point.len())?;
    let mut result = MleEvaluation {
        matrix: F::ZERO,
        affine: F::ZERO,
    };
    for block in &map.blocks {
        for visit in 0..u64::from(block.visits) {
            let source_base = block.source_offset + visit * block.source_visit_stride;
            let target_base = block.target_offset + visit * block.target_visit_stride;
            for (row_index, row) in block.rows.iter().enumerate() {
                let row_weight = equality(
                    row_point,
                    target_base + row_index as u64 * block.target_row_stride,
                );
                result.affine += row_weight * F::coefficient(row.constant);
                for &(column, coefficient) in &row.terms {
                    result.matrix += row_weight
                        * F::coefficient(coefficient)
                        * equality(column_point, source_base + u64::from(column));
                }
            }
        }
    }
    Ok(result)
}

impl<'map> PreparedMap<'map> {
    pub fn description(&self) -> &'map RepeatedMap {
        self.map
    }
    pub fn as_k(self) -> Result<PreparedKMap<'map>> {
        if self
            .map
            .blocks
            .iter()
            .flat_map(|block| &block.rows)
            .any(|row| {
                row.constant[1] != 0 || row.terms.iter().any(|(_, coefficient)| coefficient[1] != 0)
            })
        {
            return Err(invalid("repeated map is not K-valued"));
        }
        Ok(PreparedKMap { prepared: self })
    }
    pub fn apply(&self, source: &[E]) -> Result<Vec<E>> {
        apply(self.map, source)
    }
    pub fn adjoint(&self, weights: &[E]) -> Result<MatrixPullback> {
        let (words, constant) = adjoint(self.map, weights)?;
        Ok(MatrixPullback { words, constant })
    }
    pub fn evaluate_mle(&self, row_point: &[E], column_point: &[E]) -> Result<MleEvaluation> {
        mle(self.map, row_point, column_point)
    }
    #[cfg(feature = "prover")]
    pub fn apply_native(
        &self,
        source: &[primitives::field::F128],
    ) -> Result<Vec<primitives::field::F128>> {
        apply(self.map, source)
    }
    #[cfg(feature = "prover")]
    pub fn adjoint_native(&self, weights: &[primitives::field::F128]) -> Result<NativeAdjoint> {
        let (words, constant) = adjoint(self.map, weights)?;
        Ok(NativeAdjoint { words, constant })
    }
    #[cfg(feature = "prover")]
    pub fn evaluate_mle_native(
        &self,
        row_point: &[primitives::field::F128],
        column_point: &[primitives::field::F128],
    ) -> Result<MleEvaluation<primitives::field::F128>> {
        mle(self.map, row_point, column_point)
    }
}

impl PreparedKMap<'_> {
    pub fn apply_words(&self, source: &[u64]) -> Result<Vec<u64>> {
        let map = self.prepared.map;
        if source.len() as u64 != map.source_len {
            return Err(invalid("repeated K map source length mismatch"));
        }
        let mut target = Vec::new();
        let length = usize::try_from(map.target_len)
            .map_err(|_| invalid("repeated map host size overflow"))?;
        target
            .try_reserve_exact(length)
            .map_err(|_| invalid("repeated map allocation exceeds host capacity"))?;
        target.resize(length, 0);
        self.apply_words_into_segments(source, &mut [target.as_mut_slice()])?;
        Ok(target)
    }
    /// Write directly into final port buffers. Their concatenation is the
    /// target vector, including its public zero padding. Validate all lengths
    /// before clearing buffers; overlapping contributions still add.
    pub fn apply_words_into_segments(
        &self,
        source: &[u64],
        segments: &mut [&mut [u64]],
    ) -> Result<()> {
        let map = self.prepared.map;
        if source.len() as u64 != map.source_len {
            return Err(invalid("repeated K map source length mismatch"));
        }
        let mut offsets = Vec::with_capacity(segments.len() + 1);
        offsets.push(0usize);
        for segment in segments.iter() {
            let end = offsets
                .last()
                .unwrap()
                .checked_add(segment.len())
                .ok_or_else(|| invalid("repeated K map segment length overflow"))?;
            offsets.push(end);
        }
        if *offsets.last().unwrap() as u64 != map.target_len {
            return Err(invalid("repeated K map segment length mismatch"));
        }
        for segment in segments.iter_mut() {
            segment.fill(0);
        }
        for block in &map.blocks {
            if block.visits == 0 {
                continue;
            }
            for (row_index, row) in block.rows.iter().enumerate() {
                if row.constant == [0, 0] && row.terms.is_empty() {
                    continue;
                }
                let first = block.target_offset + row_index as u64 * block.target_row_stride;
                let last = first + u64::from(block.visits - 1) * block.target_visit_stride;
                let segment = offsets[1..].partition_point(|&end| end <= first as usize);
                if last < offsets[segment + 1] as u64 {
                    // A transport row stays inside one final port buffer.
                    // Resolve that buffer once, rather than once per scalar.
                    let destination = &mut segments[segment];
                    let first = first as usize - offsets[segment];
                    for visit in 0..u64::from(block.visits) {
                        let source_base = block.source_offset + visit * block.source_visit_stride;
                        destination[first + (visit * block.target_visit_stride) as usize] ^=
                            evaluate_k_row(row, source, source_base);
                    }
                } else {
                    // General public maps may stride across buffer boundaries.
                    // Preserve their additive/overlapping semantics exactly.
                    for visit in 0..u64::from(block.visits) {
                        let source_base = block.source_offset + visit * block.source_visit_stride;
                        let address = (first + visit * block.target_visit_stride) as usize;
                        let segment = offsets[1..].partition_point(|&end| end <= address);
                        segments[segment][address - offsets[segment]] ^=
                            evaluate_k_row(row, source, source_base);
                    }
                }
            }
        }
        Ok(())
    }
    pub fn adjoint(&self, weights: &[E]) -> Result<MatrixPullback> {
        self.prepared.adjoint(weights)
    }
    pub fn evaluate_mle(&self, row_point: &[E], column_point: &[E]) -> Result<MleEvaluation> {
        self.prepared.evaluate_mle(row_point, column_point)
    }
    #[cfg(feature = "prover")]
    pub fn adjoint_native(&self, weights: &[primitives::field::F128]) -> Result<NativeAdjoint> {
        self.prepared.adjoint_native(weights)
    }
}

#[inline]
fn evaluate_k_row(row: &FieldAffine, source: &[u64], source_base: u64) -> u64 {
    row.terms
        .iter()
        .fold(row.constant[0], |value, &(column, coefficient)| {
            let word = source[(source_base + u64::from(column)) as usize];
            value
                ^ match coefficient[0] {
                    1 => word,
                    scalar => (WordField(scalar) * WordField(word)).0,
                }
        })
}
