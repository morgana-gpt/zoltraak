//! Byte offsets and stack values are 256-bit wires. RAM stores the first byte
//! in the low bits. Stack integers use EVM byte order at the boundary.
use crate::{Bits, Context, OpcodeRunner, Ram, Wire, opcodes::gas};
use rcs::dsl::build::{Builder, Config, Dag, U, affine, helpers::*, primitives::*, scoped, uint};

/// The paid half-open interval in the current frame. Empty ranges start at zero.
#[must_use]
pub struct MemoryRange {
    offset: Bits<256>,
    length: Bits<256>,
    frame: Bits<64>,
}

struct Reservation {
    range: MemoryRange,
    nonempty: Bits<1>,
    grew: bool,
}

impl MemoryRange {
    fn new(frame: Wire, offset: Bits<256>, length: Bits<256>) -> Self {
        Self {
            frame: frame.try_into().expect("frame identifier"),
            offset,
            length,
        }
    }

    pub fn offset(&self) -> Wire {
        self.offset.untyped()
    }
    pub fn byte_len(&self) -> Wire {
        self.length.untyped()
    }

    pub(crate) fn bounds(&self, ctx: &mut Context<impl Config>) -> (Bits<26>, Bits<26>) {
        let frame = ctx.frame_id();
        self.frame.assert_equal(ctx.b, ctx.b.typed(frame));
        // Every reservation proves that the exclusive end fits in 26 bits.
        (self.offset.low(ctx.b), self.length.low(ctx.b))
    }

    pub(crate) fn pack(&self, ctx: &mut Context<impl Config>) -> Bits<52> {
        let (base, len) = self.bounds(ctx);
        base.join(ctx.b, len)
    }

    pub(crate) fn unpack(ctx: &mut Context<impl Config>, packed: Bits<52>) -> Self {
        let (base, len) = packed.split::<26, 26>(ctx.b);
        ctx.paid_range(base.untyped(), len.untyped())
    }
}

// On a successful check, constrain all error bits directly. Only the
// failing path needs intermediate witnesses to show a nonzero value.
pub(crate) fn branch_zero(b: &mut Builder<impl Config>, errors: Wire) -> bool {
    let one = b.constant(32, &[1]);
    let [clear] = crate::opcodes::below::apply(b, [errors, one]);
    if b.decide(clear) {
        let expected = zero(b, errors.bits());
        assert_equal(b, errors, expected);
        true
    } else {
        let clear = is_zero(b, errors);
        let no = zero(b, 1);
        assert_equal(b, clear, no);
        false
    }
}

