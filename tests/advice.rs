//! Exercise the same generated codecs used by WG1, including private types.
use rcs::dsl::build::{
    AdviceValue, Builder, Config, Port, SpawnExt, U, advice, component, component_registry, uint,
};

struct Ticket(u16);
impl AdviceValue for Ticket {
    const BITS: usize = 16;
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
fn lanes(x: U<256>, y: U<4>) -> (U<256>, U<4>, Ticket) {
    (x << 65, !y, Ticket(12))
}

#[test]
fn custom_values_preserve_ownership_and_encoding() {
    let mut b = Builder::new(&(), &[16, 16, 256, 4]);
    let args = [b.unconstr_input(0), b.unconstr_input(1)];
    let results = pair::apply(&mut b, args);
    assert_eq!(results.map(|x| x.bits()), [16, 16]);
    let (mut a, mut c) = ([0], [0]);
    pair::invoke([&[100], &[200]], [&mut a, &mut c]);
    assert_eq!((a, c), ([200], [99]));

    let args = [b.unconstr_input(2), b.unconstr_input(3)];
    assert_eq!(lanes::apply(&mut b, args).map(|x| x.bits()), [256, 4, 16]);
    let mut big = [0; 4];
    lanes::invoke([&[1, 2, 3, 4], &[5]], [&mut big, &mut a, &mut c]);
    assert_eq!(big, [0, 2, 4, 6]);
    assert_eq!(a, [10]);
    assert_eq!(c, [u64::from(!12u16)]);
}

struct TestConfig<const N: usize>;
impl<const N: usize> Config for TestConfig<N> {
    type Metadata = ();
    const COMPONENT_ID_BITS: usize = N;
    const FIELD_BITS: usize = 128;
}

struct TestState;
impl<const N: usize> SpawnExt<N> for TestState
where
    uint::Width<N>: uint::Storage,
{
    fn spawn(&mut self, _: U<N>, _: &[u64], _: &[Port]) {
        unreachable!()
    }
}

#[advice(stateful, config = C: Config)]
fn echo<T: SpawnExt<N>, const N: usize>(_: &mut T, #[width(C::COMPONENT_ID_BITS)] x: U<N>) -> U<N> {
    x
}

#[test]
fn component_ids_follow_the_configured_width() {
    fn check<const N: usize>() {
        let mut b = Builder::new(&TestConfig::<N>, &[N]);
        let arg = b.unconstr_input(0);
        let [x] = echo::apply(&mut b, [arg]);
        assert_eq!(x.bits(), N);
    }
    check::<1>();
    check::<16>();
    check::<128>();
    let mut out = [0; 2];
    echo::invoke::<128, _>(&mut TestState, [&[7, 11]], [&mut out]);
    assert_eq!(out, [7, 11]);
}

#[test]
#[should_panic(expected = "advice argument width for echo input 0")]
fn reject_wrong_component_id_width_during_build() {
    let mut b = Builder::new(&TestConfig::<16>, &[64]);
    let arg = b.unconstr_input(0);
    echo::apply(&mut b, [arg]);
}

#[advice(pure)]
fn fold<const N: usize, const M: usize>(x: &U<N>, y: U<N>, z: U<M>) -> (U<{ N / 2 }>, U<M>) {
    ((*x ^ y).low(), z)
}

#[test]
fn specialize_multiple_widths_and_derived_outputs() {
    let mut b = Builder::new(&(), &[128, 128, 8]);
    let args = [
        b.unconstr_input(0),
        b.unconstr_input(1),
        b.unconstr_input(2),
    ];
    assert_eq!(fold::apply(&mut b, args).map(|x| x.bits()), [64, 8]);
    let (mut lo, mut z) = ([0], [0]);
    fold::invoke::<128, 8, 64>([&[5, 8], &[3, 2], &[19]], [&mut lo, &mut z]);
    assert_eq!((lo, z), ([6], [19]));
}

#[test]
#[should_panic(expected = "advice argument width")]
fn reject_conflicting_width_bindings() {
    let mut b = Builder::new(&(), &[64, 128, 8]);
    let args = [
        b.unconstr_input(0),
        b.unconstr_input(1),
        b.unconstr_input(2),
    ];
    fold::apply(&mut b, args);
}

#[test]
#[should_panic(expected = "unsupported U<0>")]
fn reject_zero_result_width() {
    let mut b = Builder::new(&(), &[1]);
    let x = b.unconstr_input(0);
    fold::apply(&mut b, [x; 3]);
}

#[component]
fn a0(_: &mut Builder) {}
#[component]
fn a1(_: &mut Builder) {}
#[component]
fn a2(_: &mut Builder) {}
#[test]
fn reject_registry_overflow_before_linking() {
    let cfg = &TestConfig::<{ bool::BITS }>;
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
fn narrow_advice_inputs_ignore_padding() {
    let (mut a, mut b) = ([0], [0]);
    pair::invoke([&[65536 + 100], &[65536 + 200]], [&mut a, &mut b]);
    assert_eq!((a, b), ([200], [99]));
}

struct Invalid;
impl AdviceValue for Invalid {
    const BITS: usize = 1;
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

#[component(unconstr_inputs = [128, 64, 8])]
fn mixed_widths(b: &mut Builder) {
    let [wide, narrow, tag] = [
        b.unconstr_input(0),
        b.unconstr_input(1),
        b.unconstr_input(2),
    ];
    let [a, x] = fold::apply(b, [wide, wide, tag]);
    let [c, y] = fold::apply(b, [narrow, narrow, tag]);
    b.unconstr_return([a, x, c, y]);
}

#[test]
fn wg1_specializes_each_call_site_independently() {
    let program = component_registry!(mixed_widths,)
        .target(mixed_widths::ID)
        .build(&())
        .unwrap();
    let code = program.emit_wg1();
    assert!(code.contains("::fold::invoke::<128,8,64>("));
    assert!(code.contains("::fold::invoke::<64,8,32>("));
}

#[test]
fn reject_unsupported_id_lanes_before_wg1() {
    let registry = component_registry!(a0,);
    assert!(
        registry
            .target(a0::ID)
            .build(&TestConfig::<{ uint::MAX_BITS + 1 }>)
            .is_err()
    );
}

trait RamConfig: Config {
    const ADDRESS_BITS: usize;
    const WORD_BITS: usize;
}
impl RamConfig for TestConfig<16> {
    const ADDRESS_BITS: usize = 8;
    const WORD_BITS: usize = 64;
}

#[advice(pure, config = Memory: RamConfig)]
fn read_half<const A: usize, const V: usize>(
    #[width(Memory::ADDRESS_BITS)] _: U<A>,
    #[width(<Memory as RamConfig>::WORD_BITS / 2)] value: U<V>,
) -> U<V> {
    value
}

#[component(unconstr_inputs = [C::ADDRESS_BITS, C::WORD_BITS / 2])]
fn ram_read<C: RamConfig>(b: &mut Builder<C>) {
    let args = [b.unconstr_input(0), b.unconstr_input(1)];
    let [value] = read_half::apply(b, args);
    b.unconstr_return([value]);
}

#[test]
fn advice_config_stays_in_the_builder() {
    let program = component_registry!(ram_read,)
        .target(ram_read::ID)
        .build(&TestConfig::<16>)
        .unwrap();
    let code = program.emit_wg1();
    assert!(code.contains("::read_half::invoke::<8,32>("));
    assert!(!code.contains("RamConfig"));
    let mut out = [0];
    read_half::invoke::<8, 32>([&[9], &[42]], [&mut out]);
    assert_eq!(out, [42]);
}

#[test]
#[should_panic(expected = "advice argument width for read_half input 1")]
fn reject_wrong_width_from_program_specific_expression() {
    let mut b = Builder::new(&TestConfig::<16>, &[8, 64]);
    let args = [b.unconstr_input(0), b.unconstr_input(1)];
    read_half::apply(&mut b, args);
}

#[test]
fn program_can_translate_a_target_or_answer_without_dispatch() {
    use rcs::dsl::build::{Dispatch, Spawn, state_extension};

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

    impl Spawn<16> for State {
        fn spawn<D: Dispatch>(
            &mut self,
            target: U<16>,
            inputs: &[u64],
            outputs: &[Port],
            dispatcher: &mut D,
        ) {
            match target.words() {
                [42] => {
                    self.increment();
                    dispatcher.dispatch(1, inputs, outputs)
                }
                [99] => dispatcher.write(outputs[0], |words| words[0] = 17),
                _ => panic!("unexpected target"),
            }
        }
    }

    use zoltraak_witness_runtime::discovery::{Lane, Plan, Scheduler};
    static PLANS: &[Plan] = &[
        Plan {
            input_words: 0,
            normalize: None,
            outputs: &[],
            recorded: &[
                Lane {
                    bits: 64,
                    offset: 0,
                    wake: &[],
                },
                Lane {
                    bits: 64,
                    offset: 1,
                    wake: &[],
                },
            ],
            advice_words: 2,
            joins: &[],
            groups: 1,
        },
        Plan {
            input_words: 1,
            normalize: None,
            outputs: &[64],
            recorded: &[],
            advice_words: 0,
            joins: &[],
            groups: 1,
        },
    ];
    let mut state = State(0);
    let records = Scheduler::run(
        PLANS,
        &[(); 2],
        &mut state,
        0,
        &[],
        &mut [],
        |state, c, _, id| {
            if c == 0 {
                state.increment();
                for (i, target) in [42, 99].into_iter().enumerate() {
                    state.spawn(
                        U::<16>::from_words([target]),
                        &[5],
                        &[state.dispatcher.port(id, i)],
                    );
                }
                assert_eq!(state.visits(), 2);
            } else {
                let x = state.dispatcher.inputs(id)[0];
                state.dispatcher.output(id, 0, 0, &[x]);
            }
        },
    );
    assert_eq!(records[0].advice(), [5, 17]);
    assert_eq!(records.len(), 2);
}

#[advice(stateful)]
fn deferred_pair<const N: usize, S: rcs::dsl::build::Deliver>(
    state: &mut S,
    input: U<N>,
    first: rcs::dsl::build::Destination<U<N>>,
    second: rcs::dsl::build::Destination<U<{ N / 2 }>>,
) {
    state.deliver(first, input);
    state.deliver(second, input.low());
}

#[test]
fn destinations_specialize_like_ordinary_outputs() {
    let mut b = Builder::new(&(), &[64]);
    let x = b.unconstr_input(0);
    let pair = deferred_pair::apply(&mut b, [x]);
    assert_eq!(pair.map(|x| x.bits()), [64, 32]);
}

#[advice(pure)]
fn partial<const N: usize>(v: U<N>) -> U<N> {
    !v
}

#[component(unconstr_inputs = [3, 21, 65, 129])]
fn private_widths(b: &mut Builder) {
    for i in 0..4 {
        let v = b.unconstr_input(i);
        let [result] = partial::apply(b, [v]);
        b.unconstr_return([result]);
    }
}

#[test]
fn private_widths_mask_the_last_limb() {
    let program = component_registry!(private_widths)
        .target(private_widths::ID)
        .build(&())
        .unwrap();
    let code = program.emit_wg1();
    assert_eq!(program.components[0].witness.bits, 0);
    for (i, mask) in [(0, 7), (1, 2097151), (3, 1), (6, 1)] {
        assert!(code.contains(&format!("words[{i}] &= {mask}u64;")));
    }
    let mut out = [0; 3];
    partial::invoke::<129>([&[1, 2, u64::MAX]], [&mut out]);
    assert_eq!(out, [!1, !2, 0]);
    let mut narrow = [0];
    partial::invoke::<21>([&[0]], [&mut narrow]);
    assert_eq!(narrow, [(1 << 21) - 1]);
}

#[test]
fn materializing_a_private_width_preserves_logical_bits() {
    let mut b = Builder::new(&(), &[21]);
    assert_eq!(b.to_wtns(b.unconstr_input(0)).bits(), 21);
    assert_eq!(b.finish().witness.bits, 32);
}
