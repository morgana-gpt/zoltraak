//! Word-sized reads of bounded byte streams. A paid cursor borrows its
//! issuing frame, while the clock keeps advancing across nested reads.
use super::{MemoryRange, read, through};
use crate::{Bits, Clock, Clocked, Context, Ram, Wire, channels::*, clocked, hot::Registers};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Lanes, component, helpers::select, id, primitives::*,
};

/// Consume at most one word. The minimum proves the six-bit length bound.
pub(crate) fn take_word<const N: usize>(
    b: &mut Builder<impl Config>,
    left: Bits<N>,
) -> (Bits<6>, Bits<N>) {
    let full = b.literal(32);
    let n = left.unsigned_min(b, full);
    let rest = left.checked_sub(b, n);
    (n.low(b), rest)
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
    pub(crate) word: Bits<256>,
    pub(crate) len: Bits<6>,
}

impl Chunk {
    pub fn checked(b: &mut Builder<impl Config>, word: Wire, len: Wire) -> Self {
        let keep = mask(b, len);
        b.assert_and(width(word, 256), keep, word);
        Self::padded(word, len)
    }

    /// For wires whose producer already constrained both the length and
    /// padding. New witness words must enter through checked instead.
    pub(crate) fn padded(word: Wire, len: Wire) -> Self {
        Self {
            word: word.try_into().expect("chunk word"),
            len: len.try_into().expect("chunk byte count"),
        }
    }

    pub(crate) fn literal(b: &mut Builder<impl Config>, value: u64, bytes: u64) -> Self {
        assert!(bytes <= 32 && 64 - u64::from(value.leading_zeros()) <= 8 * bytes);
        Self {
            word: b.literal(value),
            len: b.literal(bytes),
        }
    }

    /// A transaction window includes one byte of lookahead. Keep just
    /// the requested prefix, clearing any following encoded fields.
    pub(crate) fn from_window(
        b: &mut Builder<impl Config>,
        window: Bits<264>,
        len: Bits<6>,
    ) -> Self {
        let raw = window.low::<256>(b);
        let keep = mask(b, len.untyped());
        let word = b.and(raw.untyped(), keep);
        Self {
            word: b.typed(word),
            len,
        }
    }

    /// Length in the 32-bit byte coordinates used by RLP and ROM.
    pub(crate) fn size(self, b: &mut Builder<impl Config>) -> Wire {
        self.len.zero_extend::<32>(b).untyped()
    }

    pub fn word(self) -> Wire {
        self.word.untyped()
    }
    pub fn len_bytes(self) -> Wire {
        self.len.untyped()
    }
}

/// Memory expansion and frame ownership were checked at construction.
/// All offsets and remaining lengths are in bytes.
#[derive(Clone, Copy, Lanes)]
pub(crate) struct PaidBytes {
    pub frame: Registers,
    pub start: Bits<26>,
    pub left: Bits<26>,
}

impl PaidBytes {
    pub fn new(ctx: &mut Context<impl Config>, range: MemoryRange) -> Self {
        let (start, left) = range.bounds(ctx);
        Self {
            frame: ctx.hot.registers(ctx.b),
            start,
            left,
        }
    }

    /// Call only on a nonempty stream. Empty inputs have different semantics
    /// for hashing, logging and padded system output.
    pub fn take(&mut self, call: &mut Clocked<impl CallConvention>) -> Chunk {
        let (n, rest) = take_word(call.b, self.left);
        let chunk = read_paid(call, self.frame, self.start, n);
        let bytes = n.zero_extend(call.b);
        self.start = self.start.checked_add(call.b, bytes);
        self.left = rest;
        chunk
    }
}

#[derive(Lanes)]
struct Read {
    frame: Registers,
    start: Bits<26>,
    len: Bits<6>,
}

// Consume exactly the physical words intersected by a nonempty chunk.
// No speculative access to a word past the paid range.
pub(crate) fn read_paid(
    call: &mut Clocked<impl CallConvention>,
    frame: Registers,
    start: Bits<26>,
    len: Bits<6>,
) -> Chunk {
    let b = &mut *call.b;
    let lane = start.low::<5>(b).zero_extend(b);
    let end = lane.checked_add(b, len);
    let size = b.literal(32);
    let (_, two) = size.overflowing_sub(b, end);
    let target = select(b, two.untyped(), id!(read_two), id!(read_one));
    let word: Bits<256> = call.call_record(target, Read { frame, start, len });
    Chunk { word, len }
}

#[component(wtns_inputs = clocked::<Read>())]
pub fn read_one(b: &mut Builder) {
    read_chunk(b, false);
}

#[component(wtns_inputs = clocked::<Read>())]
pub fn read_two(b: &mut Builder) {
    read_chunk(b, true);
}

fn read_chunk(b: &mut Builder<impl CallConvention>, two: bool) {
    let (mut call, input) = Clocked::receive_record::<Read>(b);
    let (lane, index) = input.start.split::<5, 21>(call.b);
    let word = call.with_memory(input.frame, |ctx| {
        let first = ctx.load(index.untyped());
        let raw = if two {
            let next = bump(ctx.b, index.untyped());
            let second = ctx.load(next);
            ctx.b.apply(join, (first, second))
        } else {
            first
        };
        let data = read::align(ctx.b, raw, lane.untyped(), 32);
        let keep = mask(ctx.b, input.len.untyped());
        ctx.b.and(data, keep)
    });
    call.reply([word]);
}
