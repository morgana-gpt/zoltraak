//! Execution-only advice for the ping-pong example.
use crate::{BITS, HANDLES, M, Metadata, N};
use rcs::dsl::build::*;

pub type Packet = U<BITS>;

#[derive(Default)]
pub struct State {
    slots: Vec<Channel>,
    next: usize,
}
enum Channel {
    Empty,
    Value(Packet),
    Receiver(Destination<Packet>),
    Delivered,
}
impl State {
    pub(crate) fn begin(&mut self) {
        self.slots = (0..2 * N).map(|_| Channel::Empty).collect();
        self.next = 0;
    }
}

#[advice(stateful)]
pub fn publish<S: AsMut<State> + Deliver>(state: &mut S, channel: u64, value: Packet) {
    let slot = &mut state.as_mut().slots[channel as usize];
    match std::mem::replace(slot, Channel::Delivered) {
        Channel::Empty => *slot = Channel::Value(value),
        Channel::Receiver(dst) => state.deliver(dst, value),
        _ => panic!("duplicate send"),
    }
}

#[advice(stateful)]
pub fn subscribe<S: AsMut<State> + Deliver>(state: &mut S, channel: u64, dst: Destination<Packet>) {
    let slot = &mut state.as_mut().slots[channel as usize];
    match std::mem::replace(slot, Channel::Delivered) {
        Channel::Empty => *slot = Channel::Receiver(dst),
        Channel::Value(value) => state.deliver(dst, value),
        _ => panic!("duplicate receive"),
    }
}

impl Spawn<64, Metadata> for State {
    fn spawn<D: Dispatch<Metadata = Metadata>>(
        &mut self,
        target: U<64>,
        inputs: &[u64],
        outputs: &[Port],
        dispatcher: &mut D,
    ) {
        dispatcher.dispatch(target.words()[0] as usize, inputs, outputs);
    }
}

#[advice(stateful)]
pub fn allocate<S: AsMut<State>>(state: &mut S) -> u64 {
    let state = state.as_mut();
    let channel = state.next;
    assert!(channel < state.slots.len(), "channel budget exhausted");
    state.next += 1;
    channel as u64
}
#[advice(stateful)]
pub fn spawn<S: SpawnExt<64>>(state: &mut S, target: u64, seed: Packet, handles: U<HANDLES>) {
    let mut inputs = [0; M + 2 * N];
    inputs[..M].copy_from_slice(seed.words().as_ref());
    inputs[M..].copy_from_slice(handles.words().as_ref());
    state.spawn(U::<64>::from_words([target]), &inputs, &[]);
}
#[advice(stateful)]
pub fn spawn_result<S: SpawnExt<64>>(
    state: &mut S,
    target: u64,
    seed: Packet,
    handles: U<HANDLES>,
    destination: Destination<Packet>,
) {
    let mut inputs = [0; M + 2 * N];
    inputs[..M].copy_from_slice(seed.words().as_ref());
    inputs[M..].copy_from_slice(handles.words().as_ref());
    state.spawn(
        U::<64>::from_words([target]),
        &inputs,
        &[destination.into()],
    );
}
