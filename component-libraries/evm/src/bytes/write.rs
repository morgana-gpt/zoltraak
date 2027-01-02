//! Place bytes in RAM. Only the first and last partial words need a mask.
use super::*;

// Inverse of the reader's alignment. Grow by one possible shift per stage.
// The bytes outside the shifted payload stay zero.
#[scoped]
pub(crate) fn place(b: &mut Builder, mut data: Wire, lane: Wire) -> Wire {
    for bit in 0..lane.bits() {
        // Mask before widening. Only the original bits need AND rows.
        let flags = b.apply(broadcast, (lane, bit, data.bits()));
        let moved = b.and(flags, data);
        let kept = b.apply(xor, (data, moved));
        let width = data.bits() + (8 << bit);
        let left = b.apply(zero_ext_low, (moved, width));
        let same = b.apply(zero_ext_high, (kept, width));
        data = b.apply(xor, (same, left));
    }
    data
}

impl<C: Config> Context<'_, '_, C> {
    // The shifted payload has zeroes outside the replacement mask.
    fn patch(&mut self, index: Wire, mask: Wire, payload: Wire) {
        self.update_word(index, |b, old| {
            let keep = b.apply(not, mask);
            let kept = b.and(old, keep);
            b.apply(xor, (kept, payload))
        });
    }

    #[must_use]
    pub fn try_mstore(&mut self, offset: Wire, value: Wire) -> bool {
        self.try_mstore_words(offset, [value])
    }

    /// Write 1 to 255 consecutive stack words, charging expansion once.
    /// Preserve the bytes on both sides, including at unaligned offsets.
    #[must_use]
    pub fn try_mstore_words<const N: usize>(&mut self, offset: Wire, words: [Wire; N]) -> bool {
        assert!((1..=MAX_BYTES / 32).contains(&N));
        let Some(address) = self.try_fixed_address(offset, N * 32) else {
            return false;
        };
        let (lane, mut index) = self.b.apply(split, (address, 5));
        let raw = words.map(|word| self.b.apply(swap_bytes, word.expect_width(256)));
        let aligned = is_zero(self.b, lane);
        if self.b.branch(aligned) {
            for (i, word) in raw.into_iter().enumerate() {
                if i != 0 {
                    index = checked_increment(self.b, index);
                }
                self.store(index, word);
            }
            return true;
        }

        // The low 'lane' bytes are preserved at the head and replaced at the tail.
        let b = &mut *self.b;
        let one = b.constant(5, &[1]);
        let last = checked_sub(b, lane, one);
        let tail = through(b, last);
        let head = b.apply(not, tail);
        let data = join_words(b, &raw);
        let shifted = place(b, data, lane);
        let mut rest = b.apply(zero_ext_high, (shifted, (N + 1) * 256));
        for i in 0..N {
            let (word, more) = self.b.apply(split, (rest, 256));
            if i == 0 {
                self.patch(index, head, word);
            } else {
                self.store(index, word);
            }
            rest = more;
            index = checked_increment(self.b, index);
        }
        self.patch(index, tail, rest);
        true
    }

    /// MSTORE8 writes the low byte of the full stack operand.
    #[must_use]
    pub fn try_mstore8(&mut self, offset: Wire, value: Wire) -> bool {
        let Some(address) = self.try_fixed_address(offset, 1) else {
            return false;
        };
        let b = &mut *self.b;
        let (lane, index) = b.apply(split, (address, 5));
        // Decode the lane once. Replicating the low byte is linear, so
        // only the selected lane needs to change in the existing word.
        let position = crate::keccak::bounded::position(b, lane, 5);
        let mask = b.apply(expand_mask, (position, 256));
        let mut repeated = low(b, value.expect_width(256), 8);
        for _ in 0..5 {
            repeated = b.apply(join, (repeated, repeated));
        }
        self.update_word(index, |b, old| blend(b, old, repeated, mask));
        true
    }
}

pub(super) fn from_lane(b: &mut Builder<impl Config>, lane: Wire) -> Wire {
    let from = b.apply(not, lane);
    let start = through(b, from);
    b.apply(swap_bytes, start)
}

pub(crate) fn blend(b: &mut Builder<impl Config>, old: Wire, raw: Wire, mask: Wire) -> Wire {
    let diff = b.apply(xor, (old, raw));
    let patch = b.and(mask, diff);
    b.apply(xor, (old, patch))
}

// The caller has gathered the complete payload in destination lane order.
// Only the selected bytes belong to this copy. Preserve all other bytes.
pub(super) fn fragment(
    ctx: &mut Context<impl Config>,
    index: Wire,
    lane: Wire,
    last: Wire,
    paired: bool,
    raw: Wire,
) {
    let b = &mut *ctx.b;
    if paired {
        let start = from_lane(b, lane);
        let last = wrapping_add(b, lane, last);
        let end = through(b, last);
        ctx.update_word(index, |b, old| blend(b, old, raw, start));
        let next = checked_increment(ctx.b, index);
        ctx.update_word(next, |b, old| blend(b, old, raw, end));
    } else {
        let mask = span(b, lane, last);
        ctx.update_word(index, |b, old| blend(b, old, raw, mask));
    }
}

// A nonempty span wholly inside one word. The prefix before the start
// is contained in the prefix through the end, so XOR removes it exactly.
pub(crate) fn span(b: &mut Builder<impl Config>, lane: Wire, last: Wire) -> Wire {
    let start = from_lane(b, lane);
    let last = checked_add(b, lane, last);
    let end = through(b, last);
    let before = b.apply(not, start);
    b.apply(xor, (before, end))
}
