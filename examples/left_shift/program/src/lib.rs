//! Variable left shift of a 64-bit word with a six-bit shift amount.
use rcs::dsl::build::{
    helpers::*,
    primitives::{sign_ext_high, zero_ext_high},
    *,
};

#[component(unconstr_inputs = [64,64])]
pub fn left_shift(b: &mut Builder) {
    let value = b.to_wtns(b.unconstr_input(0));
    let shift = b.to_wtns(b.unconstr_input(1));
    let result = checked_shl64(b, value, shift);
    b.unconstr_return([result]);
}

fn operations<C: Config>(b: &mut Builder<C>) {
    let x = b.to_wtns(b.unconstr_input(0));
    let count = b.to_wtns(b.unconstr_input(1));
    let l = shl(b, x, count);
    let r = shr(b, x, count);
    let rl = rotate_left(b, x, count);
    let rr = rotate_right(b, x, count);
    b.unconstr_return([l, r, rl, rr]);
}

#[component(unconstr_inputs = [64,6])]
pub fn six_bit(b: &mut Builder) {
    operations(b);
}

#[component(unconstr_inputs = [64,65])]
pub fn long_count(b: &mut Builder) {
    operations(b);
}

#[component(unconstr_inputs = [5,4])]
pub fn narrow(b: &mut Builder) {
    operations(b);
    let x = b.to_wtns(b.unconstr_input(0));
    let zero = b.apply(zero_ext_high, (x, 64));
    let sign = b.apply(sign_ext_high, (x, 64));
    b.unconstr_return([zero, sign]);
}

#[component(unconstr_inputs = [65,8])]
pub fn multiword(b: &mut Builder) {
    operations(b);
    let x = b.to_wtns(b.unconstr_input(0));
    let sign = b.apply(sign_ext_high, (x, 129));
    b.unconstr_return([sign]);
}

#[component(unconstr_inputs = [1,1])]
pub fn single_bit(b: &mut Builder) {
    operations(b);
}

component_registry!(COMPONENTS: [left_shift = 0, six_bit, long_count, narrow, multiword, single_bit]);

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
