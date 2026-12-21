use crate::config::ProgramConfig;
use rcs::dsl::build::{Builder, Config, advice, component};
use wg1::{CallExt, append};

/// A pure witness used only by a constraint, so discovery can skip it.
#[advice(pure)]
pub fn unused(value: u64) -> u64 {
    value
}

#[component(inputs = [ProgramConfig::COMPONENT_ID_N, 6])]
pub fn root(b: &mut Builder<ProgramConfig>) {
    let target = b.input(0);
    let x = b.input(1);
    let [copy] = unused::apply(b, [x]);
    b.assert_and(x, x, copy);
    let [r] = b.call(target, [x]);
    let [last] = append::apply(b, [r]);
    b.outputs(&[r, r, last]);
}
