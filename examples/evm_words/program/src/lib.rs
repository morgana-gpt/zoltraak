//! Straight-line harness for the word circuits used by the Osaka paths.
//! No control-flow decisions or simulated runner services in this fixture.
use evm::opcodes::{arithmetic::BINARY, word};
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
    let count = word::clz256(b, x);
    let count = b.apply(zero_ext_high, (count, 256));
    b.unconstr_return([iszero, inverse, extended, count]);
}

pub struct Target;
impl Program for Target {
    type Config = ();
    type State = ();
    type Inputs = [u64; 8];
    fn build() -> BuiltProgram {
        component_registry!(words)
            .target(words::ID)
            .build(&())
            .unwrap()
    }
    fn inputs() -> Self::Inputs {
        [7, 0, 0, 0, 0x80, 0, 0, 1 << 63]
    }
}
