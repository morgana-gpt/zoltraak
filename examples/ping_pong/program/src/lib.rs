//! A and B exchange values before either instance is complete.
use rcs::dsl::build::{primitives::*, *};

const CALL: usize = 0;

#[derive(Default)]
pub struct State {
    pub trace: Vec<Event>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Spawn(u64),
    ReceivedX(u64),
    SendY(u64),
    ReceivedZ(u64),
    Continue(u64),
}

#[state_extension]
pub trait Trace {
    fn log(&mut self, event: Event);
}
impl Trace for State {
    fn log(&mut self, event: Event) {
        self.trace.push(event);
    }
}

impl Spawn<6> for State {
    fn spawn<D: Dispatch>(
        &mut self,
        target: U<6>,
        inputs: &[Port],
        outputs: &[Port],
        dispatcher: &mut D,
    ) {
        dispatcher.dispatch(usize::try_from(target.words()[0]).unwrap(), inputs, outputs);
    }
}

#[advice(stateful)]
pub fn start_b<S: SpawnExt<6> + Trace>(
    state: &mut S,
    target: U<6>,
    input: u64,
) -> (Pending<u64>, Sender<u64>, Pending<u64>) {
    let (send_x, x) = channel();
    let (send_y, y) = channel();
    let (send_z, z) = channel();
    state.log(Event::Spawn(input));
    state.spawn(
        target,
        &[Port::ready(input), y.into()],
        &[send_x.into(), send_z.into()],
    );
    (x, send_y, z)
}

#[advice(stateful)]
pub fn supply<S: Trace>(state: &mut S, x: u64, y: u64, sender: Sender<u64>) {
    state.log(Event::ReceivedX(x));
    state.log(Event::SendY(y));
    sender.send(y);
}

#[advice(stateful)]
pub fn finish<S: Trace>(state: &mut S, z: u64, result: u64) {
    state.log(Event::ReceivedZ(z));
    state.log(Event::Continue(result));
}

#[component(inputs = [6])]
pub fn component_a(b: &mut Builder) {
    let input = b.input(0);
    let target = id!(component_b);
    let (x, send_y, z) = start_b::apply(b, [target, input]);
    let three = b.constant(6, &[3]);
    let y = b.apply(xor, (x, three));
    supply::apply(b, [x, y], send_y);
    let result = b.apply(shift_up, (z, 1));
    finish::apply(b, [z, result]);
    b.left(CALL, &[target, input, y, x, z]);
    b.outputs(&[result]);
}

#[component(inputs = [6, 6])]
pub fn component_b(b: &mut Builder) {
    let (input, y) = (b.input(0), b.input(1));
    let x = b.apply(shift_up, (input, 1));
    let z = b.apply(xor, (x, y));
    b.right(CALL, &[id!(component_b), input, y, x, z]);
    b.outputs(&[x, z]);
}

component_registry!(COMPONENTS: [component_a, component_b]);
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
