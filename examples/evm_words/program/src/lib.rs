//! Straight-line harness for the word circuits used by the Osaka paths.
//! No control-flow decisions or simulated runner services in this fixture.
use evm::opcodes::{arithmetic::BINARY, gas, word};
use rcs::dsl::build::{primitives::zero_ext_high, *};

#[component(unconstr_inputs = [256,256])]
pub fn words(b: &mut Builder) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    for &op in BINARY {
        let out = word::binary(b, op, x, y);
        b.unconstr_return([out]);
    }
    let iszero = word::unary(b, 0x15, x);
    let inverse = word::unary(b, 0x19, x);
    let extended = word::signextend(b, x, y);
    let (count, cost) = word::leading_zeros_and_exp_cost(b, x);
    let count = b.apply(zero_ext_high, (count, 256));
    b.unconstr_return([iszero, inverse, extended, count, cost]);
}

#[component(unconstr_inputs = [256,256,256,1,32])]
pub fn storage(b: &mut Builder) {
    let [original, current, new, warm, left] =
        [0, 1, 2, 3, 4].map(|i| b.to_wtns(b.unconstr_input(i)));
    let sentry = gas::below_sstore_sentry(b, left);
    let read = gas::sload(b, warm);
    let (write, refund) = gas::sstore(b, original, current, new, warm);
    b.unconstr_return([sentry, read, write, refund]);
}

pub struct Target;
impl Program for Target {
    type Config = ();
    type State = ();
    type Inputs = [u64; 8];
    fn build() -> BuiltProgram {
        component_registry!(words, storage)
            .target(words::ID)
            .build(&())
            .unwrap()
    }
    fn inputs() -> Self::Inputs {
        [7, 0, 0, 0, 0x80, 0, 0, 1 << 63]
    }
}
