//! One argument and one result per call, matched on (target, argument, result).
use crate::config::ProgramConfig;
use rcs::dsl::build::{AffineUN, Builder, Config, Destination, SpawnExt, U, advice};
use wg1::Call;

#[advice(stateful, config = C: Config)]
pub fn visit<const N: usize, T: SpawnExt<N>>(
    state: &mut T,
    #[width(C::COMPONENT_ID_BITS)] target: U<N>,
    value: U<64>,
    out: Destination<U<64>>,
) {
    state.spawn(target, &value.words(), &[out.into()]);
}

impl Call for ProgramConfig {
    fn call(b: &mut Builder<Self>, target: AffineUN, [arg]: [AffineUN; 1]) -> [AffineUN; 1] {
        let [result] = visit::apply(b, [target, arg]);
        let result = b.to_wtns(result);
        b.left(&[target, arg, result]);
        [result]
    }

    fn receive(b: &mut Builder<Self>, id: AffineUN, [arg]: [AffineUN; 1], [result]: [AffineUN; 1]) {
        b.right(&[id, arg, result]);
        b.outputs(&[result]);
    }
}
