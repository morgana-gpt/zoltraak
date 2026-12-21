//! One argument and one result per call, matched on (target, argument, result).
use crate::config::ProgramConfig;
use rcs::dsl::build::{AffineUN, Builder, Config, Spawn, U, advice};
use wg1::Call;

#[advice(stateful, config = C: Config)]
pub fn visit<const N: usize, T: Spawn>(
    state: &mut T,
    #[width(C::COMPONENT_ID_N)] target: U<N>,
    value: U<6>,
) -> U<6> {
    let mut out = [0];
    state.spawn(target, &value.words(), &mut out);
    U::<6>::from_words(out)
}

impl Call for ProgramConfig {
    fn call(&self, b: &mut Builder<Self>, target: AffineUN, [arg]: [AffineUN; 1]) -> [AffineUN; 1] {
        let [result] = visit::apply(b, [target, arg]);
        b.left(self.call_perm_id, &[target, arg, result]);
        [result]
    }

    fn receive(
        &self,
        b: &mut Builder<Self>,
        id: AffineUN,
        [arg]: [AffineUN; 1],
        [result]: [AffineUN; 1],
    ) {
        b.right(self.call_perm_id, &[id, arg, result]);
        b.outputs(&[result]);
    }
}
