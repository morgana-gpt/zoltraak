//! Fixed-width records for component calls. Field order is the wire order.
use super::{AffineU, AffineUN, Builder, Config, affine::Handles};

/// Derive on named structs of fixed-width lanes, arrays and nested records.
/// A single declaration describes both the call signature and its packing.
///
/// ```compile_fail
/// use rcs::dsl::build::{AffineUN, Lanes};
/// #[derive(Lanes)]
/// struct MissingWidth { length: AffineUN }
/// ```
pub trait Lanes: Handles {
    const COUNT: usize;

    #[doc(hidden)]
    fn append_widths(out: &mut Vec<usize>);

    /// The bit widths in declaration order, suitable for `wtns_inputs`.
    fn widths() -> Vec<usize> {
        let mut out = Vec::with_capacity(Self::COUNT);
        Self::append_widths(&mut out);
        out
    }

    /// Flatten without padding or changing the underlying expressions.
    fn into_lanes(self) -> Vec<AffineUN> {
        let mut out = Vec::with_capacity(Self::COUNT);
        self.flatten(&mut out);
        out
    }

    /// Check the arity and field widths of a complete record.
    fn from_lanes(lanes: impl Into<Vec<AffineUN>>) -> Self {
        let lanes = lanes.into();
        assert_eq!(lanes.len(), Self::COUNT, "wrong record arity");
        Self::take(&mut lanes.into_iter())
    }
}

impl<const N: usize> Lanes for AffineU<N> {
    const COUNT: usize = 1;

    fn append_widths(out: &mut Vec<usize>) {
        out.push(N);
    }
}

impl<T: Lanes, const N: usize> Lanes for [T; N] {
    const COUNT: usize = T::COUNT * N;

    fn append_widths(out: &mut Vec<usize>) {
        for _ in 0..N {
            T::append_widths(out);
        }
    }
}

impl<C: Config> Builder<'_, C> {
    /// Decode consecutive authenticated call arguments. The offset is in
    /// lanes. Executor-only inputs are never part of this slice.
    pub fn input_lanes<T: Lanes>(&self, start: usize) -> T {
        let end = start.checked_add(T::COUNT).expect("input index overflow");
        assert!(end <= self.wtns_arity(), "record exceeds call arguments");
        T::from_lanes((start..end).map(|i| self.wtns_input(i)).collect::<Vec<_>>())
    }
}
