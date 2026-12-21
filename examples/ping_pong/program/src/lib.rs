//! A starts B, then B delegates A's reply channel to C.
pub mod communication;
use communication::{Communication, CommunicationExt};
pub use communication::{Event, State};
use rcs::dsl::build::{primitives::*, *};

// One exchange per trace. These channel IDs are fixed by the circuit.
const X: u64 = 11;
const Y: u64 = 12;
const Z: u64 = 13;

#[component(inputs = [6])]
pub fn component_a<C: Communication>(b: &mut Builder<C>) {
    let input = b.input(0);
    let [cx, cy, reply] = [X, Y, Z].map(|id| b.constant(6, &[id]));
    b.call(id!(component_b), &[input, reply]);

    let x = b.receive(cx);
    let three = b.constant(6, &[3]);
    let y = b.apply(xor, (x, three));
    b.send(cy, y);

    let z = b.receive(reply);
    let result = b.apply(shift_up, (z, 1));
    b.outputs(&[result]);
}

#[component(inputs = [6, 6])]
pub fn component_b<C: Communication>(b: &mut Builder<C>) {
    let (input, reply) = (b.input(0), b.input(1));
    b.accept(id!(component_b), &[input, reply]);

    let [cx, cy] = [X, Y].map(|id| b.constant(6, &[id]));
    let x = b.apply(shift_up, (input, 1));
    b.send(cx, x);

    let y = b.receive(cy);
    b.call(id!(component_c), &[x, y, reply]);
}

#[component(inputs = [6, 6, 6])]
pub fn component_c<C: Communication>(b: &mut Builder<C>) {
    let (x, y, reply) = (b.input(0), b.input(1), b.input(2));
    b.accept(id!(component_c), &[x, y, reply]);
    let z = b.apply(xor, (x, y));
    b.send(reply, z);
}

component_registry!(COMPONENTS: [component_a, component_b, component_c]);
pub struct Target;
impl Program for Target {
    type Config = ();
    type State = State;
    type Inputs = [u64; 1];
    fn build() -> BuiltProgram {
        COMPONENTS.target(component_a::ID).build(&()).unwrap()
    }
    fn inputs() -> Self::Inputs {
        [5]
    }
}
