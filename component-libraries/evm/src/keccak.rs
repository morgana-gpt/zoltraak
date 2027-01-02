//! Incremental legacy Keccak-256. Byte zero occupies the low eight bits of
//! every input and of the raw digest. Stack and account words are big-endian.
use crate::{
    Bits, Clock, Clocked, Context, MemoryRange, Ram, Wire,
    bytes::{read, swap_bytes, through, write},
    channels::*,
};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag, Lanes, component, component_registry, custom::keccak,
    helpers::*, id, primitives::*,
};

#[doc(hidden)]
pub mod bounded;

component_registry!(pub HASHING: [buffer, absorb, hash_step, hash_done, read_one, read_two]);

/// Consume up to a word of the remaining byte count, without narrowing the
/// length until the bound is established.
pub(crate) fn take_word(b: &mut Builder<impl Config>, left: Wire) -> (Wire, Wire) {
    let full = b.constant(left.bits(), &[32]);
    let (_, short) = overflowing_sub(b, left, full);
    let n = select(b, short, left, full);
    let rest = checked_sub(b, left, n);
    (b.apply(split, (n, 6)).0, rest)
}

pub(crate) fn mask(b: &mut Builder<impl Config>, n: Wire) -> Wire {
    let full = b.constant(6, &[32]);
    at_most(b, width(n, 6), full);
    let inclusive = through(b, n);
    let trimmed = b.apply(shift_down, (inclusive, 8));
    b.apply(split, (trimmed, 256)).0
}

/// A canonical 0..=32-byte chunk. Consumers can reuse these exact wires for
/// parsing, publication and hashing. No unchecked bytes beyond the length.
#[derive(Clone, Copy)]
pub struct Chunk {
    pub(crate) word: Wire,
    pub(crate) len: Wire,
}

impl Chunk {
    pub fn checked(b: &mut Builder<impl Config>, word: Wire, len: Wire) -> Self {
        let keep = mask(b, len);
        b.assert_and(width(word, 256), keep, word);
        Self { word, len }
    }
    pub fn word(self) -> Wire {
        self.word
    }
    pub fn len_bytes(self) -> Wire {
        self.len
    }
}

/// The unpermuted state already contains the buffered suffix, XORed into
/// its low bytes. Only a rate crossing invokes the permutation.
#[derive(Lanes)]
pub struct Keccak256 {
    state: Bits<1600>,
    used: Bits<8>,
}

impl Keccak256 {
    /// The first 32 buffered bytes equal the input prefix only while the
    /// caller proves the stream has not yet filled its first rate block.
    pub(crate) fn buffered_prefix(&self, b: &mut Builder<impl Config>) -> Bits<256> {
        self.state.low(b)
    }

    /// Absorb a sequence of witnessed words with one constrained byte
    /// length. All supplied bytes after that length must be zero.
    pub fn update_words(
        &mut self,
        b: &mut Builder<impl CallConvention>,
        words: &[Wire],
        len: Wire,
    ) {
        let mut left = width(len, 32);
        for &word in words {
            let (n, rest) = take_word(b, left);
            let chunk = Chunk::checked(b, word, n);
            self.update(b, chunk);
            left = rest;
        }
        let none = zero(b, 32);
        assert_equal(b, left, none);
    }

    pub fn new(b: &mut Builder<impl Config>) -> Self {
        Self {
            state: b.literal(0),
            used: b.literal(0),
        }
    }

    pub fn update(&mut self, b: &mut Builder<impl CallConvention>, chunk: Chunk) {
        let n = b.typed::<6>(chunk.len).zero_extend(b);
        let total = self.used.checked_add(b, n);
        let rate = b.literal(136);
        let (rest, partial) = total.overflowing_sub(b, rate);
        let target = select(b, partial.untyped(), id!(buffer), id!(absorb));
        let [state] = b.call_sync(
            target,
            &[self.state.untyped(), chunk.word, self.used.untyped()],
            [1600],
        );
        self.state = b.typed(state);
        self.used = partial.select(b, total, rest);
    }

    /// Digest in byte order, first byte low. Always append one padding block,
    /// even if the preceding update filled the rate exactly.
    pub fn finish(self, b: &mut Builder<impl Config>) -> Wire {
        let rate = b.constant(8, &[136]);
        before(b, self.used.untyped(), rate);
        let position = bounded::position(b, self.used.untyped(), 8);
        let suffix = b.apply(bounded::byte_bits, (position, 0, 1088));
        let mut end = [0; 17];
        end[16] = 1 << 63;
        let end = b.constant(1088, &end);
        let block = b.apply(xor, (suffix, end));
        let padded = mix(b, self.state.untyped(), block);
        let out = b.keccak_f(id!(keccak), padded);
        b.apply(split, (out, 256)).0
    }

    pub fn finish_stack(self, b: &mut Builder<impl Config>) -> Wire {
        let digest = self.finish(b);
        b.apply(swap_bytes, digest)
    }
}

fn mix(b: &mut Builder<impl Config>, state: Wire, block: Wire) -> Wire {
    let block = b.apply(zero_ext_high, (block, 1600));
    b.apply(xor, (state, block))
}

