//! A single quadratic sumcheck for all incoming claims. In the row rounds use
//! (A R_i) against L_i. At the common row point r, switch to the single
//! A^T eq_r against the sum of the updated column weights L_i(r) R_i.
mod axis;
mod matrix;
mod weights;
use self::{
    axis::{Product, Weight, WeightedVector},
    matrix::FoldMap,
    weights::Functional,
};
use super::*;
use crate::verifier::{
    FoldChild,
    round_matrix::{MATRIX_BITS, WIRE_BITS},
};
pub(in crate::verifier) use matrix::FoldAxes;

struct MatrixProduct<'a> {
    matrix: FoldMap<'a>,
    product: Product<'a>,
    columns: Option<Vec<Weight>>,
    padding: F128,
}
impl<'a> MatrixProduct<'a> {
    fn new(matrix: FoldMap<'a>, claims: Vec<Functional>) -> Self {
        // Forward products are independent until the first sumcheck
        // challenge. Preserve transcript order when collecting their rows.
        let products = parallel::map_collect(claims.len(), |i| {
            matrix
                .op
                .forward(&matrix.columns.restrict(&claims[i].column))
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
                    f.column,
                )
            })
            .unzip();
        Self {
            matrix,
            product: Product::new(matrix.rows, vectors),
            columns: Some(columns),
            padding: F128::ONE,
        }
    }
    fn value(&self) -> F128 {
        self.product.vectors[0].value()
    }
    fn message(&self) -> [F128; 3] {
        if self.product.done() {
            let v = &self.product.vectors[0];
            [
                self.padding * v.value() * v.weight(),
                F128::ZERO,
                F128::ZERO,
            ]
        } else {
            self.product.message()
        }
    }
    fn bind(&mut self, r: F128) {
        if self.product.done() {
            self.padding *= F128::ONE + r;
            return;
        }
        self.product.bind(r);
        if self.product.done()
            && let Some(mut weights) = self.columns.take()
        {
            for (w, row) in weights.iter_mut().zip(&self.product.vectors) {
                w.scale *= row.weight();
            }
            let rows = self.matrix.rows;
            let common = rows.restrict(&rows.equality(&self.product.point));
            let values = self.matrix.op.backward(&common);
            self.product = Product::new(
                self.matrix.columns,
                vec![WeightedVector { values, weights }],
            );
        }
    }
}
fn sumcheck(mut ps: ProverState, mut matrices: Vec<MatrixProduct<'_>>, rounds: usize) -> Proof {
    for _ in 0..rounds {
        let mut poly = [F128::ZERO; 3];
        for m in &matrices {
            let p = m.message();
            poly[0] += p[0];
            poly[2] += p[2];
        }
        ps.add_round_poly(&poly, false);
        let r = ps.sample();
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
                keccak.push(Functional::round(k, q, weight));
            }
        }
        tensor.push(Functional::inherited(t, p, &first.tensor, shared[0]));
        keccak.push(Functional::point(
            k,
            &first.keccak_point,
            WIRE_BITS,
            shared[1],
        ));
        Ok(sumcheck(
            ps,
            vec![MatrixProduct::new(t, tensor), MatrixProduct::new(k, keccak)],
            p.tensor_dimension().max(MATRIX_BITS),
        ))
    }
}

#[cfg(test)]
mod tests;
