//! Dense challenge weights. Provers use native field arithmetic and tensor
//! expansion rather than reevaluating every equality polynomial from scratch.
use crate::E;

#[cfg(feature = "prover")]
type Work = primitives::field::F128;
#[cfg(not(feature = "prover"))]
type Work = E;

#[inline]
fn work(value: E) -> Work {
    #[cfg(feature = "prover")]
    {
        Work::new(value.c0, value.c1)
    }
    #[cfg(not(feature = "prover"))]
    {
        value
    }
}

#[inline]
fn scalar(value: Work) -> E {
    E::new(value.c0, value.c1)
}

#[inline]
pub(super) fn multiply(left: E, right: E) -> E {
    scalar(work(left) * work(right))
}

/// `scale * eq(point, address)` for addresses below `prefix`.
/// Callers check that the requested prefix fits the Boolean cube. High
/// coordinates beyond a short prefix still contribute their zero selectors.
pub(super) fn scaled_eq_prefix(point: &[E], prefix: usize, scale: E) -> Vec<E> {
    if prefix == 0 {
        return vec![];
    }
    let mut weights = Vec::with_capacity(prefix);
    weights.push(work(scale));
    for &coordinate in point {
        let r = work(coordinate);
        let old = weights.len();
        for i in 0..old {
            let high = weights[i] * r;
            weights[i] += high;
            if old + i < prefix {
                weights.push(high);
            }
        }
    }
    weights.into_iter().map(scalar).collect()
}
