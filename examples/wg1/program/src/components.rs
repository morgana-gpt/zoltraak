use crate::config::ProgramConfig;
use rcs::dsl::build::{Builder, Config, advice, component};
use wg1::{CallExt, append};

/// A pure witness used only by a constraint, so discovery can skip it.
#[advice(pure)]
pub fn unused(value: u64) -> u64 {
    value
}

#[component(unconstr_inputs = [ProgramConfig::COMPONENT_ID_BITS, 64])]
pub fn root(b: &mut Builder<ProgramConfig>) {
    let target = b.to_wtns(b.unconstr_input(0));
    let x = b.to_wtns(b.unconstr_input(1));
    let [copy] = unused::apply(b, [x]);
    let copy = b.to_wtns(copy);
    b.assert_and(x, x, copy);
    let [r] = b.call(target, [x]);
    let [last] = append::apply(b, [r]);
    b.unconstr_return([r.into(), r.into(), last]);
}
