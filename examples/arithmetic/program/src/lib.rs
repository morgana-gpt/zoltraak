//! Unsigned arithmetic at word, subword and multiword widths.
use rcs::dsl::build::{helpers::*, *};

#[component(unconstr_inputs = [64,64,1])]
pub fn add_word(b: &mut Builder) {
    let [x, y, cin] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (sum, carry) = carrying_add(b, x, y, cin);
    b.unconstr_return([sum, carry]);
}

#[scoped]
fn pair(b: &mut Builder, x: AffineUN, y: AffineUN, bit: AffineUN) {
    let (sum, carry) = carrying_add(b, x, y, bit);
    let (difference, borrow) = borrowing_sub(b, x, y, bit);
    b.unconstr_return([sum, carry, difference, borrow]);
}

#[component(unconstr_inputs = [129,129,1])]
pub fn wide(b: &mut Builder) {
    let [x, y, bit] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    pair(b, x, y, bit);
}

#[component(unconstr_inputs = [3,3,1,3])]
pub fn small(b: &mut Builder) {
    let [x, y, bit, z3] = [0, 1, 2, 3].map(|i| b.to_wtns(b.unconstr_input(i)));
    pair(b, x, y, bit);
    let (s, c) = overflowing_add(b, x, y);
    let (d, r) = overflowing_sub(b, x, y);
    let a = wrapping_add(b, x, y);
    let z = wrapping_sub(b, x, y);
    let m = majority(b, x, y, z3);
    b.unconstr_return([s, c, d, r, a, z, m]);
}

#[component(unconstr_inputs = [3,3])]
pub fn checked_sum(b: &mut Builder) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let sum = checked_add(b, x, y);
    b.unconstr_return([sum]);
}

#[component(unconstr_inputs = [3,3])]
pub fn checked_difference(b: &mut Builder) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let difference = checked_sub(b, x, y);
    b.unconstr_return([difference]);
}

#[component(unconstr_inputs = [1,1])]
pub fn checked_bit(b: &mut Builder) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let sum = checked_add(b, x, y);
    b.unconstr_return([sum]);
}

fn multiply_inputs<C: Config>(b: &mut Builder<C>) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let product = mul(b, x, y);
    b.unconstr_return([product]);
}

#[component(unconstr_inputs = [21,21])]
pub fn mul21(b: &mut Builder) {
    multiply_inputs(b);
}

#[component(unconstr_inputs = [21,21,42])]
pub fn check21(b: &mut Builder) {
    let [x, y, p] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    assert_mul(b, x, y, p);
}

#[component(unconstr_inputs = [1,1])]
pub fn mul1(b: &mut Builder) {
    multiply_inputs(b);
}

#[component(unconstr_inputs = [2,2])]
pub fn mul2(b: &mut Builder) {
    multiply_inputs(b);
}

#[component(unconstr_inputs = [3,3])]
pub fn mul3(b: &mut Builder) {
    multiply_inputs(b);
}

#[component(unconstr_inputs = [64,64])]
pub fn mul64(b: &mut Builder) {
    multiply_inputs(b);
}

#[component(unconstr_inputs = [65,65])]
pub fn mul65(b: &mut Builder) {
    multiply_inputs(b);
}

/// Return the base-field product, with no high coefficient in the witness.
#[component(unconstr_inputs = [64,64])]
pub fn base_product(b: &mut Builder) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let p = gf64::mul(b, x, y);
    b.unconstr_return([p]);
}

pub const SCALE: u64 = 0x8000_0000_0000_0003;

#[component(unconstr_inputs = [64,64])]
pub fn check_base_product(b: &mut Builder) {
    let [x, claimed] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let factor = gf64::mul_add_const(b, x, SCALE, 1);
    gf64::assert_mul(b, x, factor, claimed);
    let scaled = gf64::mul_const(b, x, 2);
    b.left(&[scaled]);
}

#[component(unconstr_inputs = [64,64])]
pub fn base_affine(b: &mut Builder) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let sum = gf64::add(b, x, y);
    let shifted = gf64::add_const(b, sum, 0x1234);
    let factor = gf64::mul_add_const(b, x, SCALE, 1);
    let embedded = gf64::embed(b, y);
    let zero = gf64::mul_const(b, x, 0);
    let identity = gf64::mul_const(b, x, 1);
    b.unconstr_return([sum, shifted, factor, embedded, zero, identity]);
}

component_registry!(COMPONENTS: [
    add_word = 0, small, wide, checked_sum, checked_difference, checked_bit,
    mul21, check21, mul1, mul2, mul3, mul64, mul65,
    base_product, check_base_product, base_affine,
]);
pub struct Target;
impl Program for Target {
    type Config = ();
    type State = ();
    type Inputs = [u64; 3];
    fn build() -> BuiltProgram {
        COMPONENTS.target(add_word::ID).build(&()).unwrap()
    }
    fn inputs() -> Self::Inputs {
        [u64::MAX, 42, 1]
    }
}
