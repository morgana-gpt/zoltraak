//! Byte offsets and stack values are 256-bit wires. RAM stores the first byte
//! in the low bits. Stack integers use EVM byte order at the boundary.
use crate::{Context, OpcodeRunner, Ram, Wire, channels::*, memory::memory_cost};
use rcs::dsl::build::{Builder, Config, Dag, U, affine, helpers::*, primitives::*};

/// The paid half-open interval in the current frame. Empty ranges start at zero.
#[must_use]
pub struct MemoryRange {
    offset: Wire,
    length: Wire,
    frame: Wire,
}

impl MemoryRange {
    pub fn offset(&self) -> Wire {
        self.offset
    }
    pub fn byte_len(&self) -> Wire {
        self.length
    }

    pub(crate) fn pack(&self, ctx: &mut Context<impl Config>) -> Wire {
        let frame = ctx.frame_id();
        equal(ctx.b, self.frame, frame);
        // Both constructors prove that the exclusive end fits in 26 bits.
        let base = low(ctx.b, self.offset, 26);
        let len = low(ctx.b, self.length, 26);
        ctx.b.apply(join, (base, len))
    }
}

pub(crate) fn is_zero(b: &mut Builder<impl Config>, x: Wire) -> Wire {
    let one = b.constant(1, &[1]);
    let unit = b.apply(zero_ext_high, (one, x.bits()));
    overflowing_sub(b, x, unit).1
}

fn low(b: &mut Builder<impl Config>, x: Wire, bits: usize) -> Wire {
    b.apply(split, (x, bits)).0
}

#[doc(hidden)]
#[affine]
pub fn swap_bytes(x: U<256>) -> U<256> {
    let mut a = x.words();
    a.reverse();
    U::from_words(a.map(u64::swap_bytes))
}

fn window(b: &mut Builder<impl Config>, first: Wire, second: Wire, lane: Wire) -> Wire {
    let pair = b.apply(join, (first, second));
    let shift = b.apply(zero_ext_low, (lane, 8));
    let data = shr(b, pair, shift);
    low(b, data, 256)
}

impl<C: Config> Context<'_, '_, C> {
    /// For straight-line components with an already paid extent. Both arguments
    /// are 26-bit byte counts. Use try_memory_range for fallible stack operands.
    pub fn paid_range(&mut self, offset: Wire, length: Wire) -> MemoryRange {
        let b = &mut *self.b;
        let empty = is_zero(b, width(length, 26));
        let clear = zero(b, 26);
        let offset = select(b, empty, clear, width(offset, 26));
        let end = checked_add(b, offset, length);
        let paid = b.apply(zero_ext_low, (self.hot.words, 26));
        at_most(b, end, paid);
        MemoryRange {
            offset: b.apply(zero_ext_high, (offset, 256)),
            length: b.apply(zero_ext_high, (length, 256)),
            frame: self.hot.frame_id(b),
        }
    }

    /// Check non-wrapping offset + length and charge expansion only. The single
    /// decision is true on success. Failure leaves both registers untouched.
    pub fn try_memory_range(&mut self, offset: Wire, length: Wire) -> Option<MemoryRange> {
        let b = &mut *self.b;
        let empty = is_zero(b, width(length, 256));
        let clear = zero(b, 256);
        let offset = select(b, empty, clear, width(offset, 256));
        let (end, carry) = overflowing_add(b, offset, length);
        // A 21-bit word count covers at most (2^21 - 1) * 32 bytes.
        // Retain both carries in the decision, even for unaffordable addresses.
        let (end, high) = b.apply(split, (end, 26));
        let bias = b.constant(26, &[31]);
        let (rounded, overflow) = overflowing_add(b, end, bias);
        let (_, needed) = b.apply(split, (rounded, 5));
        let old = self.hot.words;
        let (_, grow) = overflowing_sub(b, old, needed);
        let words = select(b, grow, needed, old);
        let before = memory_cost(b, old);
        let after = memory_cost(b, words);
        let fee = checked_sub(b, after, before);
        let gas = b.apply(zero_ext_high, (self.hot.gas, 34));
        let (remaining, short) = overflowing_sub(b, gas, fee);
        let errors = join_words(b, &[high, carry, overflow, short]);
        let ok = is_zero(b, errors);
        if !b.branch(ok) {
            return None;
        }
        self.hot.words = words;
        self.hot.gas = low(b, remaining, 32);
        Some(MemoryRange {
            offset,
            length,
            frame: self.hot.frame_id(b),
        })
    }

