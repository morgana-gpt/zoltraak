//! Copies run on a paid destination range in the caller's frame.
//! Each step gathers its entire source before changing any destination word.
use super::*;
use crate::{Clock, Clocked, clocked, hot::Registers};
use rcs::dsl::build::{
    CallConvention, Lanes, component, component_registry,
    helpers::{is_zero, zero},
    id,
};

// The block runner always reads returndata from the child frame. Only
// generic runners use the return worker that calls data_word.
component_registry!(pub(crate) FRAME_COPIES: [
    mcopy_step, calldata_step, rom_step, image_step, copy_done, frame_step,
]);
component_registry!(pub COPIES: [...FRAME_COPIES, returndata_step]);

// A custom data_word hook can inspect the whole cursor. Built-in workers
// only use the destination RAM extent, birth and depth, plus the live clock.
trait CopyFrame: Copy + Lanes {
    fn capture(ctx: &mut Context<impl Config>) -> Self;
    fn registers(self, b: &mut Builder<impl Config>) -> Registers;
}

impl CopyFrame for Registers {
    fn capture(ctx: &mut Context<impl Config>) -> Self {
        ctx.hot.registers(ctx.b)
    }

    fn registers(self, _: &mut Builder<impl Config>) -> Registers {
        self
    }
}

#[derive(Clone, Copy, Lanes)]
struct RamFrame {
    words: Bits<21>,
    born: Bits<40>,
    depth: Bits<10>,
}

impl CopyFrame for RamFrame {
    fn capture(ctx: &mut Context<impl Config>) -> Self {
        Self {
            words: ctx.hot.words,
            born: ctx.hot.born,
            depth: ctx.hot.depth,
        }
    }

    fn registers(self, b: &mut Builder<impl Config>) -> Registers {
        let counters = self.words.pad_low(b);
        let frame = self.born.join::<10, 50>(b, self.depth);
        let identity = frame.zero_extend(b);
        Registers {
            location: b.literal(0),
            counters,
            identity,
        }
    }
}

#[derive(Lanes)]
struct CopyStep<F, S> {
    frame: F,
    dst: Bits<26>,
    len: Bits<26>,
    left: Bits<26>,
    input: S,
}

#[derive(Lanes)]
struct Move {
    src: Bits<26>,
    backward: Bits<1>,
}

type MemoryCopy = CopyStep<RamFrame, Move>;
type RunnerCopy = CopyStep<Registers, DataWindow<()>>;
type FrameCopy = CopyStep<RamFrame, DataWindow<read::FrameWords>>;
type ImageCopy = CopyStep<RamFrame, DataWindow<Bits<32>>>;

// Padded copies saturate at EOF. Compare the full stack offset before
// narrowing, so even an address with only high bits set yields zero bytes.
fn available_bytes(b: &mut Builder<impl Config>, size: Bits<32>, src: Bits<256>) -> Bits<32> {
    let limit = size.zero_extend(b);
    let (left, past) = limit.overflowing_sub(b, src);
    let left = left.low(b);
    let empty = b.literal(0);
    past.select(b, empty, left)
}

impl<C: CallConvention> Context<'_, '_, C> {
    // Expansion proves a nonempty destination. Otherwise use the length
    // bit already checked by the reservation, including for an empty range.
    pub(crate) fn try_copy_range(&mut self, dst: Wire, len: Wire) -> Option<(MemoryRange, bool)> {
        let dst = self.reserve_memory(dst, len)?;
        let empty = dst.nonempty.not(self.b).untyped();
        let copy = dst.grew || !self.b.branch(empty);
        Some((dst.range, copy))
    }

    /// Expand both ranges once and preserve the original source on overlap.
    /// The opcode charges base and per-word gas separately.
    #[must_use]
    pub fn try_mcopy(&mut self, dst: Wire, src: Wire, len: Wire) -> bool {
        let b = &mut *self.b;
        let src = b.typed::<256>(src);
        let dst = b.typed::<256>(dst);
        let (diff, backward) = src.overflowing_sub(b, dst);
        let last = backward.select(b, dst, src);
        let Some(reservation) = self.reserve_memory(last.untyped(), len) else {
            return false;
        };
        // For nonempty ranges the larger offset fits in 26 bits, so both
        // fit. Equality modulo 2^26 is exact. Ignore it for an empty range.
        // Equal addresses still pay for expansion before skipping the copy.
        let b = &mut *self.b;
        let different = diff.low::<26>(b).is_zero(b).not(b);
        let copy = different.and(b, reservation.nonempty);
        if copy.branch(b) {
            let src = src.low(b);
            self.start_copy::<RamFrame>(
                id!(mcopy_step),
                dst.untyped(),
                len,
                Move { src, backward },
            );
        }
        true
    }

