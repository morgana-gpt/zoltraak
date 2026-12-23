//! Program-specific routing, message delivery and permutation constraints.
use crate::{ComponentMetadata, ProgramConfig};
use rcs::dsl::build::*;

// The high bit separates messages from calls. Calls encode their length
// so that appending zero arguments cannot alias a shorter call.
fn call_tuple(b: &mut Builder<ProgramConfig>, tuple: &[AffineUN]) -> Vec<AffineUN> {
    let header = b.constant(64, &[tuple.len() as u64]);
    [&[header][..], tuple].concat()
}

fn message_header(b: &mut Builder<ProgramConfig>, slot: Slot, direction: Direction) -> AffineUN {
    let endpoint = b.slot(slot, direction, &[64]);
    let address = ((endpoint.component as u128) << b.slot_bits()) | endpoint.id as u128;
    assert!(address < 1 << 63);
    b.constant(64, &[(1 << 63) | address as u64])
}

/// A channel ID can be forwarded as a normal 64-bit call argument.
#[derive(Clone, Copy)]
pub struct Channel(AffineUN);

impl Channel {
    pub fn from_id(id: AffineUN) -> Self {
        assert_eq!(id.bits(), 64, "channel IDs must be 64 bits");
        Self(id)
    }

    pub fn id(self) -> AffineUN {
        self.0
    }
}

#[builder_extension]
pub trait Communication: Config + Sized {
    fn new_channel(b: &mut Builder<Self>) -> Channel;
    fn call<const N: usize>(b: &mut Builder<Self>, tuple: [AffineUN; N]);
    fn accept<const N: usize>(b: &mut Builder<Self>, tuple: [AffineUN; N]);
    fn send(b: &mut Builder<Self>, slot: Slot, channel: Channel, value: AffineUN);
    fn receive(b: &mut Builder<Self>, slot: Slot, channel: Channel) -> AffineUN;
}

impl Communication for ProgramConfig {
    fn new_channel(b: &mut Builder<Self>) -> Channel {
        b.metadata().channels += 1;
        let [id] = allocate_channel::apply(b, []);
        Channel::from_id(b.to_wtns(id))
    }
    fn call<const N: usize>(b: &mut Builder<Self>, tuple: [AffineUN; N]) {
        register(b, tuple, concat!(module_path!(), "::Call"));
        let packed = call_tuple(b, &tuple);
        b.left(&packed);
    }
    fn accept<const N: usize>(b: &mut Builder<Self>, tuple: [AffineUN; N]) {
        assert!(N > 0, "an accept tuple needs an address");
        let packed = call_tuple(b, &tuple);
        b.right(&packed);
    }
    fn send(b: &mut Builder<Self>, slot: Slot, channel: Channel, value: AffineUN) {
        let tuple = [channel.id(), value];
        publish::apply(b, tuple);
        let header = message_header(b, slot, Direction::Send);
        b.left(&[header, channel.id(), value]);
    }
    fn receive(b: &mut Builder<Self>, slot: Slot, channel: Channel) -> AffineUN {
        let [value] = subscribe::apply(b, [channel.id()]);
        let value = b.to_wtns(value);
        let header = message_header(b, slot, Direction::Receive);
        b.right(&[header, channel.id(), value]);
        value
    }
}

// Use the same static adapter ABI as #[advice]. WGC supplies one array
// element per lane, so Rust infers N at each generated invocation.
fn register<const N: usize>(
    b: &mut Builder<ProgramConfig>,
    tuple: [AffineUN; N],
    path: &'static str,
) {
    assert!(N > 0, "a call tuple needs an address");
    b.advise(
        Advice {
            path,
            stateful: true,
            widths: vec![],
        },
        tuple.map(Into::into),
        [64; N],
        [],
    );
}

pub struct Call;
impl Call {
    pub fn invoke<S: SpawnExt<64>, const N: usize>(
        state: &mut S,
        tuple: [&[u64]; N],
        _: [&mut [u64]; 0],
    ) {
        let words = tuple.map(decode_advice::<u64>);
        state.spawn(U::from_words([words[0]]), &words[1..], &[]);
    }
}

