//! Typed receipt encoding from the surviving journal. The first pass sizes
//! the list and builds the bloom. The second streams canonical RLP directly
//! into the indexed trie leaf, with no separate receipt advice.
use super::*;
use crate::{Bits, clocked, hot::Registers};
use crate::{
    Context,
    bytes::swap_bytes,
    keccak::take_word,
    trie::{index_chunk, ordered::List},
};
use rcs::dsl::build::Lanes;
use rlp::length_prefix;

component_registry!(pub RECEIPTS:[scan,scanned,emit,emitted,write_data,written,insert,layout]);

pub fn union(b: &mut Builder<impl Config>, a: Wire, c: Wire) -> Wire {
    let both = b.and(width(a, 2048), width(c, 2048));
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

#[component(wtns_inputs=[2048,256,6])]
pub fn insert(b: &mut Builder) {
    let [mut bloom, word, len] = std::array::from_fn(|i| b.wtns_input(i));
    let mut hash = Keccak256::new(b);
    hash.update(b, Chunk { word, len });
    let mut digest = hash.finish(b);
    for _ in 0..3 {
        let (pair, rest) = b.apply(split, (digest, 16));
        bloom = set_bit(b, bloom, pair);
        digest = rest;
    }
    b.wtns_return([bloom]);
}

fn add(b: &mut Builder<impl CallConvention>, bloom: Wire, chunk: Chunk) -> Wire {
    b.call_sync(id!(insert), &[bloom, chunk.word, chunk.len], [2048])[0]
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
        word: raw,
        len: b.constant(6, &[n as u64]),
    }
}

fn literal(b: &mut Builder<impl Config>, value: u64, bytes: u64) -> Chunk {
    Chunk {
        word: b.constant(256, &[value, 0, 0, 0]),
        len: b.constant(6, &[bytes]),
    }
}

fn size(b: &mut Builder<impl Config>, chunk: Chunk) -> Wire {
    b.apply(zero_ext_high, (chunk.len, 32))
}

// Data strings have one exceptional case. A single byte below 128
// contributes no length prefix, including the byte zero.
#[component(wtns_inputs=[3,26,1])]
pub fn layout(b: &mut Builder) {
    let [n_topics, len, low] = std::array::from_fn(|i| b.wtns_input(i));
    let len = b.apply(zero_ext_high, (len, 32));
    let count = b.apply(zero_ext_high, (n_topics, 32));
    let words = b.apply(shift_up, (count, 5));
    let topics = checked_add(b, words, count);
    let topic_list = length_prefix(b, topics, true);
    let one = b.constant(32, &[1]);
    let single = equals(b, len, one);
    let bare = b.and(single, low);
    let prefix = length_prefix(b, len, false);
    let empty = literal(b, 0, 0);
    let data = Chunk {
        word: select(b, bare, empty.word, prefix.word),
        len: select(b, bare, empty.len, prefix.len),
    };
    let mut payload = b.constant(32, &[21]);
    for field in [size(b, topic_list), topics, size(b, data), len] {
        payload = checked_add(b, payload, field);
    }
    let record = length_prefix(b, payload, true);
    let header = size(b, record);
    let total = checked_add(b, header, payload);
    b.wtns_return([
        record.word,
        record.len,
        topic_list.word,
        topic_list.len,
        data.word,
        data.len,
        total,
    ]);
}

struct Entry {
    address: Chunk,
    topics: Vec<Chunk>,
    len: Wire,
    record: Chunk,
    list: Chunk,
    data: Chunk,
    total: Wire,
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
    let [r, rn, t, tn, d, dn, total] =
        ctx.b
            .call_sync(id!(layout), &[n, len, low], [256, 6, 256, 6, 256, 6, 32]);
    Entry {
        address,
        topics,
        len,
        record: Chunk { word: r, len: rn },
        list: Chunk { word: t, len: tn },
        data: Chunk { word: d, len: dn },
        total,
    }
}

const PASS: [usize; 9] = [64, 64, 59, 32, 32, 2048, 32, 64, 40];
#[component(wtns_inputs=PASS)]
pub fn scan(b: &mut Builder) {
    let [a, c, d, i, count, mut bloom, total] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let e = call.with_memory([a, c, d], |ctx| read(ctx, i));
    for field in std::iter::once(e.address).chain(e.topics) {
        bloom = add(call.b, bloom, field);
    }
    let total = checked_add(call.b, total, e.total);
    let next = bump(call.b, i);
    let (_, more) = overflowing_sub(call.b, next, count);
    let args = [a, c, d, next, count, bloom, total];
    call.finish_loop(more, &args, (id!(scanned), &args), [2048, 32]);
}