    // CODECOPY can always pad its source. Check the destination first so
    // empty or faulting copies never open the code image. Only distinct
    // stack slots have used the dispatch step, never this image header.
    #[must_use]
    pub(crate) fn try_codecopy(&mut self, dst: Wire, src: Wire, len: Wire) -> bool {
        let Some((range, copy)) = self.try_copy_range(dst, len) else {
            return false;
        };
        if copy {
            let size = self.code_size_at_dispatch();
            self.copy_image(range, src, self.hot.code_id(), size);
        }
        true
    }

    /// EXTCODECOPY has paid for this nonempty range before loading code.
    /// An absent image has a zero-length source. The image worker then
    /// writes zeroes without reading any image header or word.
    pub(crate) fn copy_external_code(
        &mut self,
        range: MemoryRange,
        src: Wire,
        image: Option<crate::code::SealedImage>,
    ) {
        let blank = zero(self.b, 32);
        let (id, length) = image.map_or((blank, blank), |img| (img.id, img.byte_len));
        self.copy_image(range, src, id, length);
    }

    fn copy_image(&mut self, range: MemoryRange, src: Wire, id: Wire, size: Wire) {
        // A positive remainder proves src fits in 32 bits. With no bytes
        // left, view_step ignores the address, so no clamp is needed here.
        let b = &mut *self.b;
        let src = b.typed(src);
        let available = available_bytes(b, b.typed(size), src);
        let base = src.low::<32>(b);
        let input = DataWindow {
            base,
            length: available,
            source: b.typed::<32>(id),
        };
        self.start_copy::<RamFrame>(id!(image_step), range.offset(), range.byte_len(), input);
    }

    // The caller has already reserved the nonempty range. Its end fits
    // in 26 bits, so dropping the high bits here needs no second check.
    fn start_copy<F: CopyFrame>(&mut self, target: Wire, dst: Wire, len: Wire, input: impl Lanes) {
        let frame = F::capture(self);
        let dst = self.b.typed::<256>(dst).low(self.b);
        // A positive per-word charge can already have reduced the stack
        // length to 37 bits. Both inputs retain the low 26 bits.
        let len = low(self.b, len, 26);
        let len = self.b.typed(len);
        let args = CopyStep {
            frame,
            dst,
            len,
            left: len,
            input,
        };
        self.call_record::<()>(target, args);
    }
}

impl<C: OpcodeRunner> Context<'_, '_, C> {
    // IDENTITY returns exactly its input in a fresh child. Keep one
    // authenticated view for the gas quote, reservation and copy.
    pub(crate) fn try_identity(&mut self) -> Option<MemoryRange> {
        let base = self.b.constant(32, &[15]);
        if !self.try_charge(base) {
            return None;
        }
        let window = C::data_window(self, DataKind::Calldata);
        let view = self.view(window);
        let b = &mut *view.ctx.b;
        let size = OutputSize::new(b, view.window.length);
        // At most 2^27 words even for the largest u32 input.
        let fee: Bits<32> = gas::triple(b, size.words);
        if !view.ctx.try_charge(fee.untyped()) {
            return None;
        }
        let output = size.reserve(view.ctx);
        let empty = is_zero(view.ctx.b, view.ctx.hot.memory_words());
        if !view.ctx.b.branch(empty) {
            view.start_data(output.offset(), output.byte_len());
        }
        Some(output)
    }
}

impl<C: OpcodeRunner> ByteView<'_, '_, '_, C> {
    fn start_data(self, dst: Wire, len: Wire) {
        match self.window.source.0 {
            Backing::Runner(DataKind::Calldata) => {
                self.start::<Registers>(dst, len, id!(calldata_step), ())
            }
            Backing::Runner(DataKind::Returndata) => {
                self.start::<Registers>(dst, len, id!(returndata_step), ())
            }
            Backing::Rom(image) => self.start::<RamFrame>(dst, len, id!(rom_step), image),
            Backing::Frame(kind, memory) => {
                let words = read::FrameWords::new(self.ctx, kind, memory);
                self.start::<RamFrame>(dst, len, id!(frame_step), words);
            }
        }
    }

    /// Copy from a zero-padded view. For returndata, first obtain a valid slice.
    #[must_use]
    pub fn try_copy_to_memory(mut self, dst: Wire, src: Wire, len: Wire) -> bool {
        self.skip(src);
        self.copy(dst, len, Self::start_data)
    }
}

