//! A single quadratic sumcheck for all incoming claims. In the row rounds use
//! (A R_i) against L_i. At the common row point r, switch to the single
//! A^T eq_r against the sum of the updated column weights L_i(r) R_i.
mod axis;
mod matrix;
mod profile;
mod weights;
use self::{
    axis::{Product, Weight, WeightedVector},
    matrix::FoldMap,
    profile::measure,
    weights::Functional,
};
use super::*;
use crate::verifier::{
    FoldChild,
    round_matrix::{MATRIX_BITS, WIRE_BITS},
};
pub(in crate::verifier) use matrix::FoldAxes;
pub use profile::{FoldProfile, MatrixProfile};
use std::time::Duration;

struct MatrixProduct<'a, const PROFILE: bool> {
    times: &'a mut MatrixProfile,
    matrix: FoldMap<'a>,
    product: Product<'a>,
    columns: Option<Vec<Weight>>,
    padding: F128,
}
impl<'a, const PROFILE: bool> MatrixProduct<'a, PROFILE> {
    fn new(matrix: FoldMap<'a>, claims: Vec<Functional>, times: &'a mut MatrixProfile) -> Self {
        // Forward products are independent until the first sumcheck
        // challenge. Preserve transcript order when collecting their rows.
        let products = measure::<PROFILE, _>(&mut times.forward, || {
            parallel::map_collect(claims.len(), |i| {
                matrix.op.forward_eq(&claims[i].point, &claims[i].suffix)
            })
        });
        let (vectors, columns) = claims
            .into_iter()
            .zip(products)
            .map(|(f, values)| {
                (
                    WeightedVector {
                        values,
                        weights: f.rows,
                    },
                    weights::column_weight(matrix.columns, &f.point, &f.suffix),
                )
            })
            .unzip();
        let product =
            measure::<PROFILE, _>(&mut times.row_setup, || Product::new(matrix.rows, vectors));
        Self {
            matrix,
            times,
            product,
            columns: Some(columns),
            padding: F128::ONE,
        }
    }
    fn value(&self) -> F128 {
        self.product.vectors[0].value()
    }
    // A column weight vector is pending until the last row challenge.
    fn rounds(&mut self) -> (&mut Duration, &mut Product<'a>) {
        let elapsed = if self.columns.is_some() {
            &mut self.times.row_rounds
        } else {
            &mut self.times.column_rounds
        };
        (elapsed, &mut self.product)
    }
    fn message(&mut self) -> [F128; 3] {
        if self.product.done() {
            let v = &self.product.vectors[0];
            [
                self.padding * v.value() * v.weight(),
                F128::ZERO,
                F128::ZERO,
            ]
        } else {
            let (elapsed, product) = self.rounds();
            measure::<PROFILE, _>(elapsed, || product.message())
        }
    }
    fn bind(&mut self, r: F128) {
        if self.product.done() {
            self.padding *= F128::ONE + r;
            return;
        }
        let (elapsed, product) = self.rounds();
        measure::<PROFILE, _>(elapsed, || product.bind(r));
        if self.product.done()
            && let Some(mut weights) = self.columns.take()
        {
            for (w, row) in weights.iter_mut().zip(&self.product.vectors) {
                w.scale *= row.weight();
            }
            let values = measure::<PROFILE, _>(&mut self.times.transpose, || {
                self.matrix.op.backward_eq(&self.product.point)
            });
            measure::<PROFILE, _>(&mut self.times.column_setup, || {
                self.product = Product::new(
                    self.matrix.columns,
                    vec![WeightedVector { values, weights }],
                );
            });
        }
    }
}
fn sumcheck<const PROFILE: bool>(
    mut ps: ProverState,
    mut matrices: [MatrixProduct<'_, PROFILE>; 2],
    rounds: usize,
    timing: &mut Duration,
) -> Proof {
    for _ in 0..rounds {
        let mut poly = [F128::ZERO; 3];
        for m in &mut matrices {
            let p = m.message();
            poly[0] += p[0];
            poly[2] += p[2];
        }
        let r = measure::<PROFILE, _>(timing, || {
            ps.add_round_poly(&poly, false);
            ps.sample()
        });
        for m in &mut matrices {
            m.bind(r);
        }
    }
    for m in matrices {
        ps.add_scalar(m.value());
    }
    ps.into_proof()
}
impl Verifier {
    fn prepared_fold(&self) -> &FoldAxes {
        self.fold_axes.get_or_init(|| FoldAxes::new(self))
    }
    pub fn prove_child_fold(&self, children: &[FoldChild]) -> Result<Proof> {
        self.child_fold::<false>(children, &mut FoldProfile::default())
    }

    /// Run the same prover with wall clocks around the matrix operations
    /// and sumcheck stages. Ordinary proofs compile out the clock reads.
    pub fn profile_child_fold(&self, children: &[FoldChild]) -> Result<(Proof, FoldProfile)> {
        let mut profile = FoldProfile::default();
        let proof = self.child_fold::<true>(children, &mut profile)?;
        Ok((proof, profile))
    }

    fn child_fold<const PROFILE: bool>(
        &self,
        children: &[FoldChild],
        profile: &mut FoldProfile,
    ) -> Result<Proof> {
        let mut ps = ProverState::new(self.id.words(), self.node_fold_digest(children)?.words());
        let p = self.program();
        let prepared = self.prepared_fold();
        let t = prepared.tensor(self);
        let k = prepared.keccak();
        let mut tensor = Vec::new();
        let mut keccak = Vec::new();
        // Leaves all carry the same neutral opening. Keep the full ordered
        // transcript and combine only the coefficients of identical points.
        // This saves a matrix pass per repeated tensor opening.
        let first = &children[0].inherited;
        let mut shared = [F128::ZERO; 2];
        for child in children {
            let w = ps.sample_vec(child.arity());
            let old = &child.inherited;
            if old.tensor.point == first.tensor.point {
                shared[0] += w[0];
            } else {
                tensor.push(Functional::inherited(t, p, &old.tensor, w[0]));
            }
            tensor.push(Functional::fresh(t, p, &child.fresh.tensor, w[1]));
            if old.keccak_point == first.keccak_point {
                shared[1] += w[2];
            } else {
                keccak.push(Functional::point(k, &old.keccak_point, WIRE_BITS, w[2]));
            }
            for (q, &weight) in child.fresh.keccak.iter().zip(&w[3..]) {
                keccak.push(Functional::round(q, weight));
            }
        }
        tensor.push(Functional::inherited(t, p, &first.tensor, shared[0]));
        keccak.push(Functional::point(
            k,
            &first.keccak_point,
            WIRE_BITS,
            shared[1],
        ));
        Ok(sumcheck::<PROFILE>(
            ps,
            [
                MatrixProduct::new(t, tensor, &mut profile.tensor),
                MatrixProduct::new(k, keccak, &mut profile.keccak),
            ],
            p.tensor_dimension().max(MATRIX_BITS),
            &mut profile.transcript,
        ))
    }
}

#[cfg(test)]
mod tests;
