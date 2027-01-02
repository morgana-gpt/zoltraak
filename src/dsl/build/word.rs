//! Optional Rust width checking and build-time communication normalization.
use super::*;

mod ops;

/// A width-checked affine handle. Construction checks the width during DSL build.
///
/// ```compile_fail
/// use rcs::dsl::build::AffineU;
/// fn expects_word(_: AffineU<64>) {}
/// fn wrong_width(x: AffineU<16>) { expects_word(x); }
/// ```
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AffineU<const BITS: usize>(AffineUN);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WidthMismatch {
    pub expected: usize,
    pub actual: usize,
}
impl std::fmt::Display for WidthMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "expected {} bits, got {}", self.expected, self.actual)
    }
}
impl std::error::Error for WidthMismatch {}
impl<const BITS: usize> TryFrom<AffineUN> for AffineU<BITS> {
    type Error = WidthMismatch;
    fn try_from(value: AffineUN) -> Result<Self, Self::Error> {
        if value.bits() != BITS {
            return Err(WidthMismatch {
                expected: BITS,
                actual: value.bits(),
            });
        }
        Ok(Self(value))
    }
}
impl<const BITS: usize> AffineU<BITS> {
    pub const fn bits(self) -> usize {
        BITS
    }
    pub fn untyped(self) -> AffineUN {
        self.0
    }
}
impl<const BITS: usize> From<AffineU<BITS>> for AffineUN {
    fn from(value: AffineU<BITS>) -> Self {
        value.0
    }
}
impl<const BITS: usize> From<AffineU<BITS>> for Val {
    fn from(value: AffineU<BITS>) -> Self {
        value.0.into()
    }
}
impl<const BITS: usize> affine::Handles for AffineU<BITS> {
    fn flatten(self, dst: &mut Vec<AffineUN>) {
        dst.push(self.0);
    }
    fn take(src: &mut std::vec::IntoIter<AffineUN>) -> Self {
        Self::try_from(src.next().unwrap()).expect("typed affine helper output width")
    }
}

// Generic const items keep the associated-constant projection inside this crate;
// callers need no generic_const_exprs feature or duplicate word-width parameter.
pub const WORD_BITS<C: Config>: usize = C::WORD_BITS;
pub type AffineWord<C> = AffineU<{ std::gca!(WORD_BITS::<C>) }>;
/// Automatically selected native representation of the configured word width.
#[doc(hidden)]
pub trait WordStorage: Config {
    type Native: Copy;
}
impl<C: Config> WordStorage for C
where
    uint::Width<{ std::gca!(WORD_BITS::<C>) }>: uint::Storage,
{
    type Native = <uint::Width<{ std::gca!(WORD_BITS::<C>) }> as uint::Storage>::Repr;
}
pub type WordValue<C> = <C as WordStorage>::Native;

impl<C: Config> Builder<'_, C> {
    pub fn typed<const BITS: usize>(&self, value: AffineUN) -> AffineU<BITS> {
        self.validate(value);
        value.try_into().expect("affine width mismatch")
    }

    /// Split each input independently into low-first communication words.
    /// The last word of each input is zero-extended; distinct inputs are not
    /// implicitly packed together. This creates affine expressions, not advice.
    pub fn normalize_words(&mut self, values: &[AffineUN]) -> Vec<AffineWord<C>> {
        let width = C::WORD_BITS;
        assert!(
            (1..=uint::MAX_BITS).contains(&width),
            "invalid communication word width"
        );
        let mut words = Vec::new();
        for &value in values {
            self.validate(value);
            if value.bits == width {
                words.push(self.typed(value));
                continue;
            }
            for start in (0..value.bits).step_by(width) {
                let len = (value.bits - start).min(width);
                let source = self.data.ir.exprs[value.id]
                    .as_ref()
                    .expect("expected an affine source");
                let mut constant = vec![0; width.div_ceil(64)];
                wiring::chunks(start, 0, len, |src, dst, mask| {
                    let v = source.constant.get(src / 64).copied().unwrap_or(0);
                    constant[dst / 64] ^= ((v >> (src % 64)) & mask) << (dst % 64);
                });
                let terms = source
                    .terms
                    .iter()
                    .filter_map(|term| {
                        let lo = start.max(term.dst_offset);
                        let hi = (start + len).min(term.dst_offset + term.length);
                        (lo < hi).then(|| AffineTerm {
                            source: term.source,
                            src_offset: term.src_offset + lo - term.dst_offset,
                            dst_offset: lo - start,
                            length: hi - lo,
                        })
                    })
                    .collect();
                let normalized = self.push(width, |_| Expression {
                    bits: width,
                    constant,
                    terms,
                });
                words.push(self.typed(normalized));
            }
        }
        words
    }
}