// Compare a full stack offset with a short exclusive limit. The hint only
// chooses the path. Both outcomes constrain the complete 256-bit operand.
// On success return the offset and offset - limit modulo the limit's width.
fn offset_delta(b: &mut Builder<impl Config>, offset: Wire, limit: Wire) -> Option<(Wire, Wire)> {
    let offset = offset.expect_width(256);
    let bound = b.apply(zero_ext_high, (limit, 32));
    let [inside] = crate::opcodes::below::apply(b, [offset, bound]);
    if !b.decide(inside) {
        let bound = b.apply(zero_ext_high, (bound, 256));
        checked_sub(b, offset, bound);
        return None;
    }
    // Directly constrain the discarded bits. Only the low limb needs
    // borrow witnesses, and a final borrow proves strict inequality.
    let start = checked_narrow(b, offset, limit.bits());
    let (diff, borrow) = overflowing_sub(b, start, limit);
    require(b, borrow);
    Some((start, diff))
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
pub(crate) mod stream;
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

// The caller either widens first or has already proved room for the bias.
pub(crate) fn checked_word_count<const N: usize, const W: usize>(
    b: &mut Builder<impl Config>,
    bytes: Bits<N>,
) -> Bits<W> {
    let bias = b.literal(31);
    bytes.checked_add(b, bias).split::<5, W>(b).1
}

// The carry is part of the failure condition, even if the low count is zero.
pub(crate) fn overflowing_word_count<const N: usize, const W: usize>(
    b: &mut Builder<impl Config>,
    bytes: Bits<N>,
) -> (Bits<W>, Bits<1>) {
    let bias = b.literal(31);
    let (rounded, carry) = bytes.overflowing_add(b, bias);
    (rounded.split::<5, W>(b).1, carry)
}

// A full u32 input needs 33 bits for len + 31 before the gas check.
pub(crate) fn word_count(b: &mut Builder<impl Config>, bytes: Wire) -> Bits<28> {
    assert!(matches!(bytes.bits(), 26 | 32));
    let wide = b.apply(zero_ext_high, (bytes, 33));
    let wide = b.typed::<33>(wide);
    checked_word_count(b, wide)
}

// The fee and the reservation must use the same rounded length.
struct OutputSize<const N: usize> {
    bytes: Bits<N>,
    words: Bits<28>,
}

impl<const N: usize> OutputSize<N> {
    fn new(b: &mut Builder<impl Config>, bytes: Bits<N>) -> Self {
        const { assert!(N == 26 || N == 32) }
        Self {
            bytes,
            words: word_count(b, bytes.untyped()),
        }
    }

    fn reserve(self, ctx: &mut Context<impl Config>) -> MemoryRange {
        let b = &mut *ctx.b;
        let blank = zero(b, 32);
        assert_equal(b, ctx.hot.code_id(), blank);
        let empty = zero(b, 21);
        assert_equal(b, ctx.hot.memory_words(), empty);
        // ceil(bytes / 32) fitting in 21 bits proves both that the output
        // fits in 26 bits and that its exclusive end is paid.
        ctx.hot.words = self.words.checked_narrow(b);
        let offset = b.literal(0);
        let length = self.bytes.zero_extend(b);
        MemoryRange::new(ctx.hot.frame_id(b), offset, length)
    }
}

impl<C: Config> Context<'_, '_, C> {
    /// Reserve the complete result in the fresh no-fetch child. The handler
    /// pays its own gas, writes raw words with Ram::store and exits with this
    /// range. Only the parent's requested prefix is copied by the continuation.
    pub fn precompile_output(&mut self, length: Wire) -> MemoryRange {
        OutputSize::new(self.b, self.b.typed::<26>(length)).reserve(self)
    }

    /// For straight-line components with an already paid extent. Both arguments
    /// are 26-bit byte counts. Use try_memory_range for fallible stack operands.
    pub fn paid_range(&mut self, offset: Wire, length: Wire) -> MemoryRange {
        let b = &mut *self.b;
        let length = b.typed::<26>(length);
        let empty = length.is_zero(b);
        let clear = b.literal(0);
        let offset = empty.select(b, clear, b.typed(offset));
        let end = offset.checked_add(b, length);
        let paid = self.hot.words.pad_low::<26>(b);
        end.assert_le(b, paid);
        let offset = offset.zero_extend(b);
        let length = length.zero_extend(b);
        MemoryRange::new(self.hot.frame_id(b), offset, length)
    }

    /// Check non-wrapping offset + length and charge expansion only. Failure
    /// leaves both registers untouched, including on insufficient gas.
    pub fn try_memory_range(&mut self, offset: Wire, length: Wire) -> Option<MemoryRange> {
        self.reserve_memory(offset, length).map(|r| r.range)
    }

    fn reserve_memory(&mut self, offset: Wire, length: Wire) -> Option<Reservation> {
        let request = gas::memory_request(self.b, offset, length);
        if !gas::MemoryRequest::accept(self.b, &[request], None) {
            return None;
        }
        let grew = self.try_expand(request.needed)?;
        let length = self.b.apply(zero_ext_high, (length, 256));
        let range = MemoryRange::new(self.frame_id(), request.offset, self.b.typed(length));
        Some(Reservation {
            range,
            nonempty: request.nonempty,
            grew,
        })
    }

    // Return a paid 26-bit byte address. All fixed sizes are positive, so
    // ceil((offset + bytes) / 32) = (offset + bytes + 31) >> 5.
    fn try_fixed_address(&mut self, offset: Wire, bytes: usize) -> Option<Wire> {
        assert!((1..=MAX_BYTES).contains(&bytes));
        let b = &mut *self.b;
        // Subtracting 2^26 - bias modulo 2^26 adds the rounding bias.
        // The strict bound proves that this sum fits.
        let limit = b.constant(26, &[(1 << 26) - (bytes + 31) as u64]);
        let (address, rounded) = offset_delta(b, offset, limit)?;
        let (_, needed) = b.apply(split, (rounded, 5));
        self.try_expand(self.b.typed(needed))?;
        Some(address)
    }

    // Report whether the successful reservation grew memory. An empty
    // range always needs zero words and cannot take either growth path.
    fn try_expand(&mut self, needed: Bits<21>) -> Option<bool> {
        let old = self.hot.words;
        if let Some(fee) = crate::memory::growth_fee(self.b, old, needed) {
            let gas = self.hot.gas;
            let (remaining, short) = gas::expansion_balance(self.b, gas, fee);
            if short.branch(self.b) {
                return None;
            }
            self.hot.words = needed;
            self.hot.gas = remaining;
            return Some(true);
        }
        Some(false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataKind {
    Calldata,
    Returndata,
}

/// A runner can resolve a byte interval and its backing store together.
/// Only the borrowed view exposes reads. Return data must first be sliced.
#[derive(rcs::dsl::build::Lanes)]
pub struct DataWindow<S = DataSource> {
    base: Bits<32>,
    length: Bits<32>,
    source: S,
}

impl<S> DataWindow<S> {
    fn new(source: S, base: Wire, length: Wire) -> Self {
        Self {
            source,
            base: base.try_into().expect("byte base"),
            length: length.try_into().expect("byte length"),
        }
    }
}

#[derive(Clone, Copy)]
pub struct DataSource(Backing);

#[derive(Clone, Copy)]
enum Backing {
    Runner(DataKind),
    Frame(DataKind, Bits<61>),
    Rom(Bits<32>),
}

impl DataWindow {
    /// Use the runner's data_word hook for a window with authenticated bounds.
    pub fn runner(kind: DataKind, base: Wire, length: Wire) -> Self {
        Self::new(DataSource(Backing::Runner(kind)), base, length)
    }

    /// A slice of a published raw ROM image, in absolute byte coordinates.
    pub fn rom(image: Wire, base: Wire, length: Wire) -> Self {
        let image = image.try_into().expect("ROM image");
        Self::new(DataSource(Backing::Rom(image)), base, length)
    }

    /// Use the authenticated parent or returned child RAM record. Runners
    /// with a separate root input must resolve that case before calling this.
    pub fn frame(ctx: &mut Context<impl Config>, kind: DataKind) -> Self {
        let (memory, base, length) = ctx.frame_view(kind);
        let source = DataSource(Backing::Frame(kind, memory));
        Self {
            base,
            length,
            source,
        }
    }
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
pub struct ByteView<'v, 'a, 'cfg, C: Config, S = DataSource> {
    ctx: &'v mut Context<'a, 'cfg, C>,
    window: DataWindow<S>,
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
    // Successive expansion charges telescope to the price of the farther
    // end. Validate each range separately, including its zero-length rule.
    pub(crate) fn try_call_ranges(
        &mut self,
        start: Wire,
        size: Wire,
        dst: Wire,
        len: Wire,
    ) -> Option<[MemoryRange; 2]> {
        use rcs::dsl::build::id;
        let b = &mut *self.b;
        let input = gas::memory_request(b, start, size);
        let output = gas::memory_request(b, dst, len);
        let [words, fee] = b.call_sync(
            id!(gas::call_expansion),
            &[
                self.hot.memory_words(),
                input.needed.untyped(),
                output.needed.untyped(),
            ],
            [21, 34],
        );
        let gas = self.hot.gas;
        let fee = b.typed(fee);
        let (remaining, short) = gas::expansion_balance(b, gas, fee);
        let paid = short.not(b);
        if !gas::MemoryRequest::accept(b, &[input, output], Some(paid)) {
            return None;
        }
        self.hot.words = b.typed(words);
        self.hot.gas = remaining;
        let frame = self.hot.frame_id(b);
        Some(
            [(input.offset, size), (output.offset, len)]
                .map(|(offset, length)| MemoryRange::new(frame, offset, b.typed(length))),
        )
    }

    fn view(&mut self, window: DataWindow) -> ByteView<'_, 'a, 'cfg, C> {
        // A frame record supplies two zero-extended 26-bit fields, so
        // their sum fits in 27 bits. Other sources may use all 32 bits.
        if !matches!(window.source.0, Backing::Frame(..)) {
            window.base.checked_add(self.b, window.length);
        }
        ByteView { ctx: self, window }
    }

    // Keep the shared reader for the precompiles that need it. Inlining the
    // backing-store decisions there would duplicate the rest of each handler.
    pub fn calldata(&mut self) -> ByteView<'_, 'a, 'cfg, C> {
        let kind = DataKind::Calldata;
        let (base, len) = C::data_bounds(self, kind);
        self.view(DataWindow::runner(kind, base, len))
    }

    pub fn returndata(&mut self) -> ReturnData<'_, 'a, 'cfg, C> {
        let kind = DataKind::Returndata;
        let (base, len) = C::data_bounds(self, kind);
        ReturnData(self.view(DataWindow::runner(kind, base, len)))
    }

    pub(crate) fn load_calldata(&mut self, offset: Wire) -> Wire {
        let window = C::data_window(self, DataKind::Calldata);
        self.view(window).load_padded(offset)
    }

    pub(crate) fn copy_data(&mut self, kind: DataKind, dst: Wire, src: Wire, len: Wire) -> bool {
        let window = C::data_window(self, kind);
        let view = self.view(window);
        match kind {
            DataKind::Calldata => view.try_copy_to_memory(dst, src, len),
            DataKind::Returndata => ReturnData(view).try_copy_to_memory(dst, src, len),
        }
    }
}

impl<'v, 'a, 'cfg, C: OpcodeRunner> ReturnData<'v, 'a, 'cfg, C> {
    pub fn byte_len(&mut self) -> Wire {
        self.0.byte_len()
    }

    /// Even an empty slice must start at or before the end of the buffer.
    pub fn try_slice(mut self, offset: Wire, length: Wire) -> Option<ByteView<'v, 'a, 'cfg, C>> {
        // Reject nonzero high bits before using either low limb. The
        // checked differences cover offset == end and avoid a wrapped sum.
        assert!(matches!(length.bits(), gas::PAID_LENGTH_BITS | 256));
        let b = &mut *self.0.ctx.b;
        let (start, high) = b.typed::<256>(offset).split::<32, 224>(b);
        let (size, excess) = b.apply(split, (length, 32));
        let size = b.typed(size);
        let window = &mut self.0.window;
        let (left, past) = window.length.overflowing_sub(b, start);
        let (_, short) = left.overflowing_sub(b, size);
        let errors = join_words(
            b,
            &[high.untyped(), excess, past.untyped(), short.untyped()],
        );
        if !branch_zero(b, errors) {
            return None;
        }
        window.base = window.base.checked_add(b, start);
        window.length = size;
        Some(self.0)
    }
}

impl<C: Config, S: WordSource<C>> ByteView<'_, '_, '_, C, S> {
    /// Stack-width length in bytes.
    pub fn byte_len(&mut self) -> Wire {
        self.window.length.zero_extend::<256>(self.ctx.b).untyped()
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
        let window = DataWindow::new(crate::code::ImageWords(image), base, length);
        ByteView { ctx: self, window }
    }
}
