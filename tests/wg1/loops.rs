//! A long countdown exits to a smaller context, then to a larger one.
use evm::{Clock, Clocked, Context, Evm, HOT_WIDTHS, TailOnly};
use rcs::dsl::build::{
    helpers::{overflowing_sub, wrapping_add, wrapping_sub},
    primitives::{not, split},
    *,
};

#[component(wtns_inputs = [16, 65])]
fn countdown(b: &mut Builder) {
    let (n, x) = (b.wtns_input(0), b.wtns_input(1));
    let one = b.constant(16, &[1]);
    let next = wrapping_sub(b, n, one);
    let (_, negative) = b.apply(split, (next, 15));
    let again = b.apply(not, negative);
    let (low, _) = b.apply(split, (x, 1));
    b.finish_loop(again, &[next, x], (id!(expand), &[low]));
}

#[component(wtns_inputs = [1])]
fn expand(b: &mut Builder) {
    let flag = b.wtns_input(0);
    let zero = b.constant(1, &[0]);
    let value = b.constant(65, &[0x1234, 1]);
    b.finish_loop(flag, &[zero], (id!(done), &[value, flag]));
}

#[component(wtns_inputs = [65, 1])]
fn done(b: &mut Builder) {
    b.wtns_return([]);
}

#[advice(ordered)]
pub fn observe<S: Extend<u64>>(state: &mut S, count: U<16>) -> U<16> {
    state.extend(count.words());
    count
}

// The state and result have different widths. The final step returns the
// current accumulator and its low bit, even when the initial count is zero.
#[component(wtns_inputs = [16, 65, 64])]
fn increment(b: &mut Builder) {
    let (n, x) = (b.wtns_input(0), b.wtns_input(1));
    let [seen] = observe::apply(b, [n]);
    let seen = b.to_wtns(seen);
    b.assert_and(n, n, seen);
    let one = b.constant(16, &[1]);
    let (left, empty) = overflowing_sub(b, n, one);
    let again = b.apply(not, empty);
    let unit = b.constant(65, &[1, 0]);
    let next = wrapping_add(b, x, unit);
    TailOnly::receive(b).finish_loop(again, &[left, next], (id!(answer), &[x]), [65, 1]);
}

#[component(wtns_inputs = [65, 64])]
fn answer(b: &mut Builder) {
    let x = b.wtns_input(0);
    let (bit, _) = b.apply(split, (x, 1));
    TailOnly::receive(b).reply([x, bit]);
}

#[component(wtns_inputs = [64, 40])]
fn advance(b: &mut Builder) {
    let mut child = Clocked::receive(b);
    child.fresh_tick();
    child.reply([]);
}

// Advance the clock twice, then run a loop that leaves the step unchanged.
#[component(wtns_inputs = [1, 16, 65, 64, 40])]
fn outer(b: &mut Builder) {
    let [again, n, x] = [0, 1, 2].map(|i| b.wtns_input(i));
    let stop = b.constant(1, &[0]);
    let mut c = Clocked::receive(b);
    c.call_clocked(id!(advance), &[], []);
    c.finish_loop(again, &[stop, n, x], (id!(delegate), &[n, x]), [65, 1]);
}

#[component(wtns_inputs = [16, 65, 64, 40])]
fn delegate(b: &mut Builder) {
    let args = [0, 1].map(|i| b.wtns_input(i));
    Clocked::receive(b).forward(id!(complete), &args, [65, 1]);
}

#[component(wtns_inputs = [16, 65, 64])]
fn start_increment(b: &mut Builder) {
    let args = [0, 1].map(|i| b.wtns_input(i));
    TailOnly::receive(b).forward(id!(increment), &args, [65, 1]);
}

#[component(wtns_inputs = [16, 65, 64, 40])]
fn complete(b: &mut Builder) {
    let args = [0, 1].map(|i| b.wtns_input(i));
    let mut c = Clocked::receive(b);
    let result = c.call_tail_only(id!(start_increment), &args, [65, 1]);
    c.reply(result);
}

#[component(wtns_inputs = HOT_WIDTHS, unconstr_inputs = [16, 65])]
pub fn resume(b: &mut Builder) {
    let [n, x] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let twice = b.constant(1, &[1]);
    let mut ctx = Context::receive(b);
    let [value, bit] = ctx.call_clocked(id!(outer), &[twice, n, x], [65, 1]);
    let time = ctx.fresh_tick();
    let total = wrapping_add(ctx.b, value, x);
    ctx.b.wtns_return([]);
    ctx.b.unconstr_return([total, bit, time]);
}

// Only the narrowed result is live in WG2. The flag selects the path in
// WG1 and the last tuple field is unused in both passes.
#[advice(recorded)]
pub fn narrow<const N: usize, const M: usize>(x: &U<N>, flag: U<M>) -> (U<{ N - 1 }>, U<M>, U<N>) {
    ((!*x).low(), flag, *x)
}

#[advice(recorded)]
pub fn marker() -> u64 {
    13
}

#[component(unconstr_inputs = [130, 1])]
pub fn recorded_path(b: &mut Builder) {
    let args = [b.unconstr_input(0), b.unconstr_input(1)];
    let [word, flag, _] = narrow::apply(b, args);
    if b.decide(flag) {
        b.to_wtns(word);
    } else {
        let [mark] = marker::apply(b, []);
        b.to_wtns(mark);
    }
    b.unconstr_return([word]);
}

component_registry!(pub STEPS: [countdown, expand, done, resume, increment, answer, advance, outer, delegate, complete, start_increment, recorded_path]);

pub struct Target;
impl Program for Target {
    type State = Vec<u64>;
    type Config = Evm;
    type Inputs = [u64; 3];
    fn build() -> BuiltProgram {
        STEPS.target(countdown::ID).build(&Evm).unwrap()
    }
    fn inputs() -> Self::Inputs {
        [2, 7, 1]
    }
}
