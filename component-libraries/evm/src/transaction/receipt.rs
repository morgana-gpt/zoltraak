//! Typed receipt encoding from the surviving journal. The first pass sizes
//! the list and builds the bloom. The second streams canonical RLP directly
//! into the indexed trie leaf, with no separate receipt advice.
use super::*;
use crate::{
    Context,
    bytes::stream::take_word,
    bytes::swap_bytes,
    logs::LogPass,
    trie::{index_chunk, ordered::List},
};
use rlp::length_prefix;

component_registry!(pub RECEIPTS:[scan,scanned,emit,emitted,write_data,written,insert,layout]);

pub fn union(b: &mut Builder<impl Config>, a: Wire, c: Wire) -> Wire {
    let both = b.and(a.expect_width(2048), c.expect_width(2048));
    let either = b.apply(xor, (a, c));
    b.apply(xor, (both, either))
}

#[scoped]
fn set_bit(b: &mut Builder, bloom: Wire, pair: Wire) -> Wire {
    // Keccak bytes are low first. Keep the low 11 bits of a big-endian
    // pair, then reverse the byte index for serialized bloom order.
    let (a, c) = b.apply(split, (pair, 8));
    let hi = b.apply(split, (a, 3)).0;
    let (bit, byte) = b.apply(split, (c, 3));
    let byte = b.apply(join, (byte, hi));
    let offset = b.apply(not, byte);
    let index = b.apply(join, (bit, offset));
    let mut mask = b.constant(1, &[1]);
    for i in 0..11 {
        let flag = b.apply(broadcast, (index, i, mask.bits()));
        let high = b.and(mask, flag);
        let low = b.apply(xor, (mask, high));
        mask = b.apply(join, (low, high));
    }
    union(b, bloom, mask)
}

#[derive(Lanes)]
struct BloomInput {
    bloom: Bits<2048>,
    word: Bits<256>,
    len: Bits<6>,
}

#[component(wtns_inputs=BloomInput::widths())]
pub fn insert(b: &mut Builder) {
    let BloomInput { bloom, word, len } = b.input_lanes(0);
    let mut hash = Keccak256::new(b);
    hash.update(b, Chunk { word, len });
    let mut digest = hash.finish(b);
    let mut bloom = bloom.untyped();
    for _ in 0..3 {
        let (pair, rest) = b.apply(split, (digest, 16));
        bloom = set_bit(b, bloom, pair);
        digest = rest;
    }
    b.wtns_return([bloom]);
}

fn bytes(b: &mut Builder<impl Config>, x: Wire) -> Chunk {
    let n = x.bits() / 8;
    let raw = if n < 32 {
        let high = b.apply(zero_ext_low, (x, 256));
        b.apply(swap_bytes, high)
    } else {
        b.apply(swap_bytes, x)
    };
    Chunk {
        word: b.typed(raw),
        len: b.literal(n as u64),
    }
}

#[derive(Lanes)]
struct LogSize {
    topics: Bits<3>,
    bytes: Bits<26>,
    low: Bits<1>,
}

// Only the layout component constructs these RLP prefixes. Keep the
// general Chunk constructor for untrusted bytes separate from this reply.
#[derive(Lanes)]
struct Prefix {
    word: Bits<256>,
    len: Bits<6>,
}

impl From<Chunk> for Prefix {
    fn from(c: Chunk) -> Self {
        Self {
            word: c.word,
            len: c.len,
        }
    }
}
impl From<Prefix> for Chunk {
    fn from(p: Prefix) -> Self {
        Self {
            word: p.word,
            len: p.len,
        }
    }
}

#[derive(Lanes)]
struct LogLayout {
    record: Prefix,
    topics: Prefix,
    data: Prefix,
    total: Bits<32>,
}

// A single byte below 128 contributes no length prefix, including zero.
#[component(wtns_inputs=LogSize::widths())]
pub fn layout(b: &mut Builder) {
    let input: LogSize = b.input_lanes(0);
    let len = input.bytes.zero_extend::<32>(b);
    let count = input.topics.zero_extend::<32>(b);
    let words = count.shift_up(b, 5);
    let topics = words.checked_add(b, count);
    let topic_list = length_prefix(b, topics.untyped(), true);
    let one = b.literal(1);
    let single = len.equals(b, one);
    let bare = single.and(b, input.low);
    let prefix = length_prefix(b, len.untyped(), false);
    let empty = Chunk::literal(b, 0, 0);
    let data = Chunk {
        word: bare.select(b, empty.word, prefix.word),
        len: bare.select(b, empty.len, prefix.len),
    };
    let mut payload = b.constant(32, &[21]);
    for field in [
        topic_list.size(b),
        topics.untyped(),
        data.size(b),
        len.untyped(),
    ] {
        payload = checked_add(b, payload, field);
    }
    let record = length_prefix(b, payload, true);
    let header = record.size(b);
    let total = checked_add(b, header, payload);
    let layout = LogLayout {
        record: record.into(),
        topics: topic_list.into(),
        data: data.into(),
        total: b.typed(total),
    };
    b.wtns_return(layout.into_lanes());
}

