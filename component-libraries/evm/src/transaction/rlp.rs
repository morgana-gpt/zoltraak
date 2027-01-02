//! Canonical RLP over a bounded half-open ROM range. Readers advance by
//! exactly the header and payload lengths. A nested list receives a fresh
//! limit, so an item cannot borrow bytes from the next list.
use super::*;
use crate::bytes::{read::align, swap_bytes};

component_registry!(pub READER:[window,header,take,integer,prefix]);

/// Absolute coordinates in one ROM image. The byte at end is excluded.
#[derive(Clone, Copy, Lanes)]
pub struct Range {
    pub image: Bits<32>,
    pub start: Bits<32>,
    pub end: Bits<32>,
}

/// When the enclosing message already identifies the image, send only
/// the endpoints. Reattach the authenticated image before reading bytes.
#[derive(Clone, Copy, Lanes)]
pub(super) struct Bounds {
    pub start: Bits<32>,
    pub end: Bits<32>,
}

impl Bounds {
    pub fn in_image(self, image: Bits<32>) -> Range {
        Range {
            image,
            start: self.start,
            end: self.end,
        }
    }
}

#[derive(Lanes)]
struct Take {
    input: Range,
    list: Bits<1>,
}

#[derive(Lanes)]
struct Item {
    payload: Bounds,
    raw: Bits<256>,
}

impl Range {
    pub(super) fn bounds(self) -> Bounds {
        Bounds {
            start: self.start,
            end: self.end,
        }
    }

    pub fn len(&self, b: &mut Builder<impl Config>) -> Wire {
        self.end.checked_sub(b, self.start).untyped()
    }

    pub fn empty(&self, b: &mut Builder<impl Config>) -> Wire {
        self.start.equals(b, self.end).untyped()
    }

    pub fn finish(self, b: &mut Builder<impl Config>) {
        self.start.assert_equal(b, self.end);
    }

    /// One byte of lookahead plus a full word. Bytes after the logical
    /// end can belong to another field and must be masked before use.
    pub(crate) fn window<'cfg, C: CallConvention + 'cfg>(
        self,
        call: &mut impl Clock<'cfg, C>,
    ) -> Bits<264> {
        call.call_record(id!(window), self)
    }

    fn next<'cfg, C: CallConvention + 'cfg>(
        &mut self,
        call: &mut impl Clock<'cfg, C>,
        list: bool,
    ) -> (Self, Bits<256>) {
        let list = call.clock().b.literal(list as u64);
        let item: Item = call.call_record(id!(take), Take { input: *self, list });
        self.start = item.payload.end;
        (item.payload.in_image(self.image), item.raw)
    }

    pub fn list<'cfg, C: CallConvention + 'cfg>(&mut self, call: &mut impl Clock<'cfg, C>) -> Self {
        self.next(call, true).0
    }

    pub fn bytes<'cfg, C: CallConvention + 'cfg>(
        &mut self,
        call: &mut impl Clock<'cfg, C>,
    ) -> Self {
        self.next(call, false).0
    }

    /// Right-align up to 32 bytes as a big-endian integer. Only an
    /// integer field requires a minimal encoding of its leading byte.
    pub fn word<'cfg, C: CallConvention + 'cfg>(
        &mut self,
        call: &mut impl Clock<'cfg, C>,
        minimal: bool,
    ) -> (Bits<256>, Bits<32>) {
        let (range, raw) = self.next(call, false);
        let b = call.clock().b;
        let len = range.end.checked_sub(b, range.start);
        let strict = b.constant(1, &[minimal as u64]);
        let [value] = b.call_sync(id!(integer), &[raw.untyped(), len.untyped(), strict], [256]);
        (b.typed(value), len)
    }

    /// A minimally encoded unsigned integer that must fit in N bits.
    pub fn uint<'cfg, const N: usize, C: CallConvention + 'cfg>(
        &mut self,
        call: &mut impl Clock<'cfg, C>,
    ) -> Bits<N> {
        let (x, _) = self.word(call, true);
        x.checked_narrow(call.clock().b)
    }

    /// An exactly N-bit byte string. Leading zeros are preserved.
    pub fn fixed<'cfg, const N: usize, C: CallConvention + 'cfg>(
        &mut self,
        call: &mut impl Clock<'cfg, C>,
    ) -> Bits<N> {
        const { assert!(N > 0 && N <= 256 && N.is_multiple_of(8)) }
        let (x, len) = self.word(call, false);
        let b = call.clock().b;
        let expected = b.literal((N / 8) as u64);
        len.assert_equal(b, expected);
        // The length check and right-alignment prove the high bits are zero.
        let word = if N == 256 {
            x.untyped()
        } else {
            b.apply(split, (x.untyped(), N)).0
        };
        b.typed(word)
    }
}

// One RLP prefix and a full word fit in two aligned ROM reads even
// at lane 31. A partial final word never requires a read past the image.
#[component(wtns_inputs=clocked::<Range>())]
pub fn window(b: &mut Builder) {
    let (mut call, input) = Clocked::receive_record::<Range>(b);
    input.start.assert_lt(call.b, input.end);
    let (lane, word) = input.start.split::<5, 27>(call.b);
    let word = word.zero_extend::<32>(call.b);
    let next = word.checked_increment(call.b);
    let at = next.shift_up(call.b, 5);
    let (_, cross) = at.overflowing_sub(call.b, input.end);
    let image = input.image.untyped();
    let time = call.fresh_tick();
    let lo = crate::memory::lookup_at(call.b, image, word.untyped(), time);
    let hi = if cross.branch(call.b) {
        let time = call.fresh_tick();
        crate::memory::lookup_at(call.b, image, next.untyped(), time)
    } else {
        zero(call.b, 256)
    };
    let bytes = call.b.apply(join, (lo, hi));
    let bytes = align(call.b, bytes, lane.untyped(), 33);
    call.reply([bytes]);
}

