//! Variable left shift of a 64-bit word with a six-bit shift amount.
use rcs::dsl::build::{primitives::*, *};

#[advice(pure)]
pub fn mask(shift: u64) -> u64 {
    assert!(shift < 64);
    (1u64 << shift) - 1
}

#[affine]
pub fn keep(value: u64) -> u64 {
    !value.reverse_bits()
}

#[affine]
pub fn selector<const N: usize>(shift: U<6>) -> U<N> {
    let zero = U::<0>::from_words([0]).extend::<N>();
    if shift.bit(N) { !zero } else { zero }
}

#[component(inputs = [6,6])]
pub fn left_shift(b: &mut Builder) {
    let (value, shift) = (b.input(0), b.input(1));
    let high = b.constant(6, &[!63]);
    let zero = b.constant(6, &[0]);
    b.assert_and(shift, high, zero);
    let [mask] = mask::apply(b, [shift]);

    // Each shift bit fixes one half of the mask. Recurse on the other half.
    let mut remaining = mask;
    for i in (0..6).rev() {
        let (lo, hi) = b.apply(split, remaining);
        let bit = b.apply(selector, (shift, i));
        let zero = b.constant(i, &[0]);
        let not_lo = b.apply(not, lo);
        let not_bit = b.apply(not, bit);
        b.assert_and(bit, not_lo, zero);
        b.assert_and(not_bit, hi, zero);
        let halves = b.apply(xor, (lo, hi));
        remaining = b.apply(xor, (halves, bit));
    }
    let zero = b.constant(0, &[0]);
    b.assert_and(remaining, remaining, zero);

    // In the polynomial basis, 1 + (1 + X) * mask = X^shift.
    // Clear overflow before multiplication to stay in the low 64 bits.
    let retain = b.apply(keep, mask);
    let cleared = b.and(value, retain);
    let wide = b.apply(zero_ext_high, (mask, 7));
    let scaled = b.field_scale(wide, rcs::E::new(3, 0));
    let one = b.constant(7, &[1, 0]);
    let factor = b.apply(xor, (scaled, one));
    let input = b.apply(zero_ext_high, (cleared, 7));
    let product = b.field_mul(input, factor);
    let (result, _) = b.apply(split, product);
    b.outputs(&[result]);
}

component_registry!(COMPONENTS: [left_shift]);

pub struct Target;
impl Program for Target {
    type Config = ();
    type State = ();
    type Inputs = [u64; 2];
    fn build() -> BuiltProgram {
        COMPONENTS.target(left_shift::ID).build(&()).unwrap()
    }
    fn inputs() -> Self::Inputs {
        [0x0123456789abcdef, 13]
    }
}
