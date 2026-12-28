//! Byte offsets and stack values are 256-bit wires. RAM stores the first byte
//! in the low bits. Stack integers use EVM byte order at the boundary.
use crate::{Context, OpcodeRunner, Ram, Wire, channels::*};
use rcs::dsl::build::{Builder, Config, Dag, U, affine, helpers::*, primitives::*, scoped, uint};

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

pub mod copy;
pub(crate) mod read;
pub(crate) mod write;
pub use read::{RomWords, WordSource};

// One extra word covers every byte alignment.
const MAX_BYTES: usize = uint::MAX_BITS / 8 - 32;

// Expand a single checked flag per byte, only after the mask is complete.
#[doc(hidden)]
#[affine]
pub fn expand_mask<const N: usize, const M: usize>(flags: U<N>) -> U<M> {
    use uint::Storage;
    assert_eq!(M, N * 8);
    let mut out = <uint::Width<M> as Storage>::zero();
    for i in 0..N {
        out.as_mut()[i / 8] |= (flags.bit(i) as u64 * 255) << (8 * (i % 8));
    }
    U::from_words(out)
}

// Select exactly the live bytes through 'last' (inclusive). At each doubling
// the high half is flag AND mask and the low half is flag OR mask.
#[scoped]
pub(crate) fn through(b: &mut Builder, last: Wire) -> Wire {
    let mut mask = b.constant(1, &[1]);
    for bit in 0..last.bits() {
        let flag = b.apply(broadcast, (last, bit, mask.bits()));
        let upper = b.and(flag, mask);
        let diff = b.apply(xor, (flag, mask));
        let lower = b.apply(xor, (diff, upper));
        mask = b.apply(join, (lower, upper));
    }
    b.apply(expand_mask, (mask, 8 * mask.bits()))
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
        let (offset, words, remaining, ok) =
            crate::opcodes::gas::expansion(b, self.hot.gas, self.hot.words, offset, length);
        if !b.branch(ok) {
            return None;
        }
        self.hot.words = words;
        self.hot.gas = remaining;
        Some(MemoryRange {
            offset,
            length,
            frame: self.hot.frame_id(b),
        })
    }

    // Return a paid 26-bit byte address. Only single-word MLOAD/MSTORE split
    // on growth. The caller still branches independently on alignment.
    fn try_fixed_address(&mut self, offset: Wire, bytes: usize) -> Option<Wire> {
        if bytes != 32 {
            let length = self.b.constant(256, &[bytes as u64, 0, 0, 0]);
            let range = self.try_memory_range(offset, length)?;
            return Some(low(self.b, range.offset, 26));
        }

        let b = &mut *self.b;
        // ceil((offset + 32) / 32) = (offset + 63) >> 5. Check both
        // discarded parts before treating the rounded extent as 21 bits.
        let (address, high) = b.apply(split, (width(offset, 256), 26));
        let bias = b.constant(26, &[63]);
        let (rounded, carry) = overflowing_add(b, address, bias);
        let excess = b.apply(join, (high, carry));
        let fits = is_zero(b, excess);
        if !b.branch(fits) {
            return None;
        }

        let (_, needed) = b.apply(split, (rounded, 5));
        let old = self.hot.words;
        let (difference, grow) = overflowing_sub(b, old, needed);
        if b.branch(grow) {
            // On borrow, !(old - needed) is exactly the increment minus one.
            let extra = b.apply(not, difference);
            let fee = crate::memory::word_growth_cost(b, old, needed, extra);
            let (remaining, short) = crate::opcodes::gas::expansion_balance(b, self.hot.gas, fee);
            if b.branch(short) {
                return None;
            }
            self.hot.words = needed;
            self.hot.gas = remaining;
        }
        Some(address)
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
pub struct ByteView<'v, 'a, 'cfg, C: Config, S = DataKind> {
    ctx: &'v mut Context<'a, 'cfg, C>,
    source: S,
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
            source: kind,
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

impl<C: Config, S: WordSource<C>> ByteView<'_, '_, '_, C, S> {
    /// Stack-width length in bytes.
    pub fn byte_len(&mut self) -> Wire {
        self.ctx.b.apply(zero_ext_high, (self.length, 256))
    }

    /// Read up to 32 bytes starting at a relative offset. Pad on the right
    /// and never touch a backing word wholly outside the window.
    pub fn load_padded(&mut self, offset: Wire) -> Wire {
        self.load_words_padded::<1>(offset)[0]
    }
}

impl<'a, 'cfg, C: Config> Context<'a, 'cfg, C> {
    /// A read-only window whose length was obtained from the sealed image.
    pub fn code_view(&mut self, image: Wire) -> ByteView<'_, 'a, 'cfg, C, crate::code::ImageWords> {
        use crate::CodeReader;
        let length = self.code_len(image);
        let base = zero(self.b, 32);
        ByteView {
            ctx: self,
            source: crate::code::ImageWords(image),
            base,
            length,
        }
    }
}
