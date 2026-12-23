//! Folding uses the key's live support for contraction. The program matrix
//! owns both directions of the linear map. Keccak has a fixed protocol map.
use super::super::{F128, Verifier};
use super::axis::{self, Axis};
use crate::verifier::{Matrix, keccak::BITS, round_matrix::WIRE_BITS};

pub(in crate::verifier) struct FoldAxes {
    rows: Axis,
    columns: Axis,
    pub(super) wires: Axis,
}
impl FoldAxes {
    pub(super) fn new(key: &Verifier) -> Self {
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
            wires: Axis::new((0..BITS as u128).collect(), &[6, WIRE_BITS - 6]),
        }
    }
    pub(super) fn tensor<'a>(&'a self, key: &'a Verifier) -> FoldMap<'a> {
        FoldMap::Tensor(key.matrix.as_ref(), self)
    }
}

#[derive(Clone, Copy)]
pub(super) enum FoldMap<'a> {
    Tensor(&'a dyn Matrix, &'a FoldAxes),
    Keccak(&'a Axis),
}
impl<'a> FoldMap<'a> {
    pub fn rows(self) -> &'a Axis {
        match self {
            Self::Tensor(_, a) => &a.rows,
            Self::Keccak(r) => r,
        }
    }
    pub fn columns(self) -> &'a Axis {
        match self {
            Self::Tensor(_, a) => &a.columns,
            Self::Keccak(a) => a,
        }
    }
    pub fn apply(self, v: &[F128]) -> Vec<F128> {
        match self {
            Self::Tensor(m, _) => m.forward(v),
            Self::Keccak(_) => {
                let mut out = vec![F128::ZERO; BITS];
                keccak256::positions::linear(v, &mut out, |a, b| a + b);
                out
            }
        }
    }
    pub fn transpose(self, v: &[F128]) -> Vec<F128> {
        match self {
            Self::Tensor(m, _) => m.backward(v),
            Self::Keccak(_) => leanvm_verifier::keccak::linear_transpose(v),
        }
    }
}
