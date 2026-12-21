//! Exercise the same generated codecs used by WG1, including private types.
use rcs::dsl::build::{
    AdviceValue, Builder, Config, Port, SpawnExt, U, advice, channel, component,
    component_registry, uint,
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

struct TestConfig<const N: usize>;
impl<const N: usize> Config for TestConfig<N> {
    const COMPONENT_ID_N: usize = N;
    const FIELD_BITS: usize = 128;
}

struct TestState;
impl<const N: usize> SpawnExt<N> for TestState
where
    uint::Width<N>: uint::Storage,
{
    fn spawn(&mut self, _: U<N>, _: &[Port], _: &[Port]) {
        unreachable!()
    }
}

#[advice(stateful, config = C: Config)]
fn echo<T: SpawnExt<N>, const N: usize>(_: &mut T, #[width(C::COMPONENT_ID_N)] x: U<N>) -> U<N> {
    x
}

#[test]
fn component_ids_follow_the_configured_width() {
    fn check<const N: usize>() {
        let mut b = Builder::new(&TestConfig::<N>, &[N]);
        let arg = b.input(0);
        let [x] = echo::apply(&mut b, [arg]);
        assert_eq!(x.n(), N);
    }
    check::<0>();
    check::<4>();
    check::<7>();
    let mut out = [0; 2];
    echo::invoke::<7, _>(&mut TestState, [&[7, 11]], [&mut out]);
    assert_eq!(out, [7, 11]);
}

#[test]
#[should_panic(expected = "advice argument width for echo input 0")]
fn reject_wrong_component_id_width_during_build() {
    let mut b = Builder::new(&TestConfig::<4>, &[6]);
    let arg = b.input(0);
    echo::apply(&mut b, [arg]);
}

#[advice(pure)]
fn fold<const N: usize, const M: usize>(x: &U<N>, y: U<N>, z: U<M>) -> (U<{ N - 1 }>, U<M>) {
    ((*x ^ y).low(), z)
}

#[test]
fn specialize_multiple_widths_and_derived_outputs() {
    let mut b = Builder::new(&(), &[7, 7, 3]);
    let args = [b.input(0), b.input(1), b.input(2)];
    assert_eq!(fold::apply(&mut b, args).map(|x| x.n()), [6, 3]);
    let (mut lo, mut z) = ([0], [0]);
    fold::invoke::<7, 3, 6>([&[5, 8], &[3, 2], &[19]], [&mut lo, &mut z]);
    assert_eq!((lo, z), ([6], [19]));
}

#[test]
#[should_panic(expected = "advice argument width")]
fn reject_conflicting_width_bindings() {
    let mut b = Builder::new(&(), &[6, 7, 3]);
    let args = [b.input(0), b.input(1), b.input(2)];
    fold::apply(&mut b, args);
}

#[test]
#[should_panic(expected = "invalid width arithmetic")]
fn reject_underflow_in_result_width() {
    let mut b = Builder::new(&(), &[0]);
    let x = b.input(0);
    fold::apply(&mut b, [x; 3]);
}

#[component(inputs=[])]
fn a0(_: &mut Builder) {}
#[component(inputs=[])]
fn a1(_: &mut Builder) {}
#[component(inputs=[])]
fn a2(_: &mut Builder) {}
#[test]
fn reject_registry_overflow_before_linking() {
    let cfg = &TestConfig::<{ bool::N }>;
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

#[component(inputs = [7, 6, 3])]
fn mixed_widths(b: &mut Builder) {
    let [wide, narrow, tag] = [b.input(0), b.input(1), b.input(2)];
    let [a, x] = fold::apply(b, [wide, wide, tag]);
    let [c, y] = fold::apply(b, [narrow, narrow, tag]);
    b.outputs(&[a, x, c, y]);
}

#[test]
fn wg1_specializes_each_call_site_independently() {
    let program = component_registry!(mixed_widths,)
        .target(mixed_widths::ID)
        .build(&())
        .unwrap();
    let code = program.emit_wg1();
    assert!(code.contains("::fold::invoke::<7,3,6>("));
    assert!(code.contains("::fold::invoke::<6,3,5>("));
}

#[test]
fn reject_unsupported_id_lanes_before_wg1() {
    let registry = component_registry!(a0,);
    assert!(
        registry
            .target(a0::ID)
            .build(&TestConfig::<{ uint::MAX_N + 1 }>)
            .is_err()
    );
}

trait RamConfig {
    const ADDRESS_N: usize;
    const WORD_N: usize;
}
impl RamConfig for TestConfig<4> {
    const ADDRESS_N: usize = 3;
    const WORD_N: usize = 6;
}

#[advice(pure, config = Memory: RamConfig)]
fn read_half<const A: usize, const V: usize>(
    #[width(Memory::ADDRESS_N)] _: U<A>,
    #[width(<Memory as RamConfig>::WORD_N - 1)] value: U<V>,
) -> U<V> {
    value
}

#[component(inputs = [C::ADDRESS_N, C::WORD_N - 1])]
fn ram_read<C: RamConfig>(b: &mut Builder<C>) {
    let args = [b.input(0), b.input(1)];
    let [value] = read_half::apply(b, args);
    b.outputs(&[value]);
}

#[test]
fn advice_config_stays_in_the_builder() {
    let program = component_registry!(ram_read,)
        .target(ram_read::ID)
        .build(&TestConfig::<4>)
        .unwrap();
    let code = program.emit_wg1();
    assert!(code.contains("::read_half::invoke::<3,5>("));
    assert!(!code.contains("RamConfig"));
    let mut out = [0];
    read_half::invoke::<3, 5>([&[9], &[42]], [&mut out]);
    assert_eq!(out, [42]);
}

#[test]
#[should_panic(expected = "advice argument width for read_half input 1")]
fn reject_wrong_width_from_program_specific_expression() {
    let mut b = Builder::new(&TestConfig::<4>, &[3, 6]);
    let args = [b.input(0), b.input(1)];
    read_half::apply(&mut b, args);
}

#[test]
fn program_can_translate_a_target_or_answer_without_dispatch() {
    use rcs::dsl::build::{__Execution, Dispatch, Spawn, state_extension};

    #[state_extension]
    trait Counter {
        fn visits(&self) -> usize;
        fn increment(&mut self);
    }

    struct State(usize);
    impl Counter for State {
        fn visits(&self) -> usize {
            self.0
        }
        fn increment(&mut self) {
            self.0 += 1;
        }
    }

    impl Spawn<4> for State {
        fn spawn<D: Dispatch>(
            &mut self,
            target: U<4>,
            inputs: &[Port],
            outputs: &[Port],
            dispatcher: &mut D,
        ) {
            match target.words() {
                [42] => {
                    self.increment();
                    dispatcher.dispatch(1, inputs, outputs)
                }
                [99] => outputs[0].send(17u64),
                _ => panic!("unexpected target"),
            }
        }
    }

    struct Backend;
    impl Dispatch for Backend {
        fn dispatch(&mut self, component: usize, inputs: &[Port], outputs: &[Port]) {
            assert_eq!(component, 1);
            outputs[0].publish(inputs[0].words());
        }
    }

    fn run<T: Counter + SpawnExt<4>>(state: &mut T) {
        state.increment();
        let (tx, rx) = channel::<u64>();
        state.spawn(U::from_words([42]), &[Port::ready(5u64)], &[tx.into()]);
        assert_eq!(rx.get(), Some(5));
        let (tx, rx) = channel::<u64>();
        state.spawn(U::from_words([99]), &[], &[tx.into()]);
        assert_eq!(rx.get(), Some(17));
        assert_eq!(state.visits(), 2);
    }
    run(&mut __Execution {
        state: &mut State(0),
        dispatcher: &mut Backend,
    });
}
