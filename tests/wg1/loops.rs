//! A long countdown exits to a smaller context, then to a larger one.
use rcs::dsl::build::{
    helpers::wrapping_sub,
    primitives::{not, split},
    *,
};

#[component(wtns_inputs = [16, 65])]
fn countdown(b: &mut Builder) {
    let (n, x) = (b.wtns_input(0), b.wtns_input(1));
    let one = b.constant(16, &[1]);
    let next = wrapping_sub(b, n, one);
    let (_, negative) = b.apply(split, (next, 15));
    let again = b.apply(not, negative);
    let (low, _) = b.apply(split, (x, 1));
    b.finish_loop(again, &[next, x], (id!(expand), &[low]));
}

#[component(wtns_inputs = [1])]
fn expand(b: &mut Builder) {
    let flag = b.wtns_input(0);
    let zero = b.constant(1, &[0]);
    let value = b.constant(65, &[0x1234, 1]);
    b.finish_loop(flag, &[zero], (id!(done), &[value, flag]));
}

#[component(wtns_inputs = [65, 1])]
fn done(b: &mut Builder) {
    b.wtns_return([]);
}

pub struct Target;
impl Program for Target {
    type State = ();
    type Config = ();
    type Inputs = [u64; 3];
    fn build() -> BuiltProgram {
        component_registry!(countdown, expand, done)
            .target(countdown::ID)
            .build(&())
            .unwrap()
    }
    fn inputs() -> Self::Inputs {
        [2, 7, 1]
    }
}
