//! Exact public matrix evaluation with point-local equality caches.
//! Column storage depends on referenced indices, never declared word width.
use crate::{
    E,
    word_chiplets::{tiling::ComponentImages, weight_table},
};
use std::collections::{BTreeMap, BTreeSet};

fn mul(a: E, b: E) -> E {
    weight_table::multiply(a, b)
}

struct SparseEquality<'point> {
    point: &'point [E],
    values: BTreeMap<usize, E>,
}
impl<'point> SparseEquality<'point> {
    fn new(point: &'point [E]) -> Self {
        Self {
            point,
            values: BTreeMap::new(),
        }
    }
    fn at(&mut self, index: usize) -> E {
        *self.values.entry(index).or_insert_with(|| {
            self.point
                .iter()
                .enumerate()
                .fold(E::ONE, |product, (bit, &r)| {
                    mul(product, if index >> bit & 1 == 0 { E::ONE + r } else { r })
                })
        })
    }
}

/// Bound to one image point and shared across its affine and matrix checks.
pub(super) struct ImageWeights {
    components: Vec<E>,
    rows: Vec<E>,
}
impl ImageWeights {
    pub(super) fn new(row: &[E], component: &[E], components: &[ComponentImages]) -> Self {
        // Actual public rows already occupy this space. In contrast, a huge
        // declared column width may have only a handful of referenced indices.
        let row_count = components
            .iter()
            .map(|c| c.matrix.rows.len())
            .max()
            .unwrap_or(0);
        Self {
            components: weight_table::scaled_eq_prefix(component, components.len(), E::ONE),
            rows: weight_table::scaled_eq_prefix(row, row_count, E::ONE),
        }
    }
    pub(super) fn affine_at(
        &self,
        components: &[ComponentImages],
        used: &[BTreeSet<usize>],
        live: impl Iterator<Item = (usize, E)>,
    ) -> E {
        let mut out = E::ZERO;
        for (component, prefix_mass) in live {
            let component_scale = mul(self.components[component], prefix_mass);
            for &row in &used[component] {
                let constant = components[component].matrix.rows[row].constant;
                if constant != 0 {
                    out += mul(mul(component_scale, self.rows[row]), E::new(constant, 0));
                }
            }
        }
        out
    }
    pub(super) fn matrix_at(
        &self,
        components: &[ComponentImages],
        used: &[BTreeSet<usize>],
        column: &[E],
        input_component: &[E],
    ) -> E {
        let inputs = weight_table::scaled_eq_prefix(input_component, components.len(), E::ONE);
        let mut columns = SparseEquality::new(column);
        let mut out = E::ZERO;
        // The matrix polynomial includes every used public row, including
        // components with no visits. Only the affine live-prefix can vanish.
        for (component, rows) in used.iter().enumerate() {
            let component_scale = mul(self.components[component], inputs[component]);
            for &row in rows {
                let entries = &components[component].matrix.rows[row].terms;
                if entries.is_empty() {
                    continue;
                }
                let mut value = E::ZERO;
                for entry in entries {
                    value += mul(
                        columns.at(entry.column as usize),
                        E::new(entry.coefficient, 0),
                    );
                }
                out += mul(mul(component_scale, self.rows[row]), value);
            }
        }
        out
    }
}
