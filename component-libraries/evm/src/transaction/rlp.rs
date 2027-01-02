//! Canonical RLP over a bounded half-open ROM range. Readers advance by
//! exactly the header and payload lengths. A nested list receives a fresh
//! limit, so an item cannot borrow bytes from the next list.
use super::*;
use crate::bytes::{read::align, swap_bytes};

component_registry!(pub READER:[window,header,take,integer,prefix]);

#[derive(Clone, Copy)]
pub struct Range {
    pub image: Wire,
    pub start: Wire,
    pub end: Wire,
}

impl Range {
    pub fn len(&self, b: &mut Builder<impl Config>) -> Wire {
        checked_sub(b, self.end, self.start)
    }

    pub fn empty(&self, b: &mut Builder<impl Config>) -> Wire {
        equals(b, self.start, self.end)
    }

    pub fn finish(self, b: &mut Builder<impl Config>) {
        assert_equal(b, self.start, self.end);
    }

    fn next<'cfg, C: CallConvention + 'cfg>(
        &mut self,
        call: &mut impl Clock<'cfg, C>,
        list: bool,
    ) -> (Self, Wire) {
        let b = call.clock().b;
        let kind = b.constant(1, &[list as u64]);
        let [start, end, raw] = call.call_clocked(
            id!(take),
            &[self.image, self.start, self.end, kind],
            [32, 32, 256],
        );
        self.start = end;
        (
            Self {
                image: self.image,
                start,
                end,
            },
            raw,
        )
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
    ) -> [Wire; 2] {
        let (range, raw) = self.next(call, false);
        let b = call.clock().b;
        let len = range.len(b);
        let strict = b.constant(1, &[minimal as u64]);
        let [value] = b.call_sync(id!(integer), &[raw, len, strict], [256]);
        [value, len]
    }

    pub fn uint<'cfg, C: CallConvention + 'cfg>(
        &mut self,
        call: &mut impl Clock<'cfg, C>,
        bits: usize,
    ) -> Wire {
        let [x, _] = self.word(call, true);
        if bits == 256 {
            x
        } else {
            checked_narrow(call.clock().b, x, bits)
        }
    }

    pub fn fixed<'cfg, C: CallConvention + 'cfg>(
        &mut self,
        call: &mut impl Clock<'cfg, C>,
        bytes: usize,
    ) -> Wire {
        assert!((1..=32).contains(&bytes));
        let [x, len] = self.word(call, false);
        let b = call.clock().b;
        let expected = b.constant(32, &[bytes as u64]);
        assert_equal(b, len, expected);
        if bytes == 32 {
            x
        } else {
            b.apply(split, (x, 8 * bytes)).0
        }
    }
}

// One RLP prefix and a full word fit in two aligned ROM reads even
// at lane 31. A partial final word never requires a read past the image.
#[component(wtns_inputs=[32,32,32,64,40])]
pub fn window(b: &mut Builder) {
    let [image, start, end] = std::array::from_fn(|i| b.wtns_input(i));
    assert_lt(b, start, end);
    let (lane, word) = b.apply(split, (start, 5));
    let word = b.apply(zero_ext_high, (word, 32));
    let next = checked_increment(b, word);
    let at = b.apply(shift_up, (next, 5));
    let (_, cross) = overflowing_sub(b, at, end);
    let mut call = Clocked::receive(b);
    let time = call.fresh_tick();
    let lo = crate::memory::lookup_at(call.b, image, word, time);
    let hi = if call.b.branch(cross) {
        let time = call.fresh_tick();
        crate::memory::lookup_at(call.b, image, next, time)
    } else {
        zero(call.b, 256)
    };
    let bytes = call.b.apply(join, (lo, hi));
    let bytes = align(call.b, bytes, lane, 33);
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

#[component(wtns_inputs=[32,32,32,1,64,40])]
pub fn take(b: &mut Builder) {
    let [image, pos, limit, want_list] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let [bytes] = call.call_clocked(id!(window), &[image, pos, limit], [264]);
    let b = &mut *call.b;
    let [list, size, len] = b.call_sync(id!(header), &[bytes], [1, 32, 32]);
    assert_equal(b, list, want_list);
    let start = checked_add(b, pos, size);
    let end = checked_add(b, start, len);
    assert_le(b, end, limit);
    // Only a short string consumes this lookahead. Long strings and lists
    // are represented by their absolute bounds and reread through ROM.
    let bare = is_zero(b, size);
    let low = b.apply(split, (bytes, 256)).0;
    let following = b.apply(split, (bytes, 8)).1;
    let raw = select(b, bare, low, following);
    call.reply([start, end, raw]);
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
