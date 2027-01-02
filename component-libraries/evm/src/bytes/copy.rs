//! Copies run on a paid destination range in the caller's frame.
//! Each step gathers its entire source before changing any destination word.
use super::*;
use crate::{Clock, Clocked};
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
enum Worker {
    Runner(Wire),
    Memory(Wire),
}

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
        let (diff, backward) = overflowing_sub(b, src.expect_width(256), dst.expect_width(256));
        let last = select(b, backward, dst, src);
        let Some(reservation) = self.reserve_memory(last, len) else {
            return false;
        };
        // For nonempty ranges the larger offset fits in 26 bits, so both
        // fit. Equality modulo 2^26 is exact. Ignore it for an empty range.
        // Equal addresses still pay for expansion before skipping the copy.
        let b = &mut *self.b;
        let diff = low(b, diff, 26);
        let same = is_zero(b, diff);
        let different = b.apply(not, same);
        let copy = b.and(different, reservation.nonempty.untyped());
        if b.branch(copy) {
            let src = low(self.b, src, 26);
            self.start_copy(Worker::Memory(id!(mcopy_step)), dst, len, &[src, backward]);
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
        self.start_copy(
            Worker::Memory(id!(image_step)),
            range.offset(),
            range.byte_len(),
            &[base.untyped(), available.untyped(), id],
        );
    }

    fn start_copy(&mut self, worker: Worker, dst: Wire, len: Wire, source: &[Wire]) {
        let (target, prefix) = match worker {
            Worker::Runner(id) => {
                let [a, c, d] = self.hot.registers(self.b).wires();
                (id, [a, c, d])
            }
            Worker::Memory(id) => (
                id,
                [
                    self.hot.memory_words(),
                    self.hot.frame_start(),
                    self.hot.depth(),
                ],
            ),
        };
        let dst = low(self.b, dst, 26);
        let len = low(self.b, len, 26);
        let args = [dst, len, len];
        self.call_clocked(target, &[&prefix[..], &args, source].concat(), []);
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
                self.start(dst, len, Worker::Runner(id!(calldata_step)), &[])
            }
            Backing::Runner(DataKind::Returndata) => {
                self.start(dst, len, Worker::Runner(id!(returndata_step)), &[])
            }
            Backing::Rom(image) => {
                self.start(dst, len, Worker::Memory(id!(rom_step)), &[image.untyped()])
            }
            Backing::Frame(kind, memory) => {
                let words = read::FrameWords::new(self.ctx, kind, memory);
                self.start(
                    dst,
                    len,
                    Worker::Memory(id!(frame_step)),
                    &words.into_lanes(),
                );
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
            view.start(dst, len, Worker::Memory(id!(rom_step)), &[image.untyped()])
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

#[component(wtns_inputs = [21, 40, 10, 26, 26, 26, 32, 32, 32, 64, 40])]
pub fn image_step(b: &mut Builder) {
    let image = b.wtns_input(8);
    view_step(b, crate::code::ImageWords(image), &[image]);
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

    fn start(self, dst: Wire, len: Wire, worker: Worker, extra: &[Wire]) {
        let src = [self.window.base.untyped(), self.window.length.untyped()];
        self.ctx
            .start_copy(worker, dst, len, &[&src[..], extra].concat());
    }
}

// Each prefix is followed by destination, total length and bytes left.
// Source arguments precede the ticket and live step.
#[component(wtns_inputs = [64, 64, 59, 26, 26, 26, 32, 32, 64, 40])]
pub fn calldata_step<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    view_step(b, DataKind::Calldata, &[]);
}

#[component(wtns_inputs = [64, 64, 59, 26, 26, 26, 32, 32, 64, 40])]
pub fn returndata_step<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    view_step(b, DataKind::Returndata, &[]);
}

// Depth and paid memory come from the same frame as base and len. Carry
// them unchanged in the clocked call rather than reopening the frame per word.
#[component(wtns_inputs = [21, 40, 10, 26, 26, 26, 32, 32, 10, 61, 64, 40])]
pub fn frame_step(b: &mut Builder) {
    let words: read::FrameWords = b.input_lanes(8);
    view_step(b, words, &words.into_lanes());
}

#[component(wtns_inputs = [21, 40, 10, 26, 26, 26, 32, 32, 32, 64, 40])]
pub fn rom_step(b: &mut Builder) {
    let image = b.wtns_input(8);
    view_step(b, RomWords(b.typed(image)), &[image]);
}

fn view_step<C: CallConvention>(b: &mut Builder<C>, source: impl WordSource<C>, extra: &[Wire]) {
    let [base, len] = [6, 7].map(|i| b.wtns_input(i));
    let args = [&[base, len][..], extra].concat();
    let forward = zero(b, 1);
    step(b, &args, forward, |ctx, offset, chunk, dst_lane| {
        let b = &mut *ctx.b;
        let offset = b.apply(zero_ext_high, (offset, 32));
        let (diff, inside) = overflowing_sub(b, offset, len);
        if !b.branch(inside) {
            return zero(b, chunk.bytes() * 8);
        }
        let address = checked_add(b, base, offset);
        let last = b.apply(not, diff);
        if let Chunk::Fragment { last: n, paired } = chunk {
            // The store already masks off bytes outside the requested
            // fragment. Only a short source needs a second mask for padding.
            let end = b.apply(zero_ext_high, (n, 32));
            let (_, short) = overflowing_sub(b, last, end);
            if !b.branch(short) {
                return fragment(ctx, &source, address, dst_lane, n, paired).0;
            }
            let last = low(b, last, 5);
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
            read::window(ctx, &source, address, chunk.bytes(), last)
        }
    });
}