impl<C: OpcodeRunner> ReturnData<'_, '_, '_, C> {
    /// Validate the entire source before expanding RAM, even for an empty copy.
    #[must_use]
    pub fn try_copy_to_memory(self, dst: Wire, src: Wire, len: Wire) -> bool {
        self.try_slice(src, len)
            .is_some_and(|view| view.copy(dst, len, ByteView::start_data))
    }
}

impl<C: CallConvention> ByteView<'_, '_, '_, C, RomWords> {
    /// Copy from a published ROM image, padding bytes past the end with zero.
    #[must_use]
    pub fn try_copy_to_memory(mut self, dst: Wire, src: Wire, len: Wire) -> bool {
        self.skip(src);
        let image = self.window.source.0;
        self.copy(dst, len, |view, dst, len| {
            view.start::<RamFrame>(dst, len, id!(rom_step), image)
        })
    }
}

impl<C: CallConvention> ByteView<'_, '_, '_, C, crate::code::ImageWords> {
    #[must_use]
    pub fn try_copy_to_memory(self, dst: Wire, src: Wire, len: Wire) -> bool {
        let Some((range, copy)) = self.ctx.try_copy_range(dst, len) else {
            return false;
        };
        if copy {
            self.ctx.copy_image(
                range,
                src,
                self.window.source.0,
                self.window.length.untyped(),
            );
        }
        true
    }
}

#[component(wtns_inputs=clocked::<ImageCopy>())]
pub fn image_step(b: &mut Builder) {
    let task: ImageCopy = b.input_lanes(0);
    let image = crate::code::ImageWords(task.input.source.untyped());
    view_step(b, task, image);
}

impl<C: CallConvention, S> ByteView<'_, '_, '_, C, S> {
    fn skip(&mut self, src: Wire) {
        let b = &mut *self.ctx.b;
        let window = &mut self.window;
        // Clamp the offset itself because the base remains meaningful
        // even when the view is exhausted. Compare before narrowing.
        let src = b.typed::<256>(src);
        let limit = window.length.zero_extend(b);
        let (_, inside) = src.overflowing_sub(b, limit);
        let low = src.low(b);
        let skip = inside.select(b, low, window.length);
        window.base = window.base.checked_add(b, skip);
        window.length = window.length.checked_sub(b, skip);
    }

    fn copy(self, dst: Wire, len: Wire, start: impl FnOnce(Self, Wire, Wire)) -> bool {
        let Some((_, copy)) = self.ctx.try_copy_range(dst, len) else {
            return false;
        };
        if copy {
            start(self, dst, len);
        }
        true
    }

    fn start<F: CopyFrame>(self, dst: Wire, len: Wire, target: Wire, source: impl Lanes) {
        let input = DataWindow {
            base: self.window.base,
            length: self.window.length,
            source,
        };
        self.ctx.start_copy::<F>(target, dst, len, input);
    }
}

#[component(wtns_inputs=clocked::<RunnerCopy>())]
pub fn calldata_step<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    let task: RunnerCopy = b.input_lanes(0);
    view_step(b, task, DataKind::Calldata);
}

#[component(wtns_inputs=clocked::<RunnerCopy>())]
pub fn returndata_step<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    let task: RunnerCopy = b.input_lanes(0);
    view_step(b, task, DataKind::Returndata);
}

// Depth and paid memory come from the same frame as base and len. Carry
// them unchanged in the clocked call rather than reopening the frame per word.
#[component(wtns_inputs=clocked::<FrameCopy>())]
pub fn frame_step(b: &mut Builder) {
    let task: FrameCopy = b.input_lanes(0);
    let source = task.input.source;
    view_step(b, task, source);
}

#[component(wtns_inputs=clocked::<ImageCopy>())]
pub fn rom_step(b: &mut Builder) {
    let task: ImageCopy = b.input_lanes(0);
    let source = RomWords(task.input.source);
    view_step(b, task, source);
}