struct Entry {
    address: Chunk,
    topics: Vec<Chunk>,
    len: Bits<26>,
    layout: LogLayout,
}

fn read(ctx: &mut Context<impl CallConvention>, index: Wire) -> Entry {
    let (emitter, n, len) = {
        let log = ctx.log_at(index);
        (log.emitter(), log.topic_count(), log.byte_len())
    };
    let address = bytes(ctx.b, emitter);
    let mut topics = Vec::new();
    for i in 0..4 {
        let k = ctx.b.constant(3, &[i]);
        let done = equals(ctx.b, n, k);
        if ctx.b.branch(done) {
            break;
        }
        let pos = ctx.b.constant(32, &[i]);
        let word = ctx.log_at(index).topic(pos);
        topics.push(bytes(ctx.b, word));
    }
    let actual = ctx.b.constant(3, &[topics.len() as u64]);
    assert_equal(ctx.b, n, actual);
    let one = ctx.b.constant(26, &[1]);
    let single = equals(ctx.b, len, one);
    let low = if ctx.b.branch(single) {
        let pos = zero(ctx.b, 32);
        let word = ctx.log_at(index).data_word(pos);
        let high = ctx.b.apply(broadcast, (word, 7, 1));
        ctx.b.apply(not, high)
    } else {
        zero(ctx.b, 1)
    };
    let size = LogSize {
        topics: ctx.b.typed(n),
        bytes: ctx.b.typed(len),
        low: ctx.b.typed(low),
    };
    let len = size.bytes;
    let layout = ctx.b.call_sync_record(id!(layout), size);
    Entry {
        address,
        topics,
        len,
        layout,
    }
}

#[derive(Lanes)]
struct Summary {
    bloom: Bits<2048>,
    total: Bits<32>,
}

type Scan = LogPass<Summary>;
type Emit = LogPass<Keccak256>;

#[component(wtns_inputs=clocked::<Scan>())]
pub fn scan(b: &mut Builder) {
    let (mut call, mut logs) = Clocked::receive_record::<Scan>(b);
    let e = call.with_memory(logs.frame, |ctx| read(ctx, logs.index.untyped()));
    for field in std::iter::once(e.address).chain(e.topics) {
        let input = BloomInput {
            bloom: logs.state.bloom,
            word: field.word,
            len: field.len,
        };
        logs.state.bloom = call.b.call_sync_record(id!(insert), input);
    }
    logs.state.total = logs.state.total.checked_add(call.b, e.layout.total);
    logs.advance(call, id!(scanned));
}

#[component(wtns_inputs=clocked::<Scan>())]
pub fn scanned(b: &mut Builder) {
    let (call, input) = Clocked::receive_record::<Scan>(b);
    call.reply_record(input.state);
}

#[component(wtns_inputs=clocked::<Emit>())]
pub fn emit(b: &mut Builder) {
    let (mut call, mut logs) = Clocked::receive_record::<Emit>(b);
    let e = call.with_memory(logs.frame, |ctx| read(ctx, logs.index.untyped()));
    let address = Chunk::literal(call.b, 0x94, 1);
    for field in [
        e.layout.record.into(),
        address,
        e.address,
        e.layout.topics.into(),
    ] {
        logs.state.update(call.b, field);
    }
    let tag = Chunk::literal(call.b, 0xa0, 1);
    for topic in e.topics {
        logs.state.update(call.b, tag);
        logs.state.update(call.b, topic);
    }
    logs.state.update(call.b, e.layout.data.into());
    if !e.len.is_zero(call.b).branch(call.b) {
        let data = WriteData {
            frame: logs.frame,
            index: logs.index,
            pos: call.b.literal(0),
            left: e.len,
            hash: logs.state,
        };
        logs.state = call.call_record(id!(write_data), data);
    }
    logs.advance(call, id!(emitted));
}

#[component(wtns_inputs=clocked::<Emit>())]
pub fn emitted(b: &mut Builder) {
    let (call, logs) = Clocked::receive_record::<Emit>(b);
    call.reply_record(logs.state);
}

