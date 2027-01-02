//! A fold uses each matrix's live support and its own partition into blocks.
use super::super::Protocol;
use super::axis::{self, Axis};
use crate::protocol::{KeccakMatrix, Matrix, round_matrix::WIRE_BITS};

pub(in crate::protocol) struct FoldAxes {
    rows: Axis,
    columns: Axis,
    wires: Axis,
}
impl FoldAxes {
    pub(super) fn new(key: &Protocol) -> Self {
        let p = key.program();
        let (rows, columns) = key.matrix.support();
        let a = usize::from(p.output_bits);
        // Keep the independent gamma coefficients together in one block.
        let first = axis::widths(a).first().copied().unwrap_or(0).max(p.words());
        let mut widths = vec![3, first];
        widths.extend(axis::widths(a - first));
        Self {
            rows: Axis::new(rows.to_vec(), &widths),
            columns: Axis::new(
                columns.to_vec(),
                &axis::widths(1 + usize::from(p.input_bits) + p.z()),
            ),
            wires: Axis::new(KeccakMatrix.support().0.to_vec(), &[6, WIRE_BITS - 6]),
        }
    }
    pub(super) fn tensor<'a>(&'a self, key: &'a Protocol) -> FoldMap<'a> {
        FoldMap {
            op: key.matrix(),
            rows: &self.rows,
            columns: &self.columns,
        }
    }
    pub(super) fn keccak(&self) -> FoldMap<'_> {
        FoldMap {
            op: &KeccakMatrix,
            rows: &self.wires,
            columns: &self.wires,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct FoldMap<'a> {
    pub op: &'a dyn Matrix,
    pub rows: &'a Axis,
    pub columns: &'a Axis,
}
