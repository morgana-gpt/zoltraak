//! Copies run on a paid destination range in the caller's frame.
//! Each step gathers its entire source before changing any destination word.
use super::*;
use crate::{Clock, Clocked};
use rcs::dsl::build::{CallConvention, component, component_registry, id};

component_registry!(pub COPIES: [mcopy_step, calldata_step, returndata_step, rom_step, image_step, copy_done]);

impl<C: CallConvention> Context<'_, '_, C> {
    /// Expand both ranges once and preserve the original source on overlap.
    /// The opcode charges base and per-word gas separately.
    #[must_use]
    pub fn try_mcopy(&mut self, dst: Wire, src: Wire, len: Wire) -> bool {
        let b = &mut *self.b;
        let (diff, backward) = overflowing_sub(b, width(src, 256), width(dst, 256));
        let last = select(b, backward, dst, src);
        if self.try_memory_range(last, len).is_none() {
            return false;
        }
        // Equal addresses still require expansion, even though no data moves.
        let b = &mut *self.b;
        let empty = is_zero(b, len);
        let same = is_zero(b, diff);
        let different = b.apply(not, same);
        let nonempty = b.apply(not, empty);
        let copy = b.and(different, nonempty);
        if b.branch(copy) {
            let src = low(self.b, src, 26);
            self.start_copy(id!(mcopy_step), dst, len, &[src, backward]);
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
        let dst = range.offset();
        let len = range.byte_len();
        let blank = zero(self.b, 32);
        let (id, length) = image.map_or((blank, blank), |img| (img.id, img.byte_len));
        let mut view = ByteView {
            ctx: self,
            source: crate::code::ImageWords(id),
            base: blank,
            length,
        };
        view.skip(src);
        view.start(dst, len, id!(image_step), &[id]);
    }

    fn start_copy(&mut self, target: Wire, dst: Wire, len: Wire, source: &[Wire]) {
        let [_, location, counters, identity] = self.hot.pack(self.b);
        let dst = low(self.b, dst, 26);
        let len = low(self.b, len, 26);
        let args = [location, counters, identity, dst, len, len];
        self.call_clocked(target, &[&args[..], source].concat(), []);
    }
}

impl<C: OpcodeRunner> ByteView<'_, '_, '_, C> {
    /// Copy this entire view into an already reserved output window.
    pub(crate) fn copy_whole(self, dst: &MemoryRange) {
        dst.pack(self.ctx);
        let len = dst.byte_len();
        let size = self.ctx.b.apply(zero_ext_high, (self.length, 256));
        equal(self.ctx.b, len, size);
        let empty = is_zero(self.ctx.b, len);
        if !self.ctx.b.branch(empty) {
            let worker = match self.source {
                DataKind::Calldata => id!(calldata_step),
                DataKind::Returndata => id!(returndata_step),
            };
            self.start(dst.offset(), len, worker, &[]);
        }
    }

    /// Copy from a zero-padded view. For returndata, first obtain a valid slice.
    #[must_use]
    pub fn try_copy_to_memory(mut self, dst: Wire, src: Wire, len: Wire) -> bool {
        self.skip(src);
        let target = match self.source {
            DataKind::Calldata => id!(calldata_step),
            DataKind::Returndata => id!(returndata_step),
        };
        self.copy(dst, len, target, &[])
    }
}

impl<C: OpcodeRunner> ReturnData<'_, '_, '_, C> {
    /// Validate the entire source before expanding RAM, even for an empty copy.
    #[must_use]
    pub fn try_copy_to_memory(self, dst: Wire, src: Wire, len: Wire) -> bool {
        self.try_slice(src, len)
            .is_some_and(|view| view.copy(dst, len, id!(returndata_step), &[]))
    }
}

impl<C: CallConvention> ByteView<'_, '_, '_, C, RomWords> {
    /// Copy from a published ROM image, padding bytes past the end with zero.
    #[must_use]
    pub fn try_copy_to_memory(mut self, dst: Wire, src: Wire, len: Wire) -> bool {
        self.skip(src);
        let image = self.source.0;
        self.copy(dst, len, id!(rom_step), &[image])
    }
}

impl<C: CallConvention> ByteView<'_, '_, '_, C, crate::code::ImageWords> {
    #[must_use]
    pub fn try_copy_to_memory(mut self, dst: Wire, src: Wire, len: Wire) -> bool {
        self.skip(src);
        let image = self.source.0;
        self.copy(dst, len, id!(image_step), &[image])
    }
}

#[component(wtns_inputs = [64, 64, 59, 26, 26, 26, 32, 32, 32, 64, 40])]
pub fn image_step(b: &mut Builder) {
    let image = b.wtns_input(8);
    view_step(b, crate::code::ImageWords(image), &[image]);
}

impl<C: CallConvention, S> ByteView<'_, '_, '_, C, S> {
    // Saturate in 256 bits so an enormous source address yields only zeroes.
    fn skip(&mut self, src: Wire) {
        let b = &mut *self.ctx.b;
        let limit = b.apply(zero_ext_high, (self.length, 256));
        let (_, inside) = overflowing_sub(b, width(src, 256), limit);
        let low = low(b, src, 32);
        let skip = select(b, inside, low, self.length);
        self.base = checked_add(b, self.base, skip);
        self.length = checked_sub(b, self.length, skip);
    }

    fn copy(self, dst: Wire, len: Wire, target: Wire, extra: &[Wire]) -> bool {
        if self.ctx.try_memory_range(dst, len).is_none() {
            return false;
        }
        let empty = is_zero(self.ctx.b, len);
        if !self.ctx.b.branch(empty) {
            self.start(dst, len, target, extra);
        }
        true
    }

    fn start(self, dst: Wire, len: Wire, target: Wire, extra: &[Wire]) {
        let src = [self.base, self.length];
        self.ctx
            .start_copy(target, dst, len, &[&src[..], extra].concat());
    }
}

