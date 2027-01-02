//! EIP-7685 commits to SHA-256 digests of nonempty request types, in
//! ascending type order. Read EIP-6110 events only from the post-rollback
//! log list. The other two streams come directly from paid system output.
use super::*;
use crate::{
    Context, MemoryRange,
    bytes::stream::PaidBytes,
    bytes::swap_bytes,
    precompile::digest::{self, sha},
};
component_registry!(pub REQUESTS:[events,events_done,read_output,output_done]);

pub const DEPOSIT: [u64; 3] = [0x9cbe05303d7705fa, 0x219ab540356cbb83, 0];
pub const TOPIC: [u64; 4] = [
    0xa790803be39038c5,
    0xe7e1ee912fc0889a,
    0xafea4e5cd82d4049,
    0x649bbc62d0e31342,
];

fn initial_state(b: &mut Builder<impl Config>) -> Bits<256> {
    digest::initial_state(b, sha::IV)
}

// The type-0 prefix is one byte. Each deposit is exactly three SHA
// blocks, so exactly one byte stays buffered across every transaction.
#[derive(Clone, Copy, Lanes)]
pub struct Deposits {
    pub(crate) state: Bits<256>,
    pub(crate) tail: Bits<8>,
    pub(crate) count: Bits<32>,
}

#[derive(Clone, Copy)]
pub struct Request {
    pub(crate) present: Bits<1>,
    pub(crate) raw: Bits<256>,
}

#[derive(Lanes)]
struct Events {
    frame: Registers,
    index: Bits<32>,
    logs: Bits<32>,
    deposits: Deposits,
}

impl Deposits {
    pub fn new(b: &mut Builder<impl Config>) -> Self {
        Self {
            state: initial_state(b),
            tail: b.literal(0),
            count: b.literal(0),
        }
    }

    pub fn collect(&mut self, ctx: &mut Context<impl CallConvention>) {
        let logs = ctx.log_count();
        let logs = ctx.b.typed::<32>(logs);
        if !logs.is_zero(ctx.b).branch(ctx.b) {
            let input = Events {
                frame: ctx.hot.registers(ctx.b),
                index: ctx.b.literal(0),
                logs,
                deposits: *self,
            };
            *self = ctx.call_record(id!(events), input);
        }
    }

    pub fn finish(self, ctx: &mut Context<impl CallConvention>) -> Request {
        let b = &mut *ctx.b;
        let present = self.count.is_zero(b).not(b);
        let n = self.count.zero_extend::<64>(b);
        let low = n.shift_up(b, 6);
        let high = n.shift_up(b, 7);
        let bytes = low.checked_add(b, high);
        let total = bytes.checked_increment(b);
        let bits = total.shift_up(b, 3);
        let len = b.apply(digest::swap64, bits.untyped());
        let marker = b.constant(8, &[0x80]);
        let padding = zero(b, 432);
        let block = join_words(b, &[self.tail.untyped(), marker, padding, len]);
        let block = b.typed(block);
        let state = digest::sha_block(ctx, self.state, block);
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

#[component(wtns_inputs=clocked::<Events>())]
pub fn events(b: &mut Builder) {
    let (mut call, mut input) = Clocked::receive_record::<Events>(b);
    let event = call.with_memory(input.frame, |ctx| payload(ctx, input.index.untyped()));
    if let Some(data) = event {
        let deposits = &mut input.deposits;
        let mut bytes = call.b.apply(join, (deposits.tail.untyped(), data));
        for _ in 0..3 {
            let (block, rest) = call.b.apply(split, (bytes, 512));
            let block = call.b.typed(block);
            deposits.state = digest::sha_block(&mut call, deposits.state, block);
            bytes = rest;
        }
        deposits.tail = call.b.typed(bytes);
        deposits.count = deposits.count.checked_increment(call.b);
    }
    input.index = input.index.checked_increment(call.b);
    let (_, more) = input.index.overflowing_sub(call.b, input.logs);
    call.finish_record::<Deposits>(more, input, id!(events_done));
}

#[component(wtns_inputs=clocked::<Events>())]
pub fn events_done(b: &mut Builder) {
    let (call, input) = Clocked::receive_record::<Events>(b);
    call.reply_record(input.deposits);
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
        let total = bytes.left.checked_increment(ctx.b);
        let iv = initial_state(ctx.b);
        let input = Output {
            bytes,
            total,
            index: ctx.b.literal(0),
            tail: ctx.b.literal(kind.into()),
            state: iv,
        };
        let state: Bits<256> = ctx.call_record(id!(read_output), input);
        Request {
            present,
            raw: digest::sha_bytes(ctx.b, state),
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
        let word = if empty.branch(call.b) {
            zero(call.b, 256)
        } else {
            output.bytes.take(&mut call).word()
        };
        data = call.b.apply(join, (data, word));
    }
    let (block, tail) = call.b.apply(split, (data, 512));
    output.tail = call.b.typed(tail);
    let sha = call.b.literal(1);
    let block = call.b.typed(block);
    let (block, more) = digest::pad(call.b, block, sha, output.total, output.index);
    output.state = digest::sha_block(&mut call, output.state, block);
    output.index = output.index.checked_increment(call.b);
    call.finish_record::<Bits<256>>(more, output, id!(output_done));
}

#[component(wtns_inputs = clocked::<Output>())]
pub fn output_done(b: &mut Builder) {
    let (call, output) = Clocked::receive_record::<Output>(b);
    let none = call.b.literal(0);
    output.bytes.left.assert_equal(call.b, none);
    call.reply_record(output.state);
}

/// SHA-256 over zero to three serialized digests. Absent types contribute
/// no bytes. Return an EVM word ready to compare with requests_hash.
pub fn root(ctx: &mut Context<impl CallConvention>, items: [Request; 3]) -> Wire {
    let b = &mut *ctx.b;
    let mut count = b.literal::<2>(0);
    let mut data = b.literal::<768>(0);
    let zero_word = b.literal(0);
    for item in items {
        let word = item.present.select(b, item.raw, zero_word);
        let wide = word.zero_extend::<768>(b);
        let shift = count.pad_low::<10>(b);
        let shifted = shl(b, wide.untyped(), shift.untyped());
        data = data.xor(b, b.typed(shifted));
        let delta = item.present.zero_extend(b);
        count = count.checked_add(b, delta);
    }
    let len = count.pad_low::<7>(b).zero_extend(b);
    let (first, rest) = data.split::<512, 256>(b);
    let sha = b.literal(1);
    let start = b.literal(0);
    let (block, more) = digest::pad(b, first, sha, len, start);
    let iv = initial_state(b);
    let mut hash = digest::sha_block(ctx, iv, block);
    if more.branch(ctx.b) {
        let next = start.checked_increment(ctx.b);
        let tail = rest.zero_extend(ctx.b);
        let (block, more) = digest::pad(ctx.b, tail, sha, len, next);
        let done = ctx.b.literal(0);
        more.assert_equal(ctx.b, done);
        hash = digest::sha_block(ctx, hash, block);
    }
    let bytes = digest::sha_bytes(ctx.b, hash);
    ctx.b.apply(swap_bytes, bytes.untyped())
}