fn view_step<C: CallConvention>(
    b: &mut Builder<C>,
    task: CopyStep<impl CopyFrame, DataWindow<impl Lanes>>,
    source: impl WordSource<C>,
) {
    let base = task.input.base;
    let len = task.input.length;
    let forward = b.literal(0);
    step(b, task, forward, |ctx, offset, chunk, dst_lane| {
        let b = &mut *ctx.b;
        let offset = offset.zero_extend::<32>(b);
        let (diff, inside) = offset.overflowing_sub(b, len);
        if !inside.branch(b) {
            return zero(b, chunk.bytes() * 8);
        }
        let address = base.checked_add(b, offset).untyped();
        let last = diff.not(b);
        if let Chunk::Fragment { last: n, paired } = chunk {
            // The store already masks off bytes outside the requested
            // fragment. Only a short source needs a second mask for padding.
            let end = n.zero_extend(b);
            let (_, short) = last.overflowing_sub(b, end);
            if !short.branch(b) {
                return fragment(ctx, &source, address, dst_lane, n.untyped(), paired).0;
            }
            let last = last.low::<5>(b).untyped();
            let (data, crossed) = fragment(ctx, &source, address, dst_lane, last, paired);
            // At most 32 bytes are requested. Once the live part enters
            // word two, its checked padding covers the rest. With one
            // word the rotation can wrap back to nonzero prefix bytes.
            if crossed && source.zero_padded() {
                return data;
            }
            // A short source can stop on either side of the word boundary.
            // Zero its missing bytes even when the requested span wraps.
            let b = &mut *ctx.b;
            let mask = if paired {
                let (end, wraps) = overflowing_add(b, dst_lane, last);
                let prefix = through(b, end);
                let suffix = write::from_lane(b, dst_lane);
                // On a wrap these ranges are disjoint. Otherwise their
                // union covers all lanes and we want their intersection.
                let diff = b.apply(xor, (prefix, suffix));
                let same_word = b.apply(not, wraps);
                let invert = b.apply(broadcast, (same_word, 0, 256));
                b.apply(xor, (diff, invert))
            } else {
                let end = checked_add(b, dst_lane, last);
                through(b, end)
            };
            b.and(data, mask)
        } else {
            read::window(ctx, &source, address, chunk.bytes(), last.untyped())
        }
    });
}

#[component(wtns_inputs=clocked::<MemoryCopy>())]
pub fn mcopy_step(b: &mut Builder) {
    let task: MemoryCopy = b.input_lanes(0);
    let src = task.input.src;
    let backward = task.input.backward;
    step(b, task, backward, |ctx, offset, chunk, dst_lane| {
        let address = src.checked_add(ctx.b, offset).untyped();
        if let Chunk::Fragment { last, paired } = chunk {
            fragment(
                ctx,
                &read::Current,
                address,
                dst_lane,
                last.untyped(),
                paired,
            )
            .0
        } else {
            read::read(ctx, &read::Current, address, chunk.bytes(), None)
        }
    });
}

// A fragment is at most 32 bytes. Place it in destination lanes modulo
// 32 so both ends of a short crossing copy can share the same rotation.
// Return whether the source crossed into a second word.
fn fragment<C: Config>(
    ctx: &mut Context<C>,
    source: &impl WordSource<C>,
    address: Wire,
    dst_lane: Wire,
    last: Wire,
    paired: bool,
) -> (Wire, bool) {
    let (src_lane, index) = ctx.b.apply(split, (address, 5));
    let (_, crosses) = overflowing_add(ctx.b, src_lane, last);
    let two = ctx.b.branch(crosses);
    let mut word = source.read_word(ctx, index).expect_width(256);
    let shift = wrapping_sub(ctx.b, src_lane, dst_lane);
    if two {
        let next = checked_increment(ctx.b, index);
        let second = source.read_word(ctx, next).expect_width(256);
        if !paired {
            // Only the source crosses, so src_lane > dst_lane.
            let data = ctx.b.apply(join, (word, second));
            return (read::align_bytes(ctx.b, data, shift, 32, true), true);
        }
        // Lanes below src_lane come from the second word. The two live
        // ranges are disjoint because they contain at most 32 bytes in all.
        let first = write::from_lane(ctx.b, src_lane);
        word = write::blend(ctx.b, second, word, first);
    }
    (rotate(ctx.b, word, shift), two)
}

