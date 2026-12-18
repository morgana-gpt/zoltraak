//! Sparse canonical-row quadratic sumcheck state. Visit coordinates bind
//! before row/component coordinates, using one globally folded row witness.
use super::fused_coefficients::Dimensions;
use crate::{Error, ErrorPath, ErrorType, Result};
use primitives::{field::F128, multilinear::poly_eval};
use std::collections::{BTreeMap, BTreeSet};
fn invalid(s: &'static str) -> Error {
    Error::new(ErrorPath::Statement, ErrorType::MustNotHappen, s)
}
#[derive(Clone, Debug)]
pub struct PrefixRow {
    pub component: u32,
    pub row: u32,
    pub weights: Vec<F128>,
    pub values: Vec<F128>,
}
#[derive(Clone, Copy, Debug)]
pub struct ScalarRow {
    pub component: u32,
    pub row: u32,
    pub weight: F128,
    pub value: F128,
}
pub struct SparseQuadratic {
    dimensions: Dimensions,
    axis: usize,
    claim: F128,
    prefix_rows: Vec<PrefixRow>,
    scalar_rows: Option<Vec<ScalarRow>>,
}
type ScalarPair = ([F128; 2], [F128; 2]);
impl SparseQuadratic {
    pub fn new(dimensions: Dimensions, mut rows: Vec<PrefixRow>, claim: F128) -> Result<Self> {
        if dimensions.visit_bits > 32 || dimensions.row_bits > 32 || dimensions.component_bits > 32
        {
            return Err(invalid("sparse canonical axes exceed u32 addresses"));
        }
        let mut addresses = BTreeSet::new();
        for row in &mut rows {
            if row.weights.len() != row.values.len()
                || row.weights.len() as u64 > 1u64 << dimensions.visit_bits
                || u64::from(row.component) >= 1u64 << dimensions.component_bits
                || u64::from(row.row) >= 1u64 << dimensions.row_bits
                || !addresses.insert((row.component, row.row))
            {
                return Err(invalid(
                    "sparse canonical row is duplicate or dimensionally invalid",
                ));
            }
            if row.weights.len() % 2 != 0 {
                row.weights.reserve_exact(1);
                row.values.reserve_exact(1);
            }
        }
        let mut out = Self {
            dimensions,
            axis: 0,
            claim,
            prefix_rows: rows,
            scalar_rows: None,
        };
        if dimensions.visit_bits == 0 {
            out.finish_visits();
        }
        Ok(out)
    }
    pub fn rounds(&self) -> usize {
        self.dimensions.coordinates() - self.axis
    }
    pub fn axis(&self) -> usize {
        self.axis
    }
    pub fn claim(&self) -> F128 {
        self.claim
    }
    pub fn prefix_rows(&self) -> Option<&[PrefixRow]> {
        self.scalar_rows.is_none().then_some(&self.prefix_rows)
    }
    pub fn scalar_rows(&self) -> Option<&[ScalarRow]> {
        self.scalar_rows.as_deref()
    }
    pub fn capacity_bytes(&self) -> usize {
        self.prefix_rows
            .iter()
            .map(|r| (r.weights.capacity() + r.values.capacity()) * 16)
            .sum::<usize>()
            + self
                .scalar_rows
                .as_ref()
                .map_or(0, |rows| rows.capacity() * std::mem::size_of::<ScalarRow>())
    }
    fn finish_visits(&mut self) {
        self.scalar_rows = Some(
            std::mem::take(&mut self.prefix_rows)
                .into_iter()
                .map(|row| ScalarRow {
                    component: row.component,
                    row: row.row,
                    weight: row.weights.first().copied().unwrap_or(F128::ZERO),
                    value: row.values.first().copied().unwrap_or(F128::ZERO),
                })
                .collect(),
        );
    }
    fn scalar_pairs(&self) -> BTreeMap<(u32, u32), ScalarPair> {
        let row_axis = self.axis
            < usize::from(self.dimensions.visit_bits) + usize::from(self.dimensions.row_bits);
        let mut pairs = BTreeMap::new();
        for row in self.scalar_rows.as_ref().unwrap() {
            let (address, child) = if row_axis {
                ((row.component, row.row >> 1), (row.row & 1) as usize)
            } else {
                ((row.component >> 1, row.row), (row.component & 1) as usize)
            };
            let pair = pairs
                .entry(address)
                .or_insert(([F128::ZERO; 2], [F128::ZERO; 2]));
            pair.0[child] += row.weight;
            pair.1[child] += row.value;
        }
        pairs
    }
    /// Full degree-two response, including the generally nonzero running claim.
    /// The wire serializer may omit the reconstructible linear coefficient.
    pub fn message(&mut self) -> Result<[F128; 3]> {
        if self.rounds() == 0 {
            return Err(invalid("canonical sumcheck has no remaining axis"));
        }
        let (constant, quadratic) = if self.axis < usize::from(self.dimensions.visit_bits) {
            parallel::chunks_mut(&mut self.prefix_rows, 1, |_, chunk| {
                let row = &mut chunk[0];
                if row.weights.len() % 2 != 0 {
                    row.weights.push(F128::ZERO);
                    row.values.push(F128::ZERO);
                }
            });
            let result = parallel::map_reduce(
                self.prefix_rows.len(),
                || [F128::ZERO; 2],
                |index| {
                    let row = &self.prefix_rows[index];
                    if row.weights.is_empty() {
                        return [F128::ZERO; 2];
                    }
                    let poly = crate::kernels::sumcheck::product_round(&row.weights, &row.values);
                    [poly[0], poly[2]]
                },
                |a, b| [a[0] + b[0], a[1] + b[1]],
            );
            (result[0], result[1])
        } else {
            self.scalar_pairs().into_values().fold(
                (F128::ZERO, F128::ZERO),
                |(constant, quadratic), (a, b)| {
                    (
                        constant + a[0] * b[0],
                        quadratic + (a[0] + a[1]) * (b[0] + b[1]),
                    )
                },
            )
        };
        Ok([constant, self.claim + quadratic, quadratic])
    }
    pub fn bind(&mut self, challenge: F128, polynomial: [F128; 3]) -> Result<()> {
        if self.rounds() == 0 {
            return Err(invalid("canonical bind exceeds its axes"));
        }
        if self.axis < usize::from(self.dimensions.visit_bits) {
            parallel::chunks_mut(&mut self.prefix_rows, 1, |_, chunk| {
                let row = &mut chunk[0];
                fold(&mut row.weights, challenge);
                fold(&mut row.values, challenge);
            });
        } else {
            self.scalar_rows = Some(
                self.scalar_pairs()
                    .into_iter()
                    .map(|((component, row), (a, b))| ScalarRow {
                        component,
                        row,
                        weight: a[0] + challenge * (a[0] + a[1]),
                        value: b[0] + challenge * (b[0] + b[1]),
                    })
                    .collect(),
            );
        }
        self.claim = poly_eval(&polynomial, challenge);
        self.axis += 1;
        if self.axis == usize::from(self.dimensions.visit_bits) && self.scalar_rows.is_none() {
            self.finish_visits();
        }
        Ok(())
    }
    pub fn terminal(&self) -> Result<(F128, F128)> {
        if self.rounds() != 0 {
            return Err(invalid("canonical terminal requested before all axes"));
        }
        let rows = self.scalar_rows.as_ref().unwrap();
        if rows.len() > 1 {
            return Err(invalid("canonical terminal has multiple addresses"));
        }
        Ok(rows
            .first()
            .map_or((F128::ZERO, F128::ZERO), |r| (r.weight, r.value)))
    }
}
fn fold(values: &mut Vec<F128>, challenge: F128) {
    let next = values.len().div_ceil(2);
    for i in 0..next {
        let a = values[2 * i];
        let b = values.get(2 * i + 1).copied().unwrap_or(F128::ZERO);
        values[i] = a + challenge * (a + b);
    }
    values.truncate(next);
}