#[component(wtns_inputs=PASS)]
pub fn scanned(b: &mut Builder) {
    let out = [b.wtns_input(5), b.wtns_input(6)];
    Clocked::receive(b).reply(out);
}

#[derive(Lanes)]
struct Emit {
    frame: Registers,
    index: Bits<32>,
    count: Bits<32>,
    hash: Keccak256,
}

#[component(wtns_inputs=clocked::<Emit>())]
pub fn emit(b: &mut Builder) {
    let (mut call, mut logs) = Clocked::receive_record::<Emit>(b);
    let e = call.with_memory(logs.frame, |ctx| read(ctx, logs.index.untyped()));
    let address = literal(call.b, 0x94, 1);
    for field in [e.record, address, e.address, e.list] {
        logs.hash.update(call.b, field);
    }
    let tag = literal(call.b, 0xa0, 1);
    for topic in e.topics {
        logs.hash.update(call.b, tag);
        logs.hash.update(call.b, topic);
    }
    logs.hash.update(call.b, e.data);
    let blank = is_zero(call.b, e.len);
    if !call.b.branch(blank) {
        let data = WriteData {
            frame: logs.frame,
            index: logs.index,
            pos: call.b.literal(0),
            left: call.b.typed(e.len),
            hash: logs.hash,
        };
        logs.hash = call.call_record(id!(write_data), data);
    }
    let one = call.b.literal(1);
    logs.index = logs.index.checked_add(call.b, one);
    let (_, more) = logs.index.overflowing_sub(call.b, logs.count);
    call.finish_record::<Keccak256>(more, logs, id!(emitted));
}

#[component(wtns_inputs=clocked::<Emit>())]
pub fn emitted(b: &mut Builder) {
    let (call, logs) = Clocked::receive_record::<Emit>(b);
    call.reply(logs.hash.into_lanes());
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
    let (len, rest) = take_word(call.b, data.left.untyped());
    data.hash.update(call.b, Chunk { word, len });
    let one = call.b.literal(1);
    data.pos = data.pos.checked_add(call.b, one);
    data.left = call.b.typed(rest);
    let more = data.left.is_zero(call.b).not(call.b);
    call.finish_record::<Keccak256>(more, data, id!(written));
}

#[component(wtns_inputs=clocked::<WriteData>())]
pub fn written(b: &mut Builder) {
    let (call, data) = Clocked::receive_record::<WriteData>(b);
    call.reply(data.hash.into_lanes());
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
    let cumulative = checked_add(ctx.b, width(previous, 64), gas);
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
    let empty = is_zero(ctx.b, n);
    let [a, c, d] = ctx.hot.registers(ctx.b).wires();
    let first = zero(ctx.b, 32);
    let blank = zero(ctx.b, 2048);
    let [bloom, total] = if ctx.b.branch(empty) {
        [blank, first]
    } else {
        ctx.call_clocked(id!(scan), &[a, c, d, first, n, blank, first], [2048, 32])
    };

    let b = &mut *ctx.b;
    let legacy = is_zero(b, width(kind, 8));
    let typed = b.apply(not, legacy);
    let tag = Chunk {
        word: b.apply(zero_ext_high, (kind, 256)),
        len: b.apply(zero_ext_high, (typed, 6)),
    };
    let status = index_chunk(b, width(success, 1));
    let gas = index_chunk(b, width(cumulative, 64));
    let logs = length_prefix(b, total, true);
    // 0xb9,0x01,0x00 followed by the 256 serialized bloom bytes.
    let bloom_prefix = literal(b, 0x01b9, 3);
    let mut payload = b.constant(32, &[256]);
    for field in [status, gas, bloom_prefix, logs] {
        let m = size(b, field);
        payload = checked_add(b, payload, m);
    }
    payload = checked_add(b, payload, total);
    let outer = length_prefix(b, payload, true);
    let ty = size(b, tag);
    let header = size(b, outer);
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
        hash.update(b, Chunk { word, len: full });
        rest = tail;
    }
    hash.update(
        b,
        Chunk {
            word: rest,
            len: full,
        },
    );
    hash.update(b, logs);
    if !ctx.b.branch(empty) {
        let logs = Emit {
            frame: [a, c, d].into(),
            index: ctx.b.typed(first),
            count: ctx.b.typed(n),
            hash,
        };
        hash = ctx.call_record(id!(emit), logs);
    }
    leaf.finish(ctx.b, hash);
    bloom
}
