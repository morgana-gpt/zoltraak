//! EIP-7685 commits to SHA-256 digests of nonempty request types, in
//! ascending type order. Read EIP-6110 events only from the post-rollback
//! log list. The other two streams come directly from paid system output.
use super::*;
use crate::{
    Bits, Context, MemoryRange,
    bytes::stream::PaidBytes,
    bytes::swap_bytes,
    clocked,
    precompile::digest::{self, sha},
};
use rcs::dsl::build::Lanes;
component_registry!(pub REQUESTS:[events,events_done,read_output,output_done]);

pub const DEPOSIT: [u64; 3] = [0x9cbe05303d7705fa, 0x219ab540356cbb83, 0];
pub const TOPIC: [u64; 4] = [
    0xa790803be39038c5,
    0xe7e1ee912fc0889a,
    0xafea4e5cd82d4049,
    0x649bbc62d0e31342,
];

fn init(b: &mut Builder<impl Config>) -> Wire {
    let words = sha::IV.map(|x| b.constant(32, &[x as u64]));
    join_words(b, &words)
}

fn compress<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    state: Wire,
    data: Wire,
) -> Wire {
    call.call_tail_only(id!(sha::compress), &[state, data], [256])[0]
}

// The type-0 prefix is one byte. Each deposit is exactly three SHA
// blocks, so exactly one byte stays buffered across every transaction.
#[derive(Clone, Copy)]
pub struct Deposits {
    pub(crate) state: Wire,
    pub(crate) tail: Wire,
    pub(crate) count: Wire,
}

#[derive(Clone, Copy)]
pub struct Request {
    pub(crate) present: Wire,
    pub(crate) raw: Wire,
}

impl Deposits {
    pub fn new(b: &mut Builder<impl Config>) -> Self {
        Self {
            state: init(b),
            tail: zero(b, 8),
            count: zero(b, 32),
        }
    }

    pub fn collect(&mut self, ctx: &mut Context<impl CallConvention>) {
        let n = ctx.log_count();
        let empty = is_zero(ctx.b, n);
        if !ctx.b.branch(empty) {
            let [a, c, d] = ctx.hot.registers(ctx.b).wires();
            let first = zero(ctx.b, 32);
            [self.state, self.tail, self.count] = ctx.call_clocked(
                id!(events),
                &[a, c, d, first, n, self.state, self.tail, self.count],
                [256, 8, 32],
            );
        }
    }

    pub fn finish(self, ctx: &mut Context<impl CallConvention>) -> Request {
        let b = &mut *ctx.b;
        let empty = is_zero(b, self.count);
        let present = b.apply(not, empty);
        let n = b.apply(zero_ext_high, (self.count, 64));
        let low = b.apply(shift_up, (n, 6));
        let high = b.apply(shift_up, (n, 7));
        let bytes = checked_add(b, low, high);
        let total = bump(b, bytes);
        let bits = b.apply(shift_up, (total, 3));
        let len = b.apply(digest::swap64, bits);
        let marker = b.constant(8, &[0x80]);
        let padding = zero(b, 432);
        let block = join_words(b, &[self.tail, marker, padding, len]);
        let state = compress(ctx, self.state, block);
        Request {
            present,
            raw: digest::sha_bytes(ctx.b, state),
        }
    }
}

fn payload(ctx: &mut Context<impl Config>, index: Wire) -> Option<Wire> {
    let first = zero(ctx.b, 32);
    let contract = ctx.b.constant(160, &DEPOSIT);
    let log = ctx.log_at(index);
    let (emitter, topics, len) = (log.emitter(), log.topic_count(), log.byte_len());
    let from = equals(ctx.b, emitter, contract);
    let none = is_zero(ctx.b, topics);
    let topic = ctx.b.apply(not, none);
    let candidate = ctx.b.and(from, topic);
    if !ctx.b.branch(candidate) {
        return None;
    }
    let actual = ctx.log_at(index).topic(first);
    let expected = ctx.b.constant(256, &TOPIC);
    let matches = equals(ctx.b, actual, expected);
    if !ctx.b.branch(matches) {
        return None;
    }
    let size = ctx.b.constant(26, &[576]);
    assert_equal(ctx.b, len, size);
    let positions: [Wire; 18] = std::array::from_fn(|i| ctx.b.constant(32, &[i as u64]));
    let mut log = ctx.log_at(index);
    let data = positions.map(|i| log.data_word(i));
    for (i, value) in [
        (0, 160),
        (1, 256),
        (2, 320),
        (3, 384),
        (4, 512),
        (5, 48),
        (8, 32),
        (10, 8),
        (12, 96),
        (16, 8),
    ] {
        let expected = ctx.b.constant(256, &[value, 0, 0, 0]);
        let actual = ctx.b.apply(swap_bytes, data[i]);
        assert_equal(ctx.b, actual, expected);
    }
    let key = ctx.b.apply(split, (data[7], 128)).0;
    let amount = ctx.b.apply(split, (data[11], 64)).0;
    let ordinal = ctx.b.apply(split, (data[17], 64)).0;
    Some(join_words(
        ctx.b,
        &[
            data[6], key, data[9], amount, data[13], data[14], data[15], ordinal,
        ],
    ))
}