// The common prefix is the three non-clock hot lanes, destination, total
// length and bytes left. Source arguments precede the ticket and live step.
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

#[component(wtns_inputs = [64, 64, 59, 26, 26, 26, 32, 32, 32, 64, 40])]
pub fn rom_step(b: &mut Builder) {
    let image = b.wtns_input(8);
    view_step(b, RomWords(image), &[image]);
}

fn view_step<C: CallConvention>(b: &mut Builder<C>, source: impl WordSource<C>, extra: &[Wire]) {
    let [base, len] = [6, 7].map(|i| b.wtns_input(i));
    let args = [&[base, len][..], extra].concat();
    let forward = zero(b, 1);
    step(b, &args, forward, |ctx, offset, chunk| {
        let b = &mut *ctx.b;
        let offset = b.apply(zero_ext_high, (offset, 32));
        let (_, inside) = overflowing_sub(b, offset, len);
        if !b.branch(inside) {
            return zero(b, chunk.bytes() * 8);
        }
        let address = checked_add(b, base, offset);
        let mut available = checked_sub(b, len, offset);
        if chunk.words.is_none() {
            let n = b.apply(zero_ext_high, (chunk.len, 32));
            available = min(b, available, n);
        }
        read::read(ctx, &source, address, chunk.bytes(), Some(available))
    });
}

#[component(wtns_inputs = [64, 64, 59, 26, 26, 26, 26, 1, 64, 40])]
pub fn mcopy_step(b: &mut Builder) {
    let src = b.wtns_input(6);
    let backward = b.wtns_input(7);
    step(b, &[src, backward], backward, |ctx, offset, chunk| {
        let address = checked_add(ctx.b, src, offset);
        // Only partial words need a bound. A full block is already paid.
        let available = chunk
            .words
            .is_none()
            .then(|| ctx.b.apply(zero_ext_high, (chunk.len, 32)));
        read::read(ctx, &read::Current, address, chunk.bytes(), available)
    });
}

#[component(wtns_inputs = [64, 40])]
pub fn copy_done(b: &mut Builder) {
    Clocked::receive(b).reply([]);
}

// A fragment uses a single word buffer and updates only the selected bytes.
struct Chunk {
    len: Wire,
    words: Option<usize>,
}

impl Chunk {
    fn bytes(&self) -> usize {
        self.words.unwrap_or(1) * 32
    }
}

fn step<C: CallConvention>(
    b: &mut Builder<C>,
    source: &[Wire],
    backward: Wire,
    gather: impl FnOnce(&mut Context<C>, Wire, &Chunk) -> Wire,
) {
    let [location, counters, identity, dst, len, left] = std::array::from_fn(|i| b.wtns_input(i));
    let done = checked_sub(b, len, left);
    // The leading edge is exclusive when walking backwards.
    let edge = select(b, backward, left, done);
    let edge = checked_add(b, dst, edge);
    let lane = low(b, edge, 5);
    let chunk = chunk(b, lane, left, backward);
    let left = checked_sub(b, left, chunk.len);
    let offset = select(b, backward, left, done);
    let address = checked_add(b, dst, offset);
    let (lane, mut index) = b.apply(split, (address, 5));

    let mut call = Clocked::receive(b);
    call.with_memory([location, counters, identity], |ctx| {
        let mut raw = gather(ctx, offset, &chunk);
        if let Some(words) = chunk.words {
            for _ in 1..words {
                let (word, rest) = ctx.b.apply(split, (raw, 256));
                ctx.store(index, word);
                index = bump(ctx.b, index);
                raw = rest;
            }
            ctx.store(index, raw);
        } else {
            write::fragment(ctx, index, lane, chunk.len, raw);
        }
    });

    let empty = is_zero(call.b, left);
    let again = call.b.apply(not, empty);
    let args = [location, counters, identity, dst, len, left];
    call.finish_loop(
        again,
        &[&args[..], source].concat(),
        (id!(copy_done), &[]),
        [],
    );
}

// Whole aligned destination words use direct stores. At either end copy
// only as far as the next destination word boundary in the chosen direction.
fn chunk(b: &mut Builder<impl Config>, lane: Wire, left: Wire, backward: Wire) -> Chunk {
    let word = b.constant(26, &[32]);
    let (_, short) = overflowing_sub(b, left, word);
    let aligned = is_zero(b, lane);
    let enough = b.apply(not, short);
    let whole = b.and(aligned, enough);
    if b.branch(whole) {
        let block = b.constant(26, &[128]);
        let (_, small) = overflowing_sub(b, left, block);
        return if b.branch(small) {
            Chunk {
                len: word,
                words: Some(1),
            }
        } else {
            Chunk {
                len: block,
                words: Some(4),
            }
        };
    }
    // Room minus one is 31 - lane going up or (lane - 1) mod 32 going down.
    let one = b.constant(5, &[1]);
    let down = wrapping_sub(b, lane, one);
    let up = b.apply(not, lane);
    let room = select(b, backward, down, up);
    let room = b.apply(zero_ext_high, (room, 26));
    let room = bump(b, room);
    Chunk {
        len: min(b, left, room),
        words: None,
    }
}

fn min(b: &mut Builder<impl Config>, x: Wire, y: Wire) -> Wire {
    let (_, less) = overflowing_sub(b, x, y);
    select(b, less, x, y)
}