#[component(wtns_inputs = [21, 40, 10, 26, 26, 26, 26, 1, 64, 40])]
pub fn mcopy_step(b: &mut Builder) {
    let src = b.wtns_input(6);
    let backward = b.wtns_input(7);
    step(
        b,
        &[src, backward],
        backward,
        |ctx, offset, chunk, dst_lane| {
            let address = checked_add(ctx.b, src, offset);
            if let Chunk::Fragment { last, paired } = chunk {
                fragment(ctx, &read::Current, address, dst_lane, last, paired).0
            } else {
                read::read(ctx, &read::Current, address, chunk.bytes(), None)
            }
        },
    );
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

#[component(wtns_inputs = [64, 40])]
pub fn copy_done(b: &mut Builder) {
    Clocked::receive(b).reply([]);
}

#[derive(Clone, Copy)]
enum Chunk {
    Words(usize),
    // Inclusive last byte relative to the start, 0 through 31.
    Fragment { last: Wire, paired: bool },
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
    source: &[Wire],
    backward: Wire,
    gather: impl FnOnce(&mut Context<C>, Wire, Chunk, Wire) -> Wire,
) {
    let prefix = std::array::from_fn(|i| b.wtns_input(i));
    let [dst, len, left] = [3, 4, 5].map(|i| b.wtns_input(i));
    let done = checked_sub(b, len, left);
    // The leading edge is exclusive when walking backwards.
    let cursor = select(b, backward, left, done);
    let edge = checked_add(b, dst, cursor);
    let lane = low(b, edge, 5);
    let (size, chunk) = chunk(b, lane, left, backward);
    let left = checked_sub(b, left, size);
    let offset = select(b, backward, left, done);
    // The forward-only workers have the very same wire for both.
    // A dynamic MCOPY direction still needs a second address.
    let address = if offset == cursor {
        edge
    } else {
        checked_add(b, dst, offset)
    };
    let (lane, mut index) = b.apply(split, (address, 5));

    // The component signature fixes the layout at circuit construction.
    // Restore only the fields used by RAM access in a built-in worker.
    let hot = match prefix.map(|x| x.bits()) {
        [64, 64, 59] => prefix,
        [21, 40, 10] => {
            let [words, born, depth] = prefix;
            let counters = b.apply(zero_ext_low, (words, 64));
            let identity = b.apply(join, (born, depth));
            let identity = b.apply(zero_ext_high, (identity, 59));
            [zero(b, 64), counters, identity]
        }
        _ => unreachable!("unknown copy prefix"),
    };
    let mut call = Clocked::receive(b);
    call.with_memory(hot, |ctx| {
        let mut raw = gather(ctx, offset, chunk, lane);
        match chunk {
            Chunk::Fragment { last, paired } => {
                write::fragment(ctx, index, lane, last, paired, raw)
            }
            Chunk::Words(words) => {
                for _ in 1..words {
                    let (word, rest) = ctx.b.apply(split, (raw, 256));
                    ctx.store(index, word);
                    index = checked_increment(ctx.b, index);
                    raw = rest;
                }
                ctx.store(index, raw);
            }
        }
    });

    let empty = is_zero(call.b, left);
    let again = call.b.apply(not, empty);
    let args = [dst, len, left];
    call.finish_loop(
        again,
        &[&prefix[..], &args, source].concat(),
        (id!(copy_done), &[]),
        [],
    );
}

// Use direct stores for whole words. When at most 32 bytes remain, gather
// them all before writing either destination word, including on overlap.
fn chunk(b: &mut Builder<impl Config>, lane: Wire, left: Wire, backward: Wire) -> (Wire, Chunk) {
    let word = b.constant(26, &[32]);
    let (_, short) = overflowing_sub(b, left, word);
    let aligned = is_zero(b, lane);
    let enough = b.apply(not, short);
    let whole = b.and(aligned, enough);
    if b.branch(whole) {
        let block = b.constant(26, &[128]);
        let (_, small) = overflowing_sub(b, left, block);
        return if b.branch(small) {
            (word, Chunk::Words(1))
        } else {
            (block, Chunk::Words(4))
        };
    }
    // Room minus one is 31 - lane going up or (lane - 1) mod 32 going down.
    let one = b.constant(5, &[1]);
    let down = wrapping_sub(b, lane, one);
    let up = b.apply(not, lane);
    let room = select(b, backward, down, up);
    // Work with inclusive ends. The high part of left - 1 is zero
    // exactly when the entire remainder fits in one 32-byte buffer.
    let one = b.constant(26, &[1]);
    let remaining = checked_sub(b, left, one);
    let (end, high) = b.apply(split, (remaining, 5));
    let fits = is_zero(b, high);
    let (_, crosses) = overflowing_sub(b, room, end);
    let pair = b.and(fits, crosses);
    let paired = b.branch(pair);
    let last = select(b, fits, end, room);
    let last_wide = b.apply(zero_ext_high, (last, 6));
    let len = checked_increment(b, last_wide);
    let len = b.apply(zero_ext_high, (len, 26));
    (len, Chunk::Fragment { last, paired })
}