enum ChannelSlot {
    Empty,
    Delivered,
    Value(u64),
    Receiver(Destination<u64>),
}

#[derive(Default)]
pub struct State {
    base: u64,
    allocated: usize,
    channels: Vec<ChannelSlot>,
}

impl State {
    // Reuse the table between runs without reusing public channel IDs.
    pub(crate) fn begin_run(&mut self, metadata: &ComponentMetadata) {
        self.base = self
            .base
            .checked_add(self.allocated as u64)
            .expect("channel ID overflow");
        self.allocated = 0;
        self.channels.clear();
        self.reserve_channels(metadata);
    }

    // Reservations share a pool. IDs follow advice order even when
    // multiple component instances interleave their allocations.
    pub fn reserve_channels(&mut self, metadata: &ComponentMetadata) {
        self.channels.resize_with(
            self.channels.len().checked_add(metadata.channels).unwrap(),
            || ChannelSlot::Empty,
        );
    }

    fn slot(&mut self, id: u64) -> &mut ChannelSlot {
        let index = usize::try_from(id.checked_sub(self.base).expect("stale channel ID"))
            .unwrap()
            .checked_sub(1)
            .expect("invalid channel ID");
        &mut self.channels[..self.allocated][index]
    }
}

#[state_extension]
pub trait Exchange {
    fn allocate_channel(&mut self) -> u64;
    fn publish(&mut self, id: u64, value: u64) -> Option<Destination<u64>>;
    fn subscribe(&mut self, id: u64, dst: Destination<u64>) -> Option<(Destination<u64>, u64)>;
}

impl Exchange for State {
    // Fresh for honest WG1 execution only. The permutation constraints
    // currently bind uses of these IDs without proving their uniqueness.
    fn allocate_channel(&mut self) -> u64 {
        assert!(
            self.allocated < self.channels.len(),
            "channel budget exhausted"
        );
        self.allocated += 1;
        self.base
            .checked_add(self.allocated as u64)
            .expect("channel ID overflow")
    }

    fn publish(&mut self, id: u64, value: u64) -> Option<Destination<u64>> {
        let slot = self.slot(id);
        if matches!(slot, ChannelSlot::Empty) {
            *slot = ChannelSlot::Value(value);
            return None;
        }
        match std::mem::replace(slot, ChannelSlot::Delivered) {
            ChannelSlot::Receiver(dst) => Some(dst),
            _ => panic!("duplicate send on channel {id}"),
        }
    }

    fn subscribe(&mut self, id: u64, dst: Destination<u64>) -> Option<(Destination<u64>, u64)> {
        let slot = self.slot(id);
        match slot {
            ChannelSlot::Empty => {
                *slot = ChannelSlot::Receiver(dst);
                None
            }
            ChannelSlot::Value(value) => {
                let value = *value;
                *slot = ChannelSlot::Delivered;
                Some((dst, value))
            }
            ChannelSlot::Receiver(_) | ChannelSlot::Delivered => {
                panic!("duplicate receive on channel {id}")
            }
        }
    }
}

impl Spawn<64, ComponentMetadata> for State {
    fn spawn<D: Dispatch<Metadata = ComponentMetadata>>(
        &mut self,
        target: U<64>,
        inputs: &[u64],
        outputs: &[Port],
        dispatcher: &mut D,
    ) {
        let [address] = target.words();
        // This program uses identity routing for its logical call addresses.
        let component = usize::try_from(address).unwrap();
        self.reserve_channels(dispatcher.metadata(component));
        dispatcher.dispatch(component, inputs, outputs);
    }
}

#[advice(stateful)]
pub fn allocate_channel<S: Exchange>(state: &mut S) -> u64 {
    state.allocate_channel()
}

#[advice(stateful)]
pub fn publish<S: Exchange + Deliver>(state: &mut S, id: u64, value: u64) {
    if let Some(dst) = state.publish(id, value) {
        state.deliver(&dst, value);
    }
}
#[advice(stateful)]
pub fn subscribe<S: Exchange + Deliver>(state: &mut S, id: u64, dst: Destination<u64>) {
    if let Some((dst, value)) = state.subscribe(id, dst) {
        state.deliver(&dst, value);
    }
}