// Split the 136 offsets into 17 whole lanes and an in-lane shift.
// Resolve the lane in the existing worker, so an update still costs one
// call and the caller's own conformations are independent of alignment.
fn update_state(b: &mut Builder<impl CallConvention>, crosses: bool) {
    let (offset, lane) = b.apply(split, (b.wtns_input(2), 3));
    let mut index = 0;
    for bit in (0..5).rev() {
        let flag = b.apply(broadcast, (lane, bit, 1));
        if b.decide(flag) {
            index |= 1 << bit;
        }
        if index == 16 {
            break;
        }
    }
    let actual = b.constant(5, &[index as u64]);
    assert_equal(b, lane, actual);
    let data = write::place(b, b.wtns_input(1), offset);
    let data = b.apply(zero_ext_high, (data, 1088 + 248));
    let data = b.apply(shift_up, (data, index * 64));
    let (block, spill) = b.apply(split, (data, 1088));
    let state = mix(b, b.wtns_input(0), block);
    let state = if crosses {
        b.keccak_f(id!(keccak), state)
    } else {
        state
    };
    // At most 31 bytes spill. The checked chunk is zero beyond its length.
    let out = mix(b, state, spill);
    b.wtns_return([out]);
}

#[component(wtns_inputs = [1600, 256, 8])]
pub fn buffer(b: &mut Builder) {
    update_state(b, false);
}

#[component(wtns_inputs = [1600, 256, 8])]
pub fn absorb(b: &mut Builder) {
    update_state(b, true);
}

// Read exactly the one or two physical words intersected by a nonempty
// chunk. No speculative access to a word past the paid range.
const READ: [usize; 7] = [64, 64, 59, 26, 6, 64, 40];

#[component(wtns_inputs = READ)]
pub fn read_one(b: &mut Builder) {
    read_chunk(b, false);
}
#[component(wtns_inputs = READ)]
pub fn read_two(b: &mut Builder) {
    read_chunk(b, true);
}

fn read_chunk(b: &mut Builder<impl CallConvention>, two: bool) {
    let hot = std::array::from_fn(|i| b.wtns_input(i));
    let start = b.wtns_input(3);
    let n = b.wtns_input(4);
    let (lane, index) = b.apply(split, (start, 5));
    let mut call = Clocked::receive(b);
    let word = call.with_memory(hot, |ctx| {
        let first = ctx.load(index);
        let raw = if two {
            let next = bump(ctx.b, index);
            let second = ctx.load(next);
            ctx.b.apply(join, (first, second))
        } else {
            first
        };
        let data = read::align(ctx.b, raw, lane, 32);
        let keep = mask(ctx.b, n);
        ctx.b.and(data, keep)
    });
    call.reply([word]);
}

pub(crate) fn read_paid<C: CallConvention>(
    call: &mut Clocked<C>,
    hot: [Wire; 3],
    start: Wire,
    n: Wire,
) -> Chunk {
    let b = &mut *call.b;
    let lane = b.apply(split, (start, 5)).0;
    let lane = b.apply(zero_ext_high, (lane, 6));
    let end = checked_add(b, lane, n);
    let size = b.constant(6, &[32]);
    let (_, two) = overflowing_sub(b, size, end);
    let target = select(b, two, id!(read_two), id!(read_one));
    let [word] = call.call_clocked(target, &[hot[0], hot[1], hot[2], start, n], [256]);
    Chunk { word, len: n }
}

pub(crate) fn paid(ctx: &mut Context<impl Config>, range: MemoryRange) -> [Wire; 5] {
    let packed = range.pack(ctx);
    let (start, len) = ctx.b.apply(split, (packed, 26));
    let [location, counters, identity] = ctx.hot.registers(ctx.b).wires();
    [location, counters, identity, start, len]
}

impl<C: CallConvention> Context<'_, '_, C> {
    /// Hash a range already checked for expansion, returning an EVM stack word.
    pub fn keccak256(&mut self, range: MemoryRange) -> Wire {
        let [a, b, c, start, len] = paid(self, range);
        let stream = Keccak256::new(self.b);
        let empty = is_zero(self.b, len);
        let target = select(self.b, empty, id!(hash_done), id!(hash_step));
        let [result] = self.call_clocked(
            target,
            &[
                a,
                b,
                c,
                start,
                len,
                stream.state.untyped(),
                stream.used.untyped(),
            ],
            [256],
        );
        result
    }
}

const HASH: [usize; 9] = [64, 64, 59, 26, 26, 1600, 8, 64, 40];

#[component(wtns_inputs = HASH)]
pub fn hash_step(b: &mut Builder) {
    let [a, c, d, start, left, state, used] = std::array::from_fn(|i| b.wtns_input(i));
    let (n, remaining) = take_word(b, left);
    let mut call = Clocked::receive(b);
    let chunk = read_paid(&mut call, [a, c, d], start, n);
    let mut hash = Keccak256::from_lanes([state, used]);
    hash.update(call.b, chunk);
    let amount = call.b.apply(zero_ext_high, (n, 26));
    let next = checked_add(call.b, start, amount);
    let empty = is_zero(call.b, remaining);
    let again = call.b.apply(not, empty);
    let args = [
        a,
        c,
        d,
        next,
        remaining,
        hash.state.untyped(),
        hash.used.untyped(),
    ];
    call.finish_loop(again, &args, (id!(hash_done), &args), [256]);
}

#[component(wtns_inputs = HASH)]
pub fn hash_done(b: &mut Builder) {
    let hash: Keccak256 = b.input_lanes(5);
    let digest = hash.finish_stack(b);
    Clocked::receive(b).reply([digest]);
}
