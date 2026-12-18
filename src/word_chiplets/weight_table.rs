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

fn valid_range(bits: usize, start: usize, length: usize) -> Option<()> {
    let end = start.checked_add(length)?;
    if bits > usize::BITS as usize || (bits < usize::BITS as usize && end > 1usize << bits) {
        return None;
    }
    Some(())
}

/// Exact scaled equality coefficients on [start,start+length). No preceding
/// prefix is allocated. Invalid/overflowing ranges or allocations return None.
pub(super) fn scaled_eq_range(
    point: &[E],
    start: usize,
    length: usize,
    scale: E,
) -> Option<Vec<E>> {
    valid_range(point.len(), start, length)?;
    let mut output = Vec::new();
    output.try_reserve_exact(length).ok()?;
    output.resize(length, E::ZERO);
    scaled_eq_range_into(point, start, &mut output, scale)?;
    Some(output)
}

/// Write an exact equality interval into reusable scratch, in O(length+bits)
/// field work and O(bits) call stack. All validation precedes any write.
pub(super) fn scaled_eq_range_into(
    point: &[E],
    start: usize,
    output: &mut [E],
    scale: E,
) -> Option<()> {
    valid_range(point.len(), start, output.len())?;
    fn fill(point: &[E], start: usize, output: &mut [E], scale: Work) {
        if output.is_empty() {
            return;
        }
        let Some((&coordinate, lower)) = point.split_last() else {
            output[0] = scalar(scale);
            return;
        };
        let half = 1usize << lower.len();
        let high = scale * work(coordinate);
        if start >= half {
            fill(lower, start - half, output, high);
        } else {
            let low_len = output.len().min(half - start);
            let (low_output, high_output) = output.split_at_mut(low_len);
            fill(lower, start, low_output, scale + high);
            fill(lower, 0, high_output, high);
        }
    }
    fill(point, start, output, work(scale));
    Some(())
}

/// Exact sum of scaled equality coefficients on an interval. Complete
/// subcubes have equality mass one even at arbitrary E-valued coordinates,
/// so only the two boundary paths are traversed: O(point_bits) field work.
pub(super) fn scaled_eq_range_sum(point: &[E], start: usize, length: usize, scale: E) -> Option<E> {
    valid_range(point.len(), start, length)?;
    fn mass(point: &[E], start: usize, length: usize, scale: Work) -> Work {
        if length == 0 {
            return Work::ZERO;
        }
        if point.len() < usize::BITS as usize && start == 0 && length == 1usize << point.len() {
            return scale;
        }
        let (&coordinate, lower) = point
            .split_last()
            .expect("nonempty proper equality interval");
        let half = 1usize << lower.len();
        let high = scale * work(coordinate);
        if start >= half {
            mass(lower, start - half, length, high)
        } else {
            let low_len = length.min(half - start);
            mass(lower, start, low_len, scale + high) + mass(lower, 0, length - low_len, high)
        }
    }
    Some(scalar(mass(point, start, length, work(scale))))
}

/// Exact MLE of `values`, with zero coefficients outside its live prefix.
/// Coordinates are ordered from the least significant address bit upward.
/// This intentionally linear-time verifier helper creates no equality table.
pub(super) fn evaluate_dense(values: &[E], point: &[E]) -> Option<E> {
    let address_bits = usize::BITS as usize;
    if point.len() > address_bits
        || (point.len() < address_bits && values.len() > 1usize << point.len())
    {
        return None;
    }
    fn extend(values: &[E], point: &[E]) -> Work {
        if values.is_empty() {
            return Work::ZERO;
        }
        let Some((&coordinate, lower)) = point.split_last() else {
            return work(values[0]);
        };
        // The outer dimension check makes this shift representable, including
        // a full usize::BITS-dimensional cube with a shorter live prefix.
        let half = 1usize << lower.len();
        let low = extend(&values[..values.len().min(half)], lower);
        let high = if values.len() > half {
            extend(&values[half..], lower)
        } else {
            Work::ZERO
        };
        low + (low + high) * work(coordinate)
    }
    Some(scalar(extend(values, point)))
}