    fn address(&mut self, offset: Wire, size: u64) -> Option<(Wire, Wire)> {
        let length = self.b.constant(256, &[size, 0, 0, 0]);
        let range = self.try_memory_range(offset, length)?;
        let addr = low(self.b, range.offset, 26);
        Some(self.b.apply(split, (addr, 5)))
    }

    pub fn try_mload(&mut self, offset: Wire) -> Option<Wire> {
        let (lane, index) = self.address(offset, 32)?;
        let first = self.load(index);
        let aligned = is_zero(self.b, lane);
        let raw = if self.b.branch(aligned) {
            first
        } else {
            let next = bump(self.b, index);
            let second = self.load(next);
            window(self.b, first, second, lane)
        };
        Some(self.b.apply(swap_bytes, raw))
    }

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
        let Some((lane, index)) = self.address(offset, 32) else {
            return false;
        };
        let raw = self.b.apply(swap_bytes, width(value, 256));
        let aligned = is_zero(self.b, lane);
        if self.b.branch(aligned) {
            self.store(index, raw);
        } else {
            let b = &mut *self.b;
            let shift = b.apply(zero_ext_low, (lane, 8));
            let wide = b.apply(zero_ext_high, (raw, 512));
            let shifted = shl(b, wide, shift);
            let (first, second) = b.apply(split, (shifted, 256));
            let ones = b.constant(256, &[u64::MAX; 4]);
            let mask = shl(b, ones, shift);
            let other = b.apply(not, mask);
            let next = bump(b, index);
            self.patch(index, mask, first);
            self.patch(next, other, second);
        }
        true
    }

    /// MSTORE8 writes the low byte of the full stack operand.
    #[must_use]
    pub fn try_mstore8(&mut self, offset: Wire, value: Wire) -> bool {
        let Some((lane, index)) = self.address(offset, 1) else {
            return false;
        };
        let b = &mut *self.b;
        let byte = low(b, width(value, 256), 8);
        let raw = b.apply(zero_ext_high, (byte, 256));
        let shift = b.apply(zero_ext_low, (lane, 8));
        let ones = b.constant(256, &[255, 0, 0, 0]);
        let mask = shl(b, ones, shift);
        let payload = shl(b, raw, shift);
        self.patch(index, mask, payload);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataKind {
    Calldata,
    Returndata,
}

/// A read-only window. Borrowing the cursor prevents a frame switch while
/// the view is live. The runner supplies the authenticated 32-bit bounds.
///
/// ```compile_fail,E0499
/// use evm::{Context, Frames, OpcodeRunner, Outcome};
/// fn stale(ctx: &mut Context<impl OpcodeRunner>) {
///     let mut input = ctx.calldata();
///     ctx.leave(Outcome::Success);
///     let _ = input.byte_len();
/// }
/// ```
pub struct ByteView<'v, 'a, 'cfg, C: OpcodeRunner> {
    ctx: &'v mut Context<'a, 'cfg, C>,
    kind: DataKind,
    base: Wire,
    length: Wire,
}

/// RETURNDATACOPY must validate its entire source range before any reads.
///
/// ```compile_fail,E0599
/// use evm::{Context, OpcodeRunner};
/// use rcs::dsl::build::AffineUN;
/// fn unchecked(ctx: &mut Context<impl OpcodeRunner>, offset: AffineUN) {
///     let _ = ctx.returndata().load_padded(offset);
/// }
/// ```
pub struct ReturnData<'v, 'a, 'cfg, C: OpcodeRunner>(ByteView<'v, 'a, 'cfg, C>);