const EVENTS: [usize; 10] = [64, 64, 59, 32, 32, 256, 8, 32, 64, 40];
#[component(wtns_inputs=EVENTS)]
pub fn events(b: &mut Builder) {
    let [a, c, d, i, n, mut state, mut tail, mut count] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let event = call.with_memory([a, c, d], |ctx| payload(ctx, i));
    if let Some(data) = event {
        let mut bytes = call.b.apply(join, (tail, data));
        for _ in 0..3 {
            let (block, rest) = call.b.apply(split, (bytes, 512));
            state = compress(&mut call, state, block);
            bytes = rest;
        }
        tail = bytes;
        count = bump(call.b, count);
    }
    let next = bump(call.b, i);
    let (_, more) = overflowing_sub(call.b, next, n);
    let args = [a, c, d, next, n, state, tail, count];
    call.finish_loop(more, &args, (id!(events_done), &args), [256, 8, 32]);
}

#[component(wtns_inputs=EVENTS)]
pub fn events_done(b: &mut Builder) {
    let out = [5, 6, 7].map(|i| b.wtns_input(i));
    Clocked::receive(b).reply(out);
}

impl Request {
    /// Hash a type-1 or type-2 return before retiring its system frame.
    pub fn system(
        ctx: &mut Context<impl CallConvention>,
        kind: u8,
        output: Option<MemoryRange>,
    ) -> Self {
        assert!(matches!(kind, 1 | 2));
        let empty = zero(ctx.b, 26);
        let output = output.unwrap_or_else(|| ctx.paid_range(empty, empty));
        let bytes = PaidBytes::new(ctx, output);
        let present = bytes.left.is_zero(ctx.b).not(ctx.b);
        let one = ctx.b.literal(1);
        let total = bytes.left.checked_add(ctx.b, one);
        let iv = init(ctx.b);
        let input = Output {
            bytes,
            total,
            index: ctx.b.literal(0),
            tail: ctx.b.literal(kind.into()),
            state: ctx.b.typed(iv),
        };
        let state: Bits<256> = ctx.call_record(id!(read_output), input);
        Request {
            present: present.untyped(),
            raw: digest::sha_bytes(ctx.b, state.untyped()),
        }
    }
}

// SHA-256 consumes the type byte followed by the system output. Carry the
// last byte across 64-byte blocks and include the type in the padded length.
#[derive(Lanes)]
struct Output {
    bytes: PaidBytes,
    total: Bits<26>,
    index: Bits<21>,
    tail: Bits<8>,
    state: Bits<256>,
}

#[component(wtns_inputs = clocked::<Output>())]
pub fn read_output(b: &mut Builder) {
    let (mut call, mut output) = Clocked::receive_record::<Output>(b);
    let mut data = output.tail.untyped();
    for _ in 0..2 {
        let empty = output.bytes.left.is_zero(call.b);
        let word = if call.b.branch(empty.untyped()) {
            zero(call.b, 256)
        } else {
            output.bytes.take(&mut call).word()
        };
        data = call.b.apply(join, (data, word));
    }
    let (block, tail) = call.b.apply(split, (data, 512));
    output.tail = call.b.typed(tail);
    let sha = call.b.constant(1, &[1]);
    let (block, more) = digest::pad(
        call.b,
        block,
        sha,
        output.total.untyped(),
        output.index.untyped(),
    );
    let state = compress(&mut call, output.state.untyped(), block);
    output.state = call.b.typed(state);
    let one = call.b.literal(1);
    output.index = output.index.checked_add(call.b, one);
    let more = call.b.typed(more);
    call.finish_record::<Bits<256>>(more, output, id!(output_done));
}

#[component(wtns_inputs = clocked::<Output>())]
pub fn output_done(b: &mut Builder) {
    let (call, output) = Clocked::receive_record::<Output>(b);
    let none = call.b.literal(0);
    output.bytes.left.assert_equal(call.b, none);
    call.reply([output.state.untyped()]);
}

/// SHA-256 over zero to three serialized digests. Absent types contribute
/// no bytes. Return an EVM word ready to compare with requests_hash.
pub fn root(ctx: &mut Context<impl CallConvention>, items: [Request; 3]) -> Wire {
    let b = &mut *ctx.b;
    let mut count = zero(b, 2);
    let mut data = zero(b, 768);
    let zero_word = zero(b, 256);
    for item in items {
        let word = select(b, item.present, item.raw, zero_word);
        let wide = b.apply(zero_ext_high, (word, 768));
        let shift = b.apply(zero_ext_low, (count, 10));
        let shifted = shl(b, wide, shift);
        data = b.apply(xor, (data, shifted));
        let delta = b.apply(zero_ext_high, (item.present, 2));
        count = checked_add(b, count, delta);
    }
    let len = b.apply(zero_ext_low, (count, 7));
    let len = b.apply(zero_ext_high, (len, 26));
    let (first, rest) = b.apply(split, (data, 512));
    let sha = b.constant(1, &[1]);
    let start = zero(b, 21);
    let (block, more) = digest::pad(b, first, sha, len, start);
    let iv = init(b);
    let mut hash = compress(ctx, iv, block);
    if ctx.b.branch(more) {
        let next = bump(ctx.b, start);
        let tail = ctx.b.apply(zero_ext_high, (rest, 512));
        let (block, more) = digest::pad(ctx.b, tail, sha, len, next);
        let done = zero(ctx.b, 1);
        assert_equal(ctx.b, more, done);
        hash = compress(ctx, hash, block);
    }
    let bytes = digest::sha_bytes(ctx.b, hash);
    ctx.b.apply(swap_bytes, bytes)
}
