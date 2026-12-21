//! One argument and one result per call, matched on (target, argument, result).
use crate::config::ProgramConfig;
use rcs::dsl::build::{AffineUN, Builder, Config, Pending, Port, SpawnExt, U, advice, channel};
use wg1::Call;

#[advice(stateful, config = C: Config)]
pub fn visit<const N: usize, T: SpawnExt<N>>(
    state: &mut T,
    #[width(C::COMPONENT_ID_N)] target: U<N>,
    value: U<6>,
) -> Pending<U<6>> {
    let (out, result) = channel();
    state.spawn(target, &[Port::ready(value)], &[out.into()]);
    result
}

impl Call for ProgramConfig {
    fn call(b: &mut Builder<Self>, target: AffineUN, [arg]: [AffineUN; 1]) -> [AffineUN; 1] {
        let [result] = visit::apply(b, [target, arg]);
        b.left(b.config().call_perm_id, &[target, arg, result]);
        [result]
    }

    fn receive(b: &mut Builder<Self>, id: AffineUN, [arg]: [AffineUN; 1], [result]: [AffineUN; 1]) {
        b.right(b.config().call_perm_id, &[id, arg, result]);
        b.outputs(&[result]);
    }
}