#[component(wtns_inputs=[264])]
pub fn header(b: &mut Builder) {
    let raw = b.wtns_input(0);
    let (tag, rest) = b.apply(split, (raw, 8));
    let prefixed = b.apply(broadcast, (tag, 7, 1));
    let one = b.constant(32, &[1]);
    if !b.branch(prefixed) {
        let plain = zero(b, 1);
        let size = zero(b, 32);
        return b.wtns_return([plain, size, one]);
    }
    let list = b.apply(broadcast, (tag, 6, 1));
    let code = b.apply(split, (tag, 6)).0;
    let short = b.constant(6, &[56]);
    let (_, small) = overflowing_sub(b, code, short);
    let first = b.apply(split, (rest, 8)).0;
    let (size, len) = if b.branch(small) {
        let len = b.apply(zero_ext_high, (code, 32));
        // A single byte below 128 must encode itself.
        let single = equals(b, len, one);
        let string = b.apply(not, list);
        let check = b.and(single, string);
        let high = b.apply(broadcast, (first, 7, 1));
        b.assert_and(check, high, check);
        (one, len)
    } else {
        let nonzero = is_zero(b, first);
        let clear = zero(b, 1);
        assert_equal(b, nonzero, clear);
        let bias = b.constant(6, &[55]);
        let digits = checked_sub(b, code, bias);
        let digits = b.apply(zero_ext_high, (digits, 32));
        let four = b.constant(32, &[4]);
        let extra = checked_sub(b, four, digits);
        let low = b.apply(split, (extra, 2)).0;
        let shift = b.apply(zero_ext_low, (low, 5));
        let bytes = b.apply(split, (rest, 32)).0;
        let be = b.apply(crate::precompile::digest::swap32, bytes);
        let len = shr(b, be, shift);
        let min = b.constant(32, &[56]);
        assert_le(b, min, len);
        (checked_add(b, one, digits), len)
    };
    b.wtns_return([list, size, len]);
}

#[component(wtns_inputs=clocked::<Take>())]
pub fn take(b: &mut Builder) {
    let (mut call, request) = Clocked::receive_record::<Take>(b);
    let bytes = request.input.window(&mut call);
    let b = &mut *call.b;
    let [list, size, len] = b.call_sync(id!(header), &[bytes.untyped()], [1, 32, 32]);
    request.list.assert_equal(b, b.typed(list));
    let size = b.typed(size);
    let start = request.input.start.checked_add(b, size);
    let end = start.checked_add(b, b.typed(len));
    end.assert_le(b, request.input.end);
    // Only a short string consumes this lookahead. Long strings and lists
    // are represented by their absolute bounds and reread through ROM.
    let bare = size.is_zero(b);
    let low = bytes.low(b);
    let following = bytes.split::<8, 256>(b).1;
    let raw = bare.select(b, low, following);
    call.reply_record(Item {
        payload: Bounds { start, end },
        raw,
    });
}

#[component(wtns_inputs=[256,32,1])]
pub fn integer(b: &mut Builder) {
    let [raw, len, minimal] = std::array::from_fn(|i| b.wtns_input(i));
    let first = b.apply(split, (raw, 8)).0;
    let leading = is_zero(b, first);
    let empty = is_zero(b, len);
    let strict = b.and(minimal, leading);
    b.assert_and(strict, empty, strict);
    let max = b.constant(32, &[32]);
    let excess = checked_sub(b, max, len);
    let excess = b.apply(split, (excess, 6)).0;
    let shift = b.apply(zero_ext_low, (excess, 9));
    let be = b.apply(swap_bytes, raw);
    let out = shr(b, be, shift);
    b.wtns_return([out]);
}

/// Encode the length prefix for a list or a string whose payload is
/// known to require a prefix. Single bare bytes use their own encoding.
pub(crate) fn length_prefix(b: &mut Builder<impl CallConvention>, size: Wire, list: bool) -> Chunk {
    let base = b.constant(8, &[if list { 0xc0 } else { 0x80 }]);
    let [bytes, len] = b.call_sync(id!(prefix), &[size, base], [40, 6]);
    let word = b.apply(zero_ext_high, (bytes, 256));
    Chunk::padded(word, len)
}

#[component(wtns_inputs=[32,8])]
pub fn prefix(b: &mut Builder) {
    let size = b.wtns_input(0);
    let base = b.wtns_input(1);
    let threshold = b.constant(32, &[56]);
    let (_, short) = overflowing_sub(b, size, threshold);
    let (tag, rest, n) = if b.branch(short) {
        let len = b.apply(split, (size, 8)).0;
        (checked_add(b, base, len), zero(b, 32), b.constant(6, &[1]))
    } else {
        let be = b.apply(crate::precompile::digest::swap32, size);
        let mut digits = b.constant(8, &[4]);
        let mut len = be;
        for count in (1..=3).rev() {
            let tail = b.apply(split, (size, 8 * count)).1;
            let fits = is_zero(b, tail);
            let k = b.constant(8, &[count as u64]);
            digits = select(b, fits, k, digits);
            let shifted = b.apply(shift_down, (be, 8 * (4 - count)));
            len = select(b, fits, shifted, len);
        }
        let extra = b.constant(8, &[55]);
        let code = checked_add(b, extra, digits);
        let tag = checked_add(b, base, code);
        let n = b.apply(split, (digits, 6)).0;
        (tag, len, checked_increment(b, n))
    };
    let raw = b.apply(join, (tag, rest));
    b.wtns_return([raw, n]);
}
