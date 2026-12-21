//! A starts B, then B delegates A's reply channel to C.
use rcs::dsl::build::{primitives::*, *};
use std::collections::BTreeMap;

// One exchange per trace. These channel IDs are fixed by the circuit.
const X: u64 = 11;
const Y: u64 = 12;
const Z: u64 = 13;

// Each permutation domain has one tuple schema.
pub const CALL_B: usize = 0;
pub const CALL_C: usize = 1;
pub const MESSAGE: usize = 2;

#[builder_extension]
pub trait Communication: Config + Sized {
    fn send(b: &mut Builder<Self>, channel: AffineUN, value: AffineUN);
    fn receive(b: &mut Builder<Self>, channel: AffineUN, value: AffineUN);
}

impl Communication for () {
    fn send(b: &mut Builder<Self>, channel: AffineUN, value: AffineUN) {
        b.left(MESSAGE, &[channel, value]);
    }
    fn receive(b: &mut Builder<Self>, channel: AffineUN, value: AffineUN) {
        b.right(MESSAGE, &[channel, value]);
    }
}

#[derive(Default)]
pub struct State {
    pub trace: Vec<Event>,
    replies: BTreeMap<u64, Sender<u64>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    SpawnB(u64),
    ReceivedX(u64),
    SendY(u64),
    DelegateToC { x: u64, y: u64, channel: u64 },
    ReceivedZ(u64),
    Continue(u64),
}

#[state_extension]
pub trait Exchange {
    fn log(&mut self, event: Event);
    fn hand_off(&mut self, id: u64, sender: Sender<u64>);
    fn take_reply(&mut self, id: u64) -> Sender<u64>;
}

impl Exchange for State {
    fn log(&mut self, event: Event) {
        self.trace.push(event);
    }
    fn hand_off(&mut self, id: u64, sender: Sender<u64>) {
        let std::collections::btree_map::Entry::Vacant(slot) = self.replies.entry(id) else {
            panic!("reply channel already in use")
        };
        slot.insert(sender);
    }
    fn take_reply(&mut self, id: u64) -> Sender<u64> {
        self.replies.remove(&id).expect("missing reply channel")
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
pub fn start_b<S: SpawnExt<6> + Exchange>(
    state: &mut S,
    target: U<6>,
    input: u64,
    reply: u64,
) -> (Pending<u64>, Sender<u64>, Pending<u64>) {
    let (send_x, x) = channel();
    let (send_y, y) = channel();
    let (send_z, z) = channel();
    state.hand_off(reply, send_z);
    state.log(Event::SpawnB(input));
    state.spawn(
        target,
        &[Port::ready(input), y.into(), Port::ready(reply)],
        &[send_x.into()],
    );
    (x, send_y, z)
}

#[advice(stateful)]
pub fn supply<S: Exchange>(state: &mut S, x: u64, y: u64, sender: Sender<u64>) {
    state.log(Event::ReceivedX(x));
    state.log(Event::SendY(y));
    sender.send(y);
}

#[advice(stateful)]
pub fn delegate<S: SpawnExt<6> + Exchange>(
    state: &mut S,
    target: U<6>,
    x: u64,
    y: u64,
    reply: u64,
) {
    let send_z = state.take_reply(reply);
    state.log(Event::DelegateToC {
        x,
        y,
        channel: reply,
    });
    // C publishes directly into the channel created by A.
    state.spawn(
        target,
        &[Port::ready(x), Port::ready(y), Port::ready(reply)],
        &[send_z.into()],
    );
}

#[advice(stateful)]
pub fn resume_a<S: Exchange>(state: &mut S, z: u64, result: u64) {
    state.log(Event::ReceivedZ(z));
    state.log(Event::Continue(result));
}

#[component(inputs = [6])]
pub fn component_a<C: Communication>(b: &mut Builder<C>) {
    let input = b.input(0);
    let target = id!(component_b);
    let [cx, cy, reply] = [X, Y, Z].map(|id| b.constant(6, &[id]));
    let (x, send_y, z) = start_b::apply(b, [target, input, reply]);
    b.left(CALL_B, &[target, input, reply]);
    b.receive(cx, x);

    let three = b.constant(6, &[3]);
    let y = b.apply(xor, (x, three));
    supply::apply(b, [x, y], send_y);
    b.send(cy, y);

    b.receive(reply, z);
    let result = b.apply(shift_up, (z, 1));
    resume_a::apply(b, [z, result]);
    b.outputs(&[result]);
}

#[component(inputs = [6, 6, 6])]
pub fn component_b<C: Communication>(b: &mut Builder<C>) {
    let (input, y, reply) = (b.input(0), b.input(1), b.input(2));
    b.right(CALL_B, &[id!(component_b), input, reply]);
    let [cx, cy] = [X, Y].map(|id| b.constant(6, &[id]));
    let x = b.apply(shift_up, (input, 1));
    b.send(cx, x);
    b.outputs(&[x]);

    b.receive(cy, y);
    let args = [id!(component_c), x, y, reply];
    delegate::apply(b, args);
    b.left(CALL_C, &args);
}

#[component(inputs = [6, 6, 6])]
pub fn component_c<C: Communication>(b: &mut Builder<C>) {
    let (x, y, reply) = (b.input(0), b.input(1), b.input(2));
    b.right(CALL_C, &[id!(component_c), x, y, reply]);
    let z = b.apply(xor, (x, y));
    b.send(reply, z);
    b.outputs(&[z]);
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