/// Build-only frontend: typed words pass through; untyped inputs are normalized.
/// Only explicit advice arguments and outputs affect WG1 execution.
///
/// ```compile_fail
/// use rcs::dsl::build::{AffineU, Builder, Config, WordInputs};
/// struct Cfg;
/// impl Config for Cfg {
///     type Metadata = ();
///     const WORD_BITS: usize = 32;
///     const COMPONENT_ID_BITS: usize = 64;
///     const FIELD_BITS: usize = 128;
/// }
/// fn wrong_width(b: &mut Builder<Cfg>, data: &[AffineU<64>]) {
///     data.into_words(b);
/// }
/// ```
pub trait WordInputs<C: Config> {
    fn into_words(self, builder: &mut Builder<C>) -> Vec<AffineWord<C>>;
}
impl<C: Config> WordInputs<C> for &[AffineUN] {
    fn into_words(self, builder: &mut Builder<C>) -> Vec<AffineWord<C>> {
        builder.normalize_words(self)
    }
}
impl<C: Config, const N: usize> WordInputs<C> for &[AffineUN; N] {
    fn into_words(self, builder: &mut Builder<C>) -> Vec<AffineWord<C>> {
        builder.normalize_words(self)
    }
}
impl<C: Config> WordInputs<C> for &[AffineWord<C>] {
    fn into_words(self, _: &mut Builder<C>) -> Vec<AffineWord<C>> {
        self.to_vec()
    }
}
impl<C: Config, const N: usize> WordInputs<C> for &[AffineWord<C>; N] {
    fn into_words(self, _: &mut Builder<C>) -> Vec<AffineWord<C>> {
        self.to_vec()
    }
}
impl<C: Config> WordInputs<C> for Vec<AffineWord<C>> {
    fn into_words(self, _: &mut Builder<C>) -> Vec<AffineWord<C>> {
        self
    }
}

