//! Program-specific routing, message delivery and permutation constraints.
use rcs::dsl::build::*;
use std::collections::BTreeMap;

// One domain for each tuple schema. Addresses are part of the tuple.
pub const CALL_2: usize = 0;
pub const CALL_3: usize = 1;
pub const MESSAGE: usize = 2;

#[builder_extension]
pub trait Communication: Config + Sized {
    fn call(b: &mut Builder<Self>, target: AffineUN, args: &[AffineUN]);
    fn accept(b: &mut Builder<Self>, target: AffineUN, args: &[AffineUN]);
    fn send(b: &mut Builder<Self>, channel: AffineUN, value: AffineUN);
    fn receive(b: &mut Builder<Self>, channel: AffineUN) -> AffineUN;
}

impl Communication for () {
    fn call(b: &mut Builder<Self>, target: AffineUN, args: &[AffineUN]) {
        match *args {
            [a, b0] => {
                let tuple = [target, a, b0];
                call_two::apply(b, tuple);
                b.left(CALL_2, &tuple);
            }
            [a, b0, c] => {
                let tuple = [target, a, b0, c];
                call_three::apply(b, tuple);
                b.left(CALL_3, &tuple);
            }
            _ => panic!("unsupported call arity"),
        }
    }
    fn accept(b: &mut Builder<Self>, target: AffineUN, args: &[AffineUN]) {
        match *args {
            [a, b0] => {
                let tuple = [target, a, b0];
                accept_two::apply(b, tuple);
                b.right(CALL_2, &tuple);
            }
            [a, b0, c] => {
                let tuple = [target, a, b0, c];
                accept_three::apply(b, tuple);
                b.right(CALL_3, &tuple);
            }
            _ => panic!("unsupported call arity"),
        }
    }
    fn send(b: &mut Builder<Self>, channel: AffineUN, value: AffineUN) {
        publish::apply(b, [channel, value]);
        b.left(MESSAGE, &[channel, value]);
    }
    fn receive(b: &mut Builder<Self>, channel: AffineUN) -> AffineUN {
        let [value] = subscribe::apply(b, [channel]);
        b.right(MESSAGE, &[channel, value]);
        value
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
    channels: BTreeMap<u64, Unmatched>,
}

#[state_extension]
pub trait Exchange {
    fn accepted(&mut self, target: u64, args: &[u64]);
    fn publish(&mut self, id: u64, value: u64);
    fn subscribe(&mut self, id: u64) -> Pending<u64>;
}

impl Exchange for State {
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
pub fn call_two<S: SpawnExt<6>>(state: &mut S, target: U<6>, a: u64, b: u64) {
    state.spawn(target, &[a, b], &[]);
}
#[advice(stateful)]
pub fn call_three<S: SpawnExt<6>>(state: &mut S, target: U<6>, a: u64, b: u64, c: u64) {
    state.spawn(target, &[a, b, c], &[]);
}
#[advice(stateful)]
pub fn accept_two<S: Exchange>(state: &mut S, target: u64, a: u64, b: u64) {
    state.accepted(target, &[a, b]);
}
#[advice(stateful)]
pub fn accept_three<S: Exchange>(state: &mut S, target: u64, a: u64, b: u64, c: u64) {
    state.accepted(target, &[a, b, c]);
}
#[advice(stateful)]
pub fn publish<S: Exchange>(state: &mut S, id: u64, value: u64) {
    state.publish(id, value);
}
#[advice(stateful)]
pub fn subscribe<S: Exchange>(state: &mut S, id: u64) -> Pending<u64> {
    state.subscribe(id)
}
