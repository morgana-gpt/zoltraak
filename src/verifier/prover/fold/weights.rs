//! Each incoming functional is L(row) R(column). The three row terms of a
//! fresh program claim share one R and therefore one forward matrix product.
use super::super::{F128, Program, native, native_point};
use super::{FoldMap, Weight, axis::Axis};
use crate::verifier::{Accumulator, RoundMatrixClaim, TemplateClaim, round_matrix::WIRE_BITS};
use primitives::multilinear::eq_table_serial;

pub(super) struct Functional {
    pub rows: Vec<Weight>,
    pub point: Vec<F128>,
    pub suffix: Vec<F128>,
}
impl Functional {
    pub fn point(m: FoldMap<'_>, point: &[crate::E], row_bits: usize, scale: F128) -> Self {
        let (row, column) = point.split_at(row_bits);
        let mut row = m.rows.equality(&native_point(row));
        row.scale = scale;
        Self {
            rows: vec![row],
            point: native_point(column),
            suffix: vec![],
        }
    }
    pub fn inherited(m: FoldMap<'_>, p: &Program, q: &Accumulator, scale: F128) -> Self {
        Self::point(m, &q.point, 3 + usize::from(p.output_bits), scale)
    }
    pub fn round(q: &RoundMatrixClaim, scale: F128) -> Self {
        let mut lane = native_point(&q.output_lanes());
        lane.resize(1 << (WIRE_BITS - 6), F128::ZERO);
        Self {
            rows: vec![Weight {
                scale,
                tables: vec![eq_table_serial(&native_point(&q.output[..6])), lane],
            }],
            point: native_point(&q.input),
            suffix: vec![],
        }
    }
    pub fn fresh(m: FoldMap<'_>, p: &Program, q: &TemplateClaim, scale: F128) -> Self {
        let operands = &q.operands;
        let row_weight = |group: std::ops::Range<usize>, coordinates: &[crate::E]| {
            let point: Vec<_> = [F128::ZERO; 3]
                .into_iter()
                .chain(coordinates.iter().copied().map(native))
                .collect();
            let mut row = m.rows.equality(&point);
            row.scale = scale;
            row.tables[0].fill(F128::ZERO);
            for op in group {
                row.tables[0][op] = native(operands.scales[op]);
            }
            row
        };
        let words = p.words();
        let slots = p.slots();
        let mut point = vec![crate::transcript::ZERO; usize::from(p.output_bits)];
        point[words..words + slots].copy_from_slice(&operands.slot[..slots]);
        let mut tuple = row_weight(6..8, &point);
        // The zero word point puts each slot's weight at word zero. Replace
        // that delta with the independent gamma coefficients and zero padding.
        for block in tuple.tables[1].chunks_exact_mut(1 << words) {
            let slot_weight = block[0];
            for (dst, &g) in block.iter_mut().zip(&operands.gamma) {
                *dst = slot_weight * native(g);
            }
        }
        for &v in &operands.slot[slots..] {
            tuple.scale *= F128::ONE + native(v);
        }
        Self {
            rows: vec![
                row_weight(0..3, &operands.native),
                row_weight(3..6, &operands.boolean),
                tuple,
            ],
            point: q.u.iter().chain(&q.z0).copied().map(native).collect(),
            suffix: native_point(&q.z),
        }
    }
}

/// The component factor is the MLE of the Boolean product of two eq tables.
pub(super) fn column_weight(axis: &Axis, point: &[F128], z: &[F128]) -> Weight {
    let mut w = axis.equality(point);
    let offset = point.len() - z.len();
    let mut start = 0;
    for (bits, table) in axis.widths().zip(&mut w.tables) {
        let end = start + bits;
        if end > offset {
            let lo = start.saturating_sub(offset);
            let eq = eq_table_serial(&z[lo..end - offset]);
            let shift = offset.saturating_sub(start);
            for (i, v) in table.iter_mut().enumerate() {
                *v *= eq[i >> shift];
            }
        }
        start = end;
    }
    w
}
