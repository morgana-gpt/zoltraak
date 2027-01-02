//! EIP-152. Only the four-byte round count is big-endian. The eight
//! chaining words, message, counters and result are all little-endian.
use super::*;
use crate::{Clock, TailOnly};
use rcs::dsl::build::{
    Dag, component_registry,
    helpers::{assert_equal, equals, is_zero, zero},
    id,
};

component_registry!(pub BLAKE2: [blake2f, schedule, round, done]);

const IV: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];

// RFC 7693 section 2.7
const SIGMA: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn blake2f<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b));
    b.wtns_return([]);
}

fn run<C: OpcodeRunner>(mut ctx: Context<C>) {
    let len = ctx.calldata().byte_len();
    let size = ctx.b.constant(256, &[213, 0, 0, 0]);
    let valid = equals(ctx.b, len, size);
    if !ctx.b.branch(valid) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let words = ctx
        .input_words::<7>()
        .map(|x| ctx.b.apply(crate::bytes::swap_bytes, x));
    let raw = join_words(ctx.b, &words);
    let input = ctx.b.apply(split, (raw, 213 * 8)).0;
    let (count, body) = ctx.b.apply(split, (input, 32));
    let rounds = ctx.b.apply(digest::swap32, count);
    if !ctx.try_charge(rounds) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let (h, tail) = ctx.b.apply(split, (body, 512));
    let (message, last) = ctx.b.apply(split, (tail, 1024));
    let (counter, flag) = ctx.b.apply(split, (last, 128));
    let (final_bit, high) = ctx.b.apply(split, (flag, 1));
    let valid = is_zero(ctx.b, high);
    if !ctx.b.branch(valid) {
        return C::exit(ctx, Outcome::Fault, None);
    }

    let iv = ctx.b.constant(512, &IV);
    let lo = zero(ctx.b, 256);
    let mask = ctx.b.apply(broadcast, (final_bit, 0, 64));
    let top = zero(ctx.b, 64);
    let param = join_words(ctx.b, &[lo, counter, mask, top]);
    let upper = ctx.b.apply(xor, (iv, param));
    let initial = ctx.b.apply(join, (h, upper));
    let phase = zero(ctx.b, 4);
    let first = target(ctx.b, rounds);
    let [result] = ctx.call_tail_only(first, &[initial, message, phase, rounds], [1024]);
    let (a, c) = ctx.b.apply(split, (result, 512));
    let folded = ctx.b.apply(xor, (a, c));
    let output = ctx.b.apply(xor, (folded, h));
    let (first, second) = ctx.b.apply(split, (output, 256));
    ctx.finish_words([first, second]);
}

fn target(b: &mut Builder<impl Config>, rounds: Wire) -> Wire {
    let empty = is_zero(b, rounds);
    select(b, empty, id!(done), id!(round))
}

const STEP: [usize; 5] = [1024, 1024, 4, 32, 64];

// Split off the affine permutation so all ten orders reuse one mixing
// circuit. A single equality authenticates all four advised phase bits.
#[component(wtns_inputs=[1024,4])]
pub fn schedule(b: &mut Builder) {
    let [m, phase] = std::array::from_fn(|i| b.wtns_input(i));
    let mut n = 0;
    for bit in (0..4).rev() {
        if (n | (1 << bit)) < 10 {
            let flag = b.apply(broadcast, (phase, bit, 1));
            if b.decide(flag) {
                n |= 1 << bit;
            }
        }
    }
    let expected = b.constant(4, &[n as u64]);
    assert_equal(b, phase, expected);
    let next = b.constant(4, &[((n + 1) % 10) as u64]);
    let lanes = lanes(m, b);
    let shuffled = join_words(b, &SIGMA[n].map(|i| lanes[i]));
    b.wtns_return([shuffled, next]);
}

fn lanes(mut state: Wire, b: &mut Builder<impl Config>) -> [Wire; 16] {
    std::array::from_fn(|i| {
        if i == 15 {
            return state;
        }
        let (word, rest) = b.apply(split, (state, 64));
        state = rest;
        word
    })
}

fn xor_rotate(b: &mut Builder<impl Config>, x: Wire, y: Wire, n: usize) -> Wire {
    let d = b.apply(xor, (x, y));
    ror(b, d, n)
}

#[scoped]
fn mix(b: &mut Builder, words: [Wire; 4], x: Wire, y: Wire) -> [Wire; 4] {
    let [mut a, mut w, mut c, mut d] = words;
    for (message, s, t) in [(x, 32, 24), (y, 16, 63)] {
        a = word_sum(b, a, w);
        a = word_sum(b, a, message);
        d = xor_rotate(b, d, a, s);
        c = word_sum(b, c, d);
        w = xor_rotate(b, w, c, t);
    }
    [a, w, c, d]
}

#[component(wtns_inputs=STEP)]
pub fn round(b: &mut Builder) {
    let [state, m, phase, left] = std::array::from_fn(|i| b.wtns_input(i));
    let [shuffled, phase] = b.call_sync(id!(schedule), &[m, phase], [1024, 4]);
    let mut v = lanes(state, b);
    let msg = lanes(shuffled, b);
    for diagonal in 0..2 {
        for col in 0..4 {
            let indices: [usize; 4] = std::array::from_fn(|r| 4 * r + (col + diagonal * r) % 4);
            let i = 8 * diagonal + 2 * col;
            let out = mix(b, indices.map(|j| v[j]), msg[i], msg[i + 1]);
            for (j, value) in indices.into_iter().zip(out) {
                v[j] = value;
            }
        }
    }
    let state = join_words(b, &v);
    let one = b.constant(32, &[1]);
    let remaining = checked_sub(b, left, one);
    let empty = is_zero(b, remaining);
    let again = b.apply(not, empty);
    let next = [state, m, phase, remaining];
    TailOnly::receive(b).finish_loop(again, &next, (id!(done), &next), [1024]);
}

#[component(wtns_inputs=STEP)]
pub fn done(b: &mut Builder) {
    let state = b.wtns_input(0);
    let remaining = b.wtns_input(3);
    let clear = zero(b, 32);
    assert_equal(b, remaining, clear);
    TailOnly::receive(b).reply([state]);
}
