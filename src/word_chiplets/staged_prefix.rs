//! Zero-extended prefix tables for the staged quadratic reductions.
//! A one-element prefix continues to pair with zero on every higher axis.
#[cfg(feature = "prover")]
use primitives::field::{F64, F128, F128Unreduced};

#[cfg(feature = "prover")]
pub(super) enum Values {
    Words(Vec<u64>),
    Field(Vec<F128>),
}
#[cfg(feature = "prover")]
pub(super) struct Pair {
    pub weights: Vec<F128>,
    pub values: Values,
}
#[cfg(feature = "prover")]
impl Pair {
    pub fn field(weights: Vec<F128>, values: Vec<F128>) -> Self {
        assert_eq!(weights.len(), values.len());
        Self {
            weights,
            values: Values::Field(values),
        }
    }
    pub fn words(weights: Vec<F128>, values: Vec<u64>) -> Self {
        assert_eq!(weights.len(), values.len());
        Self {
            weights,
            values: Values::Words(values),
        }
    }
    pub fn capacity_bytes(&self) -> usize {
        self.weights.capacity() * 16
            + match &self.values {
                Values::Words(v) => v.capacity() * 8,
                Values::Field(v) => v.capacity() * 16,
            }
    }
    pub fn terminal(&self) -> (F128, F128) {
        let a = self.weights.first().copied().unwrap_or(F128::ZERO);
        let b = match &self.values {
            Values::Words(v) => F128::from(F64(v.first().copied().unwrap_or(0))),
            Values::Field(v) => v.first().copied().unwrap_or(F128::ZERO),
        };
        (a, b)
    }
    pub fn round(&mut self) -> [F128; 3] {
        if self.weights.is_empty() {
            return [F128::ZERO; 3];
        }
        if self.weights.len() % 2 != 0 {
            self.weights.push(F128::ZERO);
            match &mut self.values {
                Values::Words(v) => v.push(0),
                Values::Field(v) => v.push(F128::ZERO),
            }
        }
        let n = self.weights.len();
        match &self.values {
            Values::Field(v) => parallel::map_reduce(
                n.div_ceil(4096),
                || [F128::ZERO; 3],
                |chunk| {
                    let start = chunk * 4096;
                    let end = n.min(start + 4096);
                    crate::kernels::sumcheck::product_round(
                        &self.weights[start..end],
                        &v[start..end],
                    )
                },
                |a, b| std::array::from_fn(|i| a[i] + b[i]),
            ),
            Values::Words(v) => {
                let sums = parallel::fold_reduce(
                    n / 2,
                    || [F128Unreduced::ZERO; 2],
                    |acc, i| {
                        let a = self.weights[2 * i];
                        let da = a + self.weights[2 * i + 1];
                        acc[0] ^= a.mul_base_unreduced(F64(v[2 * i]));
                        acc[1] ^= da.mul_base_unreduced(F64(v[2 * i] ^ v[2 * i + 1]));
                    },
                    |a, b| [a[0] ^ b[0], a[1] ^ b[1]],
                );
                [sums[0].reduce(), F128::ZERO, sums[1].reduce()]
            }
        }
    }
    pub fn bind(&mut self, r: F128) {
        if self.weights.is_empty() {
            return;
        }
        fold(&mut self.weights, r);
        match &mut self.values {
            Values::Field(v) => fold(v, r),
            Values::Words(v) => {
                let next = parallel::map_collect(v.len() / 2, |i| {
                    F128::from(F64(v[2 * i])) + r.mul_base(F64(v[2 * i] ^ v[2 * i + 1]))
                });
                self.values = Values::Field(next);
            }
        }
    }
}
#[cfg(feature = "prover")]
fn fold(v: &mut Vec<F128>, r: F128) {
    let length = v.len();
    let width = 4096.min(length);
    parallel::chunks_mut(v, width, |_, chunk| {
        for i in 0..chunk.len() / 2 {
            chunk[i] = chunk[2 * i] + r * (chunk[2 * i] + chunk[2 * i + 1]);
        }
    });
    for start in (width..length).step_by(width) {
        let end = length.min(start + width);
        v.copy_within(start..start + (end - start) / 2, start / 2);
    }
    v.truncate(length / 2);
}
#[cfg(feature = "prover")]
pub(super) fn prove(
    pairs: &mut [Pair],
    bits: usize,
    ps: &mut primitives::transcript::ProverState,
) -> Vec<crate::E> {
    let mut point = Vec::with_capacity(bits);
    for _ in 0..bits {
        let poly = tracing::info_span!("Staged prefix quadratic response").in_scope(|| {
            let mut poly = [F128::ZERO; 3];
            for pair in pairs.iter_mut() {
                let p = pair.round();
                for i in 0..3 {
                    poly[i] += p[i];
                }
            }
            poly
        });
        ps.add_round_poly(&poly, false);
        let r = ps.sample();
        point.push(crate::E::new(r.c0, r.c1));
        tracing::info_span!("Staged prefix quadratic bind").in_scope(|| {
            for pair in pairs.iter_mut() {
                pair.bind(r)
            }
        });
    }
    point
}