// Place source bytes in destination lanes modulo 32. A caller that needs
// fewer than 32 bytes supplies the destination mask after this rotation.
pub(crate) fn rotate(b: &mut Builder<impl Config>, mut word: Wire, shift: Wire) -> Wire {
    for i in 0..5 {
        let (lo, hi) = b.apply(split, (word, 8 << i));
        let rotated = b.apply(join, (hi, lo));
        let flag = b.apply(broadcast, (shift, i, 1));
        word = read::shift_step(b, flag, rotated, word, i == 4);
    }
    word
}

#[component(wtns_inputs=clocked::<()>())]
pub fn copy_done(b: &mut Builder) {
    Clocked::receive(b).reply([]);
}

#[derive(Clone, Copy)]
enum Chunk {
    Words(usize),
    // Inclusive last byte relative to the start, 0 through 31.
    Fragment { last: Bits<5>, paired: bool },
}

impl Chunk {
    fn bytes(self) -> usize {
        match self {
            Self::Words(n) => n * 32,
            Self::Fragment { .. } => 32,
        }
    }
}

fn step<C: CallConvention>(
    b: &mut Builder<C>,
    mut task: CopyStep<impl CopyFrame, impl Lanes>,
    backward: Bits<1>,
    gather: impl FnOnce(&mut Context<C>, Bits<26>, Chunk, Wire) -> Wire,
) {
    let done = task.len.checked_sub(b, task.left);
    // The leading edge is exclusive when walking backwards.
    let cursor = backward.select(b, task.left, done);
    let edge = task.dst.checked_add(b, cursor);
    let lane = edge.low(b);
    let (size, chunk) = chunk(b, lane, task.left, backward);
    task.left = task.left.checked_sub(b, size);
    let offset = backward.select(b, task.left, done);
    // The forward-only workers have the very same wire for both.
    // A dynamic MCOPY direction still needs a second address.
    let address = if offset == cursor {
        edge
    } else {
        task.dst.checked_add(b, offset)
    };
    let (lane, mut index) = address.split::<5, 21>(b);
    let hot = task.frame.registers(b);
    let mut call = Clocked::receive(b);
    call.with_memory(hot, |ctx| {
        let mut raw = gather(ctx, offset, chunk, lane.untyped());
        match chunk {
            Chunk::Fragment { last, paired } => write::fragment(
                ctx,
                index.untyped(),
                lane.untyped(),
                last.untyped(),
                paired,
                raw,
            ),
            Chunk::Words(words) => {
                for _ in 1..words {
                    let (word, rest) = ctx.b.apply(split, (raw, 256));
                    ctx.store(index.untyped(), word);
                    index = index.checked_increment(ctx.b);
                    raw = rest;
                }
                ctx.store(index.untyped(), raw);
            }
        }
    });
    let again = task.left.is_zero(call.b).not(call.b);
    call.finish_loop(
        again.untyped(),
        &task.into_lanes(),
        (id!(copy_done), &[]),
        [],
    );
}

// Use direct stores for whole words. When at most 32 bytes remain, gather
// them all before writing either destination word, including on overlap.
fn chunk(
    b: &mut Builder<impl Config>,
    lane: Bits<5>,
    left: Bits<26>,
    backward: Bits<1>,
) -> (Bits<26>, Chunk) {
    let word = b.literal(32);
    let (_, short) = left.overflowing_sub(b, word);
    let aligned = lane.is_zero(b);
    let enough = short.not(b);
    let whole = aligned.and(b, enough);
    if whole.branch(b) {
        let block = b.literal(128);
        let (_, small) = left.overflowing_sub(b, block);
        return if small.branch(b) {
            (word, Chunk::Words(1))
        } else {
            (block, Chunk::Words(4))
        };
    }
    // Room minus one is 31 - lane going up or (lane - 1) mod 32 going down.
    let one = b.constant(5, &[1]);
    let down = wrapping_sub(b, lane.untyped(), one);
    let up = lane.not(b);
    let room = backward.select(b, b.typed(down), up);
    // Work with inclusive ends. The high part of left - 1 is zero
    // exactly when the entire remainder fits in one 32-byte buffer.
    let one = b.literal(1);
    let remaining = left.checked_sub(b, one);
    let (end, high) = remaining.split::<5, 21>(b);
    let fits = high.is_zero(b);
    let (_, crosses) = room.overflowing_sub(b, end);
    let pair = fits.and(b, crosses);
    let paired = pair.branch(b);
    let last = fits.select(b, end, room);
    let last_wide = last.zero_extend::<6>(b);
    let len = last_wide.checked_increment(b).zero_extend(b);
    (len, Chunk::Fragment { last, paired })
}