impl<'a, 'cfg, C: OpcodeRunner> Context<'a, 'cfg, C> {
    fn view(&mut self, kind: DataKind) -> ByteView<'_, 'a, 'cfg, C> {
        let (base, length) = C::data_bounds(self, kind);
        checked_add(self.b, width(base, 32), width(length, 32));
        ByteView {
            ctx: self,
            kind,
            base,
            length,
        }
    }

    pub fn calldata(&mut self) -> ByteView<'_, 'a, 'cfg, C> {
        self.view(DataKind::Calldata)
    }

    pub fn returndata(&mut self) -> ReturnData<'_, 'a, 'cfg, C> {
        ReturnData(self.view(DataKind::Returndata))
    }
}

impl<'v, 'a, 'cfg, C: OpcodeRunner> ReturnData<'v, 'a, 'cfg, C> {
    pub fn byte_len(&mut self) -> Wire {
        self.0.byte_len()
    }

    /// Even an empty slice must start at or before the end of the buffer.
    pub fn try_slice(mut self, offset: Wire, length: Wire) -> Option<ByteView<'v, 'a, 'cfg, C>> {
        let limit = self.byte_len();
        let b = &mut *self.0.ctx.b;
        let (end, carry) = overflowing_add(b, width(offset, 256), width(length, 256));
        let (_, past) = overflowing_sub(b, limit, end);
        let errors = b.apply(join, (carry, past));
        let valid = is_zero(b, errors);
        if !b.branch(valid) {
            return None;
        }
        let start = low(b, offset, 32);
        self.0.base = checked_add(b, self.0.base, start);
        self.0.length = low(b, length, 32);
        Some(self.0)
    }
}

impl<C: OpcodeRunner> ByteView<'_, '_, '_, C> {
    /// Stack-width length in bytes.
    pub fn byte_len(&mut self) -> Wire {
        self.ctx.b.apply(zero_ext_high, (self.length, 256))
    }

    /// Read up to 32 bytes starting at a relative offset. Pad on the right
    /// and never touch a backing word wholly outside the window.
    pub fn load_padded(&mut self, offset: Wire) -> Wire {
        let limit = self.byte_len();
        let b = &mut *self.ctx.b;
        let (_, inside) = overflowing_sub(b, width(offset, 256), limit);
        if !b.branch(inside) {
            return zero(b, 256);
        }
        let start = low(b, offset, 32);
        let address = checked_add(b, self.base, start);
        let remaining = checked_sub(b, self.length, start);
        let full = b.constant(32, &[32]);
        let (_, short) = overflowing_sub(b, remaining, full);
        let count = select(b, short, remaining, full);
        let count = low(b, count, 6);
        let (lane, word) = b.apply(split, (address, 5));
        let index = b.apply(zero_ext_high, (word, 32));
        let lane6 = b.apply(zero_ext_high, (lane, 6));
        let size = b.constant(6, &[32]);
        let space = checked_sub(b, size, lane6);
        let (_, crosses) = overflowing_sub(b, space, count);
        let first = C::data_word(self.ctx, self.kind, index);
        let second = if self.ctx.b.branch(crosses) {
            let next = bump(self.ctx.b, index);
            C::data_word(self.ctx, self.kind, next)
        } else {
            zero(self.ctx.b, 256)
        };
        let b = &mut *self.ctx.b;
        let raw = window(b, width(first, 256), width(second, 256), lane);
        let padding = checked_sub(b, size, count);
        let pad = low(b, padding, 5);
        let shift = b.apply(zero_ext_low, (pad, 8));
        let ones = b.constant(256, &[u64::MAX; 4]);
        let mask = shr(b, ones, shift);
        let bytes = b.and(raw, mask);
        b.apply(swap_bytes, bytes)
    }
}
