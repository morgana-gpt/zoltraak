//! Match (argument, result, target, 1u8) using the default encoding.
use crate::config::ProgramConfig;
use rcs::dsl::build::{
    AffineUN, Builder, CallConvention, Config, Destination, SpawnExt, U, advice,
};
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

impl CallConvention for ProgramConfig {}

impl Call for ProgramConfig {
    fn call(b: &mut Builder<Self>, target: AffineUN, [arg]: [AffineUN; 1]) -> [AffineUN; 1] {
        let [result] = visit::apply(b, [target, arg]);
        let result = b.to_wtns(result);
        b.constrain_call(target, &[arg], &[result]);
        [result]
    }
}
