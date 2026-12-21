//! Two independent A → B → C exchanges. C replies directly to A.
pub mod communication;
use communication::{Channel, Communication, CommunicationExt};
pub use communication::{Event, State};
use rcs::dsl::build::{primitives::*, *};

#[component(inputs = [6, 6])]
pub fn component_a<C: Communication>(b: &mut Builder<C>) {
    // Start both instances before sending either second message.
    let exchanges = [(0, 3), (1, 5)].map(|(i, mask)| {
        let [cx, cy, reply] = std::array::from_fn(|_| b.new_channel());
        b.call([id!(component_b), b.input(i), cx.id(), cy.id(), reply.id()]);
        (cx, cy, reply, mask)
    });

    let results = exchanges.map(|(cx, cy, reply, mask)| {
        let x = b.receive(Slot::Local("x"), cx);
        let mask = b.constant(6, &[mask]);
        let y = b.apply(xor, (x, mask));
        b.send(Slot::Local("y"), cy, y);
        let z = b.receive(Slot::Local("reply"), reply);
        b.apply(shift_up, (z, 1))
    });
    b.outputs(&results);
}

#[component(inputs = [6, 6, 6, 6])]
pub fn component_b<C: Communication>(b: &mut Builder<C>) {
    let [input, cx, cy, reply] = std::array::from_fn(|i| b.input(i));
    b.accept([id!(component_b), input, cx, cy, reply]);

    let x = b.apply(shift_up, (input, 1));
    b.send(Slot::Remote(component_a::ID, "x"), Channel::from_id(cx), x);
    let y = b.receive(Slot::Remote(component_a::ID, "y"), Channel::from_id(cy));
    b.call([id!(component_c), x, y, reply]);
}

#[component(inputs = [6, 6, 6])]
pub fn component_c<C: Communication>(b: &mut Builder<C>) {
    let [x, y, reply] = std::array::from_fn(|i| b.input(i));
    b.accept([id!(component_c), x, y, reply]);
    let z = b.apply(xor, (x, y));
    b.send(
        Slot::Remote(component_a::ID, "reply"),
        Channel::from_id(reply),
        z,
    );
}

component_registry!(COMPONENTS: [component_a, component_b, component_c]);
pub struct Target;
impl Program for Target {
    type Config = ();
    type State = State;
    type Inputs = [u64; 2];
    fn build() -> BuiltProgram {
        COMPONENTS.target(component_a::ID).build(&()).unwrap()
    }
    fn inputs() -> Self::Inputs {
        [5, 7]
    }
}
