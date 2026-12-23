//! Execution-only advice for the ping-pong example.
use crate::{BITS, HANDLES, M, Metadata, N};
use rcs::dsl::build::*;

pub type Packet = U<BITS>;

#[derive(Debug, Clone, Copy)]
pub struct ChannelRef(u64);

impl AdviceValue for ChannelRef {
    const BITS: usize = 64;
    const WRITES_ALL: bool = true;
    fn encode(self, words: &mut [u64]) {
        words[0] = self.0;
    }
    fn decode(words: &[u64]) -> Self {
        Self(words[0])
    }
}

impl Persistent<[u64; M]> for ChannelRef {
    type State = State;
    fn resolve<'a>(&self, state: &'a State) -> &'a [u64; M] {
        state.slots[self.0 as usize].packet()
    }
}
persistent!(pub packet, ChannelRef, M);

#[derive(Default, Debug)]
pub struct State {
    slots: Vec<Channel>,
    next: usize,
}
#[derive(Debug)]
enum Channel {
    Empty,
    Value { packet: [u64; M], delivered: bool },
    Receiver(Destination<ChannelRef>),
}
impl State {
    pub(crate) fn begin(&mut self) {
        // Multiple roots can share one persistent key namespace.
        self.next = self.slots.len();
        self.slots.resize_with(self.next + 2 * N, || Channel::Empty);
    }
    pub(crate) fn native(packets: impl Iterator<Item = [u64; M]>) -> Self {
        Self {
            slots: packets
                .map(|packet| Channel::Value {
                    packet,
                    delivered: true,
                })
                .collect(),
            next: 2 * N,
        }
    }
    pub fn packets(&self) -> impl Iterator<Item = &[u64; M]> {
        (0..self.slots.len()).map(|i| ChannelRef(i as u64).resolve(self))
    }
}

impl Channel {
    fn packet(&self) -> &[u64; M] {
        match self {
            Channel::Value {
                packet,
                delivered: true,
            } => packet,
            _ => panic!("packet is not ready"),
        }
    }

    fn write(&mut self, delivery: &mut impl Deliver, channel: u64, input: &[u64; M], mask: u64) {
        let delivered = match self {
            Channel::Empty => false,
            Channel::Receiver(dst) => {
                // Delivery enqueues readers. They cannot run until this advice returns.
                delivery.deliver(dst, ChannelRef(channel));
                true
            }
            Channel::Value { .. } => panic!("duplicate send"),
        };
        *self = Channel::Value {
            packet: [0; M],
            delivered,
        };
        let Channel::Value { packet, .. } = self else {
            unreachable!()
        };
        for (dst, &src) in packet.iter_mut().zip(input) {
            *dst = crate::step_word(src, mask);
        }
    }
}

#[advice(stateful)]
pub fn publish_seed<S: SplitDelivery<State>>(state: &mut S, channel: u64, seed: Packet, mask: u64) {
    let (state, delivery) = state.split_delivery();
    state.slots[channel as usize].write(delivery, channel, &seed.words(), mask);
}

#[advice(stateful)]
pub fn publish<S: SplitDelivery<State>>(
    state: &mut S,
    channel: u64,
    source: ChannelRef,
    mask: u64,
) {
    let (state, delivery) = state.split_delivery();
    let [src, dst] = state
        .slots
        .get_disjoint_mut([source.0 as usize, channel as usize])
        .expect("source and destination must be distinct channels");
    dst.write(delivery, channel, src.packet(), mask);
}

#[advice(stateful)]
pub fn subscribe<S: SplitDelivery<State>>(
    state: &mut S,
    channel: u64,
    dst: Destination<ChannelRef>,
) {
    let (state, delivery) = state.split_delivery();
    let slot = &mut state.slots[channel as usize];
    match slot {
        Channel::Empty => *slot = Channel::Receiver(dst),
        Channel::Value { delivered, .. } if !*delivered => {
            *delivered = true;
            delivery.deliver(&dst, ChannelRef(channel));
        }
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