#[derive(Lanes)]
struct WriteData {
    frame: Registers,
    index: Bits<32>,
    pos: Bits<32>,
    left: Bits<26>,
    hash: Keccak256,
}

#[component(wtns_inputs=clocked::<WriteData>())]
pub fn write_data(b: &mut Builder) {
    let (mut call, mut data) = Clocked::receive_record::<WriteData>(b);
    let word = call.with_memory(data.frame, |ctx| {
        ctx.log_at(data.index.untyped())
            .data_word(data.pos.untyped())
    });
    let (len, rest) = take_word(call.b, data.left);
    let chunk = Chunk {
        word: call.b.typed(word),
        len,
    };
    data.hash.update(call.b, chunk);
    data.pos = data.pos.checked_increment(call.b);
    data.left = rest;
    let more = data.left.is_zero(call.b).not(call.b);
    call.finish_record::<Keccak256>(more, data, id!(written));
}

#[component(wtns_inputs=clocked::<WriteData>())]
pub fn written(b: &mut Builder) {
    let (call, data) = Clocked::receive_record::<WriteData>(b);
    call.reply_record(data.hash);
}

/// Include an executed envelope and its typed receipt in the two block
/// tries. The caller supplies the index, list length and prior cumulative
/// gas. The bloom is in serialized header order (byte zero low).
pub fn include(
    ctx: &mut Context<impl CallConvention>,
    tx: Executed,
    index: Wire,
    count: Wire,
    previous: Wire,
) -> (Wire, Wire) {
    List::Transactions.include(ctx, index, count, tx.input);
    let gas = ctx.b.apply(zero_ext_high, (tx.gas_used, 64));
    let cumulative = checked_add(ctx.b, previous.expect_width(64), gas);
    let bloom = receipt(ctx, tx.kind, tx.success, cumulative, index, count);
    (cumulative, bloom)
}

pub fn receipt(
    ctx: &mut Context<impl CallConvention>,
    kind: Wire,
    success: Wire,
    cumulative: Wire,
    index: Wire,
    count: Wire,
) -> Wire {
    let n = ctx.log_count();
    let count_logs = ctx.b.typed::<32>(n);
    let empty = count_logs.is_zero(ctx.b);
    let frame = ctx.hot.registers(ctx.b);
    let first = ctx.b.literal(0);
    let blank = Summary {
        bloom: ctx.b.literal(0),
        total: first,
    };
    let summary = if empty.branch(ctx.b) {
        blank
    } else {
        let input = Scan {
            frame,
            index: first,
            count: count_logs,
            state: blank,
        };
        ctx.call_record(id!(scan), input)
    };
    let bloom = summary.bloom.untyped();
    let total = summary.total.untyped();

    let b = &mut *ctx.b;
    let legacy = is_zero(b, kind.expect_width(8));
    let typed = b.apply(not, legacy);
    let tag = Chunk {
        word: b.typed::<8>(kind).zero_extend(b),
        len: b.typed::<1>(typed).zero_extend(b),
    };
    let status = index_chunk(b, success.expect_width(1));
    let gas = index_chunk(b, cumulative.expect_width(64));
    let logs = length_prefix(b, total, true);
    // 0xb9,0x01,0x00 followed by the 256 serialized bloom bytes.
    let bloom_prefix = Chunk::literal(b, 0x01b9, 3);
    let mut payload = b.constant(32, &[256]);
    for field in [status, gas, bloom_prefix, logs] {
        let m = field.size(b);
        payload = checked_add(b, payload, m);
    }
    payload = checked_add(b, payload, total);
    let outer = length_prefix(b, payload, true);
    let ty = tag.size(b);
    let header = outer.size(b);
    let prefix = checked_add(b, ty, header);
    let len = checked_add(b, payload, prefix);
    let (leaf, mut hash) = List::Receipts.begin(b, index, count, len);
    for field in [tag, outer, status, gas, bloom_prefix] {
        hash.update(b, field);
    }
    let mut rest = bloom;
    let full = b.constant(6, &[32]);
    for _ in 0..7 {
        let (word, tail) = b.apply(split, (rest, 256));
        hash.update(b, Chunk::padded(word, full));
        rest = tail;
    }
    hash.update(b, Chunk::padded(rest, full));
    hash.update(b, logs);
    if !empty.branch(ctx.b) {
        let logs = Emit {
            frame,
            index: first,
            count: count_logs,
            state: hash,
        };
        hash = ctx.call_record(id!(emit), logs);
    }
    leaf.finish(ctx.b, hash);
    bloom
}