impl<C: Config, const N: usize> WordInputs<C> for [AffineUN; N] {
    fn into_words(self, builder: &mut Builder<C>) -> Vec<AffineWord<C>> {
        builder.normalize_words(&self)
    }
}
impl<C: Config, const N: usize> WordInputs<C> for [AffineWord<C>; N] {
    fn into_words(self, _: &mut Builder<C>) -> Vec<AffineWord<C>> {
        self.into()
    }
}
impl<C: Config> WordInputs<C> for &Vec<AffineWord<C>> {
    fn into_words(self, _: &mut Builder<C>) -> Vec<AffineWord<C>> {
        self.clone()
    }
}
impl<C: Config> WordInputs<C> for Vec<AffineUN> {
    fn into_words(self, builder: &mut Builder<C>) -> Vec<AffineWord<C>> {
        builder.normalize_words(&self)
    }
}
impl<C: Config> WordInputs<C> for &Vec<AffineUN> {
    fn into_words(self, builder: &mut Builder<C>) -> Vec<AffineWord<C>> {
        builder.normalize_words(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Cfg<const W: usize>;
    impl<const W: usize> Config for Cfg<W> {
        type Metadata = ();
        const WORD_BITS: usize = W;
        const COMPONENT_ID_BITS: usize = 64;
        const FIELD_BITS: usize = 128;
    }

    #[test]
    fn checked_conversion_preserves_identity_and_rejects_wrong_width() {
        let mut b = Builder::new(&(), &[16, 64]);
        let x = b.to_wtns(b.unconstr_input(0));
        let narrow: AffineU<16> = b.typed(x);
        assert_eq!(narrow.untyped(), x);
        assert_eq!(
            AffineU::<64>::try_from(x).unwrap_err(),
            WidthMismatch {
                expected: 64,
                actual: 16
            }
        );
        let y = b.to_wtns(b.unconstr_input(1));
        let words: [AffineWord<()>; 1] = [b.typed(y)];
        assert_eq!(words.into_words(&mut b)[0].untyped(), y);
    }

    fn slices_match_independent_bit_evaluation<const W: usize>() {
        let cfg = Cfg::<W>;
        let mut b = Builder::new(&cfg, &[1, 16, 65, 130]);
        let args = std::array::from_fn::<_, 4, _>(|i| b.to_wtns(b.unconstr_input(i)));
        let inputs = [
            vec![1],
            vec![0xace5],
            vec![0xfedc_ba98_7654_3210, 1],
            vec![0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210, 3],
        ];
        let normalized = b.normalize_words(&args);
        assert_eq!(
            normalized.len(),
            args.iter().map(|x| x.bits().div_ceil(W)).sum::<usize>()
        );
        let c = b.finish();
        let witness = c.reference(&inputs.iter().map(Vec::as_slice).collect::<Vec<_>>());
        assert_eq!(
            c.witnesses().count(),
            4,
            "normalization must not allocate witness"
        );
        assert!(
            c.definitions().is_empty(),
            "padding/slicing needs no helper extraction"
        );
        let mut index = 0;
        for (arg, value) in args.iter().zip(&inputs) {
            for offset in (0..arg.bits()).step_by(W) {
                let mut expected = vec![0; W.div_ceil(64)];
                for bit in 0..W.min(arg.bits() - offset) {
                    let source = offset + bit;
                    expected[bit / 64] |= ((value[source / 64] >> (source % 64)) & 1) << (bit % 64);
                }
                assert_eq!(c.evaluate(normalized[index].untyped(), &witness), expected);
                index += 1;
            }
        }
    }
    #[test]
    fn normalization_handles_subwords_unaligned_slices_and_wide_words() {
        slices_match_independent_bit_evaluation::<1>();
        slices_match_independent_bit_evaluation::<3>();
        slices_match_independent_bit_evaluation::<16>();
        slices_match_independent_bit_evaluation::<32>();
        slices_match_independent_bit_evaluation::<63>();
        slices_match_independent_bit_evaluation::<64>();
        slices_match_independent_bit_evaluation::<128>();
        slices_match_independent_bit_evaluation::<256>();
    }
    #[test]
    fn native_word_representation_matches_the_configured_width() {
        let _: WordValue<Cfg<1>> = true;
        let _: WordValue<Cfg<8>> = 0xaau8;
        let _: WordValue<Cfg<16>> = 0xaabbu16;
        let _: WordValue<Cfg<32>> = 0xaabb_ccddu32;
        let _: WordValue<Cfg<64>> = 0xaabb_ccdd_eeff_0011u64;
        let _: WordValue<Cfg<128>> = u128::MAX;
        let _: WordValue<Cfg<256>> = [1u64, 2, 3, 4];
    }
    #[test]
    fn constants_are_sliced_and_padded_without_losing_bits() {
        let mut b = Builder::new(&Cfg::<64>, &[]);
        let value = b.constant(65, &[u64::MAX, 1]);
        let words = b.normalize_words(&[value]);
        let c = b.finish();
        assert_eq!(c.evaluate(words[0].untyped(), &[]), [u64::MAX]);
        assert_eq!(c.evaluate(words[1].untyped(), &[]), [1]);
    }
    #[test]
    #[should_panic(expected = "foreign component handle")]
    fn normalization_rejects_foreign_builders() {
        let mut a = Builder::new(&(), &[]);
        let x = a.constant(64, &[1]);
        Builder::new(&(), &[]).normalize_words(&[x]);
    }
}
