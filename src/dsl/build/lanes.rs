//! Fixed-width records for component calls. Field order is the wire order.
use super::{AffineU, AffineUN, Builder, Config, affine::Handles, helpers, primitives};

/// Derive on named structs of fixed-width lanes, arrays and nested records.
/// A single declaration describes both the call signature and its packing.
///
/// ```compile_fail
/// use rcs::dsl::build::{AffineUN, Lanes};
/// #[derive(Lanes)]
/// struct MissingWidth { length: AffineUN }
/// ```
pub trait Lanes: Handles {
    /// Number of arguments in the flattened call signature.
    const COUNT: usize;
    /// Exact width of a tightly packed record, in bits.
    const BITS: usize;
    /// Length of the executor input buffer in u64 words. Each lane starts
    /// on its own word boundary, including fields of nested records.
    const INPUT_WORDS: usize;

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

// A call with no payload still has its call or reply ticket.
impl Handles for () {
    fn flatten(self, _: &mut Vec<AffineUN>) {}
    fn take(_: &mut std::vec::IntoIter<AffineUN>) -> Self {}
}

impl Lanes for () {
    const COUNT: usize = 0;
    const BITS: usize = 0;
    const INPUT_WORDS: usize = 0;
    fn append_widths(_: &mut Vec<usize>) {}
}

impl<const N: usize> Lanes for AffineU<N> {
    const COUNT: usize = 1;
    const BITS: usize = N;
    const INPUT_WORDS: usize = N.div_ceil(64);

    fn append_widths(out: &mut Vec<usize>) {
        out.push(N);
    }
}

impl<T: Lanes, const N: usize> Lanes for [T; N] {
    const COUNT: usize = T::COUNT * N;
    const BITS: usize = T::BITS * N;
    const INPUT_WORDS: usize = T::INPUT_WORDS * N;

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

    /// Materialize a record of executor-only inputs in W, starting at
    /// private lane `start`. Like `to_wtns`, this does not authenticate
    /// the inputs. Constrain them in the component that consumes them.
    /// Bind optional fields only on paths that use them.
    pub fn bind_private_inputs<T: Lanes>(&mut self, start: usize) -> T {
        let end = start.checked_add(T::COUNT).expect("input index overflow");
        assert!(
            end <= self.private_inputs().len(),
            "record exceeds private inputs"
        );
        let lanes = (start..end)
            .map(|i| self.to_wtns(self.unconstr_input(i)))
            .collect::<Vec<_>>();
        T::from_lanes(lanes)
    }

    /// Pack a record into a single lane, first field low. Unused high bits
    /// are zero. The record must fit without truncation.
    pub fn pack_lanes<const N: usize>(&mut self, record: impl Lanes) -> AffineU<N> {
        let word = helpers::join_words(self, &record.into_lanes());
        assert!(word.bits() <= N, "record exceeds packed width");
        if word.bits() == N {
            self.typed(word)
        } else {
            let padded = self.apply(primitives::zero_ext_high, (word, N));
            self.typed(padded)
        }
    }

    /// Decode a low-first record and constrain any unused high bits to
    /// zero. Exactly sized records require only affine splits.
    pub fn unpack_lanes<T: Lanes>(&mut self, word: impl Into<AffineUN>) -> T {
        let mut rest = word.into();
        let widths = T::widths();
        let (&last, prefix) = widths.split_last().expect("cannot unpack an empty record");
        assert!(T::BITS <= rest.bits(), "record exceeds packed width");
        let mut lanes = Vec::with_capacity(T::COUNT);
        for &bits in prefix {
            let (field, high) = self.apply(primitives::split, (rest, bits));
            lanes.push(field);
            rest = high;
        }
        lanes.push(helpers::checked_narrow(self, rest, last));
        T::from_lanes(lanes)
    }
}
