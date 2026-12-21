//! Exercise the same generated codecs used by WG1, including private types.
use rcs::dsl::build::{
    AdviceValue, Builder, Config, HasComponentId, HasSpawnId, Spawn, U, advice, component,
    component_registry,
};

struct Ticket(u16);
impl AdviceValue for Ticket {
    const N: usize = 4;
    fn decode(words: &[u64]) -> Self {
        Self(!u16::decode(words))
    }
    fn encode(self, words: &mut [u64]) {
        (!self.0).encode(words)
    }
}

type Alias = Ticket;
#[advice(pure)]
fn pair(x: &Alias, y: Ticket) -> [Ticket; 2] {
    [y, Ticket(x.0.wrapping_add(1))]
}
#[advice(pure)]
fn lanes(x: U<8>, y: U<2>) -> (U<8>, U<2>, Ticket) {
    (x << 65, !y, Ticket(12))
}

#[test]
fn custom_values_preserve_ownership_and_encoding() {
    let mut b = Builder::new(&(), &[4, 4, 8, 2]);
    let args = [b.input(0), b.input(1)];
    let results = pair::apply(&mut b, args);
    assert_eq!(results.map(|x| x.n()), [4, 4]);
    let (mut a, mut c) = ([0], [0]);
    pair::invoke([&[100], &[200]], [&mut a, &mut c]);
    assert_eq!((a, c), ([200], [99]));

    let args = [b.input(2), b.input(3)];
    assert_eq!(lanes::apply(&mut b, args).map(|x| x.n()), [8, 2, 4]);
    let mut big = [0; 4];
    lanes::invoke([&[1, 2, 3, 4], &[5]], [&mut big, &mut a, &mut c]);
    assert_eq!(big, [0, 2, 4, 6]);
    assert_eq!(a, [10]);
    assert_eq!(c, [u64::from(!12u16)]);
}

struct TestConfig(usize);
impl HasComponentId for TestConfig {
    fn component_id_n(&self) -> usize {
        self.0
    }
}
impl Config for TestConfig {}

struct TestState;
impl HasSpawnId for TestState {
    type ComponentId = Ticket;
}
impl Spawn for TestState {
    fn spawn(&mut self, _: Ticket, _: &[u64], _: &mut [u64]) {
        unreachable!()
    }
}
#[advice(stateful)]
fn echo<T: Spawn>(_: &mut T, x: T::ComponentId) -> <T as HasSpawnId>::ComponentId {
    x
}
#[test]
fn associated_id_on_both_sides() {
    let mut b = Builder::new(&TestConfig(Ticket::N), &[4]);
    let arg = b.input(0);
    let [x] = echo::apply(&mut b, [arg]);
    assert_eq!(x.n(), 4);
    let mut out = [0];
    echo::invoke(&mut TestState, [&[7]], [&mut out]);
    assert_eq!(out, [7]);
}

#[component(inputs=[])]
fn a0(_: &mut Builder) {}
#[component(inputs=[])]
fn a1(_: &mut Builder) {}
#[component(inputs=[])]
fn a2(_: &mut Builder) {}
#[test]
fn reject_registry_overflow_before_linking() {
    let cfg = &TestConfig(bool::N);
    assert!(
        component_registry!(a0, a1,)
            .target(a0::ID)
            .build(cfg)
            .is_ok()
    );
    assert!(
        component_registry!(a0, a1, a2,)
            .target(a0::ID)
            .build(cfg)
            .is_err()
    );
}

#[test]
#[should_panic(expected = "nonzero advice padding")]
fn reject_out_of_range_input() {
    pair::invoke([&[65536], &[0]], [&mut [0], &mut [0]]);
}

struct Invalid;
impl AdviceValue for Invalid {
    const N: usize = 0;
    fn decode(_: &[u64]) -> Self {
        Self
    }
    fn encode(self, words: &mut [u64]) {
        words[0] = 2;
    }
}

#[advice(pure)]
fn malformed() -> Invalid {
    Invalid
}

#[test]
#[should_panic(expected = "nonzero advice padding")]
fn reject_bad_custom_encoding() {
    malformed::invoke([], [&mut [0]]);
}
