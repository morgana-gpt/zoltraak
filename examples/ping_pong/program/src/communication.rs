//! Program-specific routing, message delivery and permutation constraints.
use rcs::dsl::build::*;
use std::collections::BTreeMap;

// The high bit separates messages from calls. Calls encode their length
// so that appending zero arguments cannot alias a shorter call.
fn call_tuple(b: &mut Builder<()>, tuple: &[AffineUN]) -> Vec<AffineUN> {
    let header = b.constant(6, &[tuple.len() as u64]);
    [&[header][..], tuple].concat()
}

fn message_header(b: &mut Builder<()>, slot: Slot, direction: Direction) -> AffineUN {
    let endpoint = b.slot(slot, direction, &[6]);
    let address = ((endpoint.component as u128) << b.slot_bits()) | endpoint.id as u128;
    assert!(address < 1 << 63);
    b.constant(6, &[(1 << 63) | address as u64])
}

/// A channel ID can be forwarded as a normal 64-bit call argument.
#[derive(Clone, Copy)]
pub struct Channel(AffineUN);

impl Channel {
    pub fn from_id(id: AffineUN) -> Self {
        assert_eq!(id.n(), 6, "channel IDs must be 64 bits");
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

impl Communication for () {
    fn new_channel(b: &mut Builder<Self>) -> Channel {
        let [id] = allocate_channel::apply(b, []);
        Channel::from_id(id)
    }
    fn call<const N: usize>(b: &mut Builder<Self>, tuple: [AffineUN; N]) {
        register(b, tuple, concat!(module_path!(), "::Call"));
        let packed = call_tuple(b, &tuple);
        b.left(&packed);
    }
    fn accept<const N: usize>(b: &mut Builder<Self>, tuple: [AffineUN; N]) {
        register(b, tuple, concat!(module_path!(), "::Accept"));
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
        let header = message_header(b, slot, Direction::Receive);
        b.right(&[header, channel.id(), value]);
        value
    }
}

// Use the same static adapter ABI as #[advice]. WGC supplies one array
// element per lane, so Rust infers N at each generated invocation.
fn register<const N: usize>(b: &mut Builder<()>, tuple: [AffineUN; N], path: &'static str) {
    assert!(N > 0, "a call tuple needs an address");
    b.advise(
        Advice {
            path,
            stateful: true,
            widths: vec![],
        },
        tuple,
        [6; N],
        [],
    );
}

pub struct Call;
impl Call {
    pub fn invoke<S: SpawnExt<6>, const N: usize>(
        state: &mut S,
        tuple: [&[u64]; N],
        _: [&mut [u64]; 0],
    ) {
        let words = tuple.map(decode_advice::<u64>);
        state.spawn(U::from_words([words[0]]), &words[1..], &[]);
    }
}

pub struct Accept;
impl Accept {
    pub fn invoke<S: Exchange, const N: usize>(
        state: &mut S,
        tuple: [&[u64]; N],
        _: [&mut [u64]; 0],
    ) {
        let words = tuple.map(decode_advice::<u64>);
        state.accepted(words[0], &words[1..]);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Call(u64, Vec<u64>),
    Accept(u64, Vec<u64>),
    Send(u64, u64),
    Receive(u64, u64),
}

enum Unmatched {
    Value(u64),
    Receiver(Sender<u64>),
}

#[derive(Default)]
pub struct State {
    pub trace: Vec<Event>,
    last_channel: u64,
    channels: BTreeMap<u64, Unmatched>,
}

#[state_extension]
pub trait Exchange {
    fn allocate_channel(&mut self) -> u64;
    fn accepted(&mut self, target: u64, args: &[u64]);
    fn publish(&mut self, id: u64, value: u64);
    fn subscribe(&mut self, id: u64) -> Pending<u64>;
}

impl Exchange for State {
    // Fresh for honest WG1 execution only. The permutation constraints
    // currently bind uses of these IDs without proving their uniqueness.
    fn allocate_channel(&mut self) -> u64 {
        self.last_channel = self
            .last_channel
            .checked_add(1)
            .expect("channel IDs exhausted");
        self.last_channel
    }

    fn accepted(&mut self, target: u64, args: &[u64]) {
        self.trace.push(Event::Accept(target, args.to_vec()));
    }

    fn publish(&mut self, id: u64, value: u64) {
        self.trace.push(Event::Send(id, value));
        match self.channels.remove(&id) {
            None => {
                self.channels.insert(id, Unmatched::Value(value));
            }
            Some(Unmatched::Receiver(tx)) => {
                tx.send(value);
                self.trace.push(Event::Receive(id, value));
            }
            Some(Unmatched::Value(_)) => panic!("duplicate send on channel {id}"),
        }
    }

    fn subscribe(&mut self, id: u64) -> Pending<u64> {
        let (tx, rx) = channel();
        match self.channels.remove(&id) {
            None => {
                self.channels.insert(id, Unmatched::Receiver(tx));
            }
            Some(Unmatched::Value(value)) => {
                tx.send(value);
                self.trace.push(Event::Receive(id, value));
            }
            Some(Unmatched::Receiver(_)) => panic!("duplicate receive on channel {id}"),
        }
        rx
    }
}

impl Spawn<6> for State {
    fn spawn<D: Dispatch>(
        &mut self,
        target: U<6>,
        inputs: &[u64],
        outputs: &[Port],
        dispatcher: &mut D,
    ) {
        let [address] = target.words();
        self.trace.push(Event::Call(address, inputs.to_vec()));
        // This program uses identity routing for its logical call addresses.
        dispatcher.dispatch(usize::try_from(address).unwrap(), inputs, outputs);
    }
}

#[advice(stateful)]
pub fn allocate_channel<S: Exchange>(state: &mut S) -> u64 {
    state.allocate_channel()
}

#[advice(stateful)]
pub fn publish<S: Exchange>(state: &mut S, id: u64, value: u64) {
    state.publish(id, value);
}
#[advice(stateful)]
pub fn subscribe<S: Exchange>(state: &mut S, id: u64) -> Pending<u64> {
    state.subscribe(id)
}
