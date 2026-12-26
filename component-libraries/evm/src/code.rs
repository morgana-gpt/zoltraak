//! Sealed executable images are independent of the time-zero raw word catalogue.
#[doc(hidden)]
pub mod history;
use crate::Wire;
pub use history::close_images;

/// Each handle builds one immutable image. The caller authenticates the source
/// bytes and length, for example against an account's code hash or a RAM slice.
/// Finish the block with [`close_images`] to bind every publication and read.
///
/// ```
/// use evm::CodeLoader;
/// use rcs::dsl::build::AffineUN as Wire;
///
/// fn load_one_word(loader: &mut impl CodeLoader, word: Wire, len: Wire) -> Wire {
///     let mut image = loader.new_image();
///     loader.append_word(&mut image, word);
///     loader.seal_image(image, len)
/// }
/// ```
pub trait CodeLoader {
    /// State for an unfinished image. A loader spanning several components
    /// must authenticate this state at each handoff.
    type Pending;

    fn new_image(&mut self) -> Self::Pending;

    /// Append the next 32 bytes in code order, first byte in the low 8 bits.
    fn append_word(&mut self, image: &mut Self::Pending, word: Wire);

    /// Publish a fresh nonzero 32-bit ID. Require exactly ceil(byte_len / 32)
    /// words and zero unused bytes in the last word. A zero-length image has
    /// no words. The 32-bit byte length excludes any implicit STOPs.
    fn seal_image(&mut self, image: Self::Pending, byte_len: Wire) -> Wire;
}

/// All reads must refer to an image sealed before this access. Image IDs,
/// byte offsets and lengths are 32 bits. Only the account binding rolls back.
pub trait CodeReader {
    fn code_len(&mut self, image: Wire) -> Wire;

    /// Authenticated 8-bit byte, zero beyond the logical end of the image.
    fn code_byte(&mut self, image: Wire, offset: Wire) -> Wire;

    /// One iff the given offset is a JUMPDEST instruction in the image.
    /// A 0x5b inside PUSH data or an offset beyond the end returns zero.
    fn is_jumpdest(&mut self, image: Wire, offset: Wire) -> Wire;
}

use crate::{
    Clock, Clocked, Context, MemoryRange,
    bytes::{self, is_zero},
    channels::*,
    keccak::{self, Chunk, Keccak256},
};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag, component, component_registry, helpers::*, id,
    primitives::*, scoped,
};

component_registry!(pub IMAGES: [advice_step, memory_step, seal, history::close_step, history::closed, resolve]);

#[derive(Clone, Copy)]
pub struct SealedImage {
    pub id: Wire,
    pub byte_len: Wire,
    /// Big-endian EVM integer, e.g. for comparing against an account field.
    pub digest: Wire,
}

/// Carry is the number of PUSH data bytes still to skip. The borrow from
/// subtracting one identifies an instruction start, including PUSH0.
#[scoped]
fn scan_byte(b: &mut Builder, carry: Wire, byte: Wire) -> (Wire, Wire) {
    let one = b.constant(6, &[1]);
    let (remaining, start) = overflowing_sub(b, carry, one);
    let (size, prefix) = b.apply(split, (byte, 5));
    let push = b.constant(3, &[3]);
    let diff = b.apply(xor, (prefix, push));
    let is_push = is_zero(b, diff);
    let size = b.apply(zero_ext_high, (size, 6));
    let size = checked_add(b, size, one);
    let none = zero(b, 6);
    let skip = select(b, is_push, size, none);
    let next = select(b, start, skip, remaining);
    let dest = b.constant(8, &[0x5b]);
    let diff = b.apply(xor, (byte, dest));
    let dest = is_zero(b, diff);
    (next, b.and(start, dest))
}

#[scoped]
fn scan(b: &mut Builder, mut word: Wire, mut carry: Wire) -> (Wire, Wire) {
    let mut flags = Vec::with_capacity(32);
    for _ in 0..32 {
        let byte = if word.bits() == 8 {
            word
        } else {
            let (lo, hi) = b.apply(split, (word, 8));
            word = hi;
            lo
        };
        let (next, flag) = scan_byte(b, carry, byte);
        carry = next;
        flags.push(flag);
    }
    (carry, join_words(b, &flags))
}

struct Progress {
    id: Wire,
    count: Wire,
    carry: Wire,
    hash: Keccak256,
}

impl Progress {
    fn new(b: &mut Builder<impl Config>) -> Self {
        let [id] = history::allocate::apply(b, []);
        let id = b.to_wtns(id);
        let one = b.constant(32, &[1]);
        checked_sub(b, id, one);
        Self {
            id,
            count: zero(b, 32),
            carry: zero(b, 6),
            hash: Keccak256::new(b),
        }
    }

    fn append(&mut self, b: &mut Builder<impl CallConvention>, time: Wire, chunk: Chunk) {
        let (carry, jumps) = scan(b, chunk.word(), self.carry);
        self.carry = carry;
        self.count = bump(b, self.count);
        history::put(b, self.id, self.count, time, chunk.word(), jumps);
        self.hash.update(b, chunk);
    }

    fn finish(self, b: &mut Builder<impl Config>, time: Wire, len: Wire) -> SealedImage {
        let count = history::word_count(b, len);
        equal(b, self.count, count);
        let digest = self.hash.finish_stack(b);
        let header = zero(b, 32);
        history::put(b, self.id, header, time, digest, len);
        SealedImage {
            id: self.id,
            byte_len: len,
            digest,
        }
    }
}

/// The final word remains pending until the logical length fixes its padding.
#[must_use]
pub struct Pending {
    progress: Progress,
    last: Option<Wire>,
}

impl<C: CallConvention> CodeLoader for Context<'_, '_, C> {
    type Pending = Pending;
    fn new_image(&mut self) -> Pending {
        Pending {
            progress: Progress::new(self.b),
            last: None,
        }
    }

    fn append_word(&mut self, image: &mut Pending, word: Wire) {
        if let Some(previous) = image.last.replace(width(word, 256)) {
            let len = self.b.constant(6, &[32]);
            let tick = self.fresh_tick();
            image.progress.append(
                self.b,
                tick,
                Chunk {
                    word: previous,
                    len,
                },
            );
        }
    }

    fn seal_image(&mut self, image: Pending, byte_len: Wire) -> Wire {
        self.seal_code(image, byte_len).id
    }
}

impl<C: CallConvention> Context<'_, '_, C> {
    pub fn seal_code(&mut self, mut pending: Pending, len: Wire) -> SealedImage {
        if let Some(last) = pending.last {
            let b = &mut *self.b;
            let one = b.constant(32, &[1]);
            let last_index = checked_sub(b, width(len, 32), one);
            let (lane, _) = b.apply(split, (last_index, 5));
            let lane = b.apply(zero_ext_high, (lane, 6));
            let used = bump(b, lane);
            let chunk = Chunk::checked(b, last, used);
            let tick = self.fresh_tick();
            pending.progress.append(self.b, tick, chunk);
        }
        let tick = self.fresh_tick();
        pending.progress.finish(self.b, tick, len)
    }

    /// Resolve the account hash to a sealed image in this block.
    pub fn load_advised_code(&mut self, expected: Wire) -> SealedImage {
        let [id, byte_len] = self.call_clocked(id!(resolve), &[width(expected, 256)], [32, 32]);
        SealedImage {
            id,
            byte_len,
            digest: expected,
        }
    }

    /// Publish a paid frame slice, with no second copy of its bytes.
    pub fn load_memory_code(&mut self, range: MemoryRange) -> SealedImage {
        let [location, counters, identity, start, len] = keccak::paid(self, range);
        let len = self.b.apply(zero_ext_high, (len, 32));
        let p = Progress::new(self.b);
        load_stream(
            self,
            p,
            len,
            [location, counters, identity, start],
            id!(memory_step),
        )
    }

    /// Root deployment reads init code directly from the signed envelope.
    pub(crate) fn load_init(&mut self, data: crate::transaction::rlp::Range) -> SealedImage {
        let len = data.len(self.b);
        let offset = crate::account::narrow(self.b, data.start, 26);
        let source = self.b.apply(join, (data.image, data.end));
        let unused = [zero(self.b, 64), zero(self.b, 59)];
        let progress = Progress::new(self.b);
        load_stream(
            self,
            progress,
            len,
            [source, unused[0], unused[1], offset],
            id!(init_step),
        )
    }
}

// Reuse only helps repeated images. Budget one resolver per lookup and
// the full stream per distinct image when estimating worst-case costs.
#[component(wtns_inputs=[256,64,40])]
pub fn resolve(b: &mut Builder) {
    let expected = b.wtns_input(0);
    let [hint] = history::find::apply(b, [expected]);
    let id = b.to_wtns(hint);
    let missing = is_zero(b, id);
    let mut call = Clocked::receive(b);
    let image = if call.b.branch(missing) {
        let p = Progress::new(call.b);
        let [len] = history::source_len::apply(call.b, [p.id, expected]);
        let len = call.b.to_wtns(len);
        let empty = [64, 64, 59, 26].map(|n| zero(call.b, n));
        load_stream(&mut call, p, len, empty, id!(advice_step))
    } else {
        let time = call.fresh_tick();
        let slot = zero(call.b, 32);
        let (digest, byte_len) = history::get_at(call.b, id, slot, time);
        SealedImage {
            id,
            byte_len,
            digest,
        }
    };
    equal(call.b, image.digest, expected);
    call.reply([image.id, image.byte_len]);
}

fn load_stream<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    p: Progress,
    len: Wire,
    source: [Wire; 4],
    step: Wire,
) -> SealedImage {
    let b = call.clock().b;
    let empty = is_zero(b, len);
    let target = select(b, empty, id!(seal), step);
    let [loc, regs, frame, start] = source;
    let args = [
        p.id,
        p.count,
        p.carry,
        p.hash.state,
        p.hash.used,
        len,
        len,
        loc,
        regs,
        frame,
        start,
    ];
    let [digest] = call.call_clocked(target, &args, [256]);
    SealedImage {
        id: p.id,
        byte_len: len,
        digest,
    }
}

const LOAD: [usize; 13] = [32, 32, 6, 1600, 8, 32, 32, 64, 64, 59, 26, 64, 40];

fn progress(b: &Builder<impl Config>) -> Progress {
    let [id, count, carry, state, used] = std::array::from_fn(|i| b.wtns_input(i));
    Progress {
        id,
        count,
        carry,
        hash: Keccak256 { state, used },
    }
}

#[component(wtns_inputs=LOAD)]
pub fn advice_step(b: &mut Builder) {
    load_step(b, Source::Advice);
}

#[component(wtns_inputs=LOAD)]
pub fn memory_step(b: &mut Builder) {
    load_step(b, Source::Memory);
}

#[component(wtns_inputs=LOAD)]
pub fn init_step(b: &mut Builder) {
    load_step(b, Source::Transaction);
}

enum Source {
    Advice,
    Memory,
    Transaction,
}

fn load_step(b: &mut Builder<impl CallConvention>, source: Source) {
    let mut p = progress(b);
    let [len, left, loc, regs, frame, start] = std::array::from_fn(|i| b.wtns_input(5 + i));
    let (n, rest) = keccak::take_word(b, left);
    let mut call = Clocked::receive(b);
    let chunk = match source {
        Source::Memory => keccak::read_paid(&mut call, [loc, regs, frame], start, n),
        Source::Transaction => {
            let (image, end) = call.b.apply(split, (loc, 32));
            let pos = call.b.apply(zero_ext_high, (start, 32));
            let [raw] = call.call_clocked(
                id!(crate::transaction::rlp::window),
                &[image, pos, end],
                [264],
            );
            let raw = call.b.apply(split, (raw, 256)).0;
            let keep = keccak::mask(call.b, n);
            let word = call.b.and(raw, keep);
            Chunk { word, len: n }
        }
        Source::Advice => {
            let [word] = history::source_word::apply(call.b, [p.id, p.count]);
            let word = call.b.to_wtns(word);
            Chunk::checked(call.b, word, n)
        }
    };
    let next = if matches!(source, Source::Advice) {
        start
    } else {
        let size = call.b.apply(zero_ext_high, (n, 26));
        checked_add(call.b, start, size)
    };
    let tick = call.fresh_tick();
    p.append(call.b, tick, chunk);
    let done = is_zero(call.b, rest);
    let again = call.b.apply(not, done);
    let args = [
        p.id,
        p.count,
        p.carry,
        p.hash.state,
        p.hash.used,
        len,
        rest,
        loc,
        regs,
        frame,
        next,
    ];
    call.finish_loop(again, &args, (id!(seal), &args), [256]);
}

#[component(wtns_inputs=LOAD)]
pub fn seal(b: &mut Builder) {
    let p = progress(b);
    let len = b.wtns_input(5);
    let clear = zero(b, 32);
    equal(b, b.wtns_input(6), clear);
    let mut call = Clocked::receive(b);
    let tick = call.fresh_tick();
    let image = p.finish(call.b, tick, len);
    call.reply([image.digest]);
}

/// Slot zero authenticates the seal. A missing data word reads that slot
/// again, so every result derived from it must be gated by `present`.
struct CodeWord {
    next: Wire,
    present: Wire,
    word: Wire,
    jumps: Wire,
}

impl CodeWord {
    fn read(ctx: &mut Context<impl Config>, image: Wire, len: Wire, index: Wire) -> Self {
        // A physical word exists iff its first byte is before the end.
        // The first index has 27 bits. The second can reach 2^27, so
        // keep its byte address in 33 bits for the comparison.
        let bits = index.bits() + 5;
        let base = ctx.b.apply(zero_ext_low, (index, bits));
        let end = ctx.b.apply(zero_ext_high, (len, bits));
        let (_, present) = overflowing_sub(ctx.b, base, end);
        let index = ctx.b.apply(zero_ext_high, (index, 28));
        let next = bump(ctx.b, index);
        // The one-based slot is also the next zero-based word index.
        let header = zero(ctx.b, 28);
        let slot = select(ctx.b, present, next, header);
        let slot = ctx.b.apply(zero_ext_high, (slot, 32));
        let (word, jumps) = history::get(ctx, image, slot);
        Self {
            next,
            present,
            word,
            jumps,
        }
    }

    fn gate(&self, b: &mut Builder<impl Config>, value: Wire) -> Wire {
        let mask = b.apply(broadcast, (self.present, 0, value.bits()));
        b.and(mask, value)
    }
}

fn locate(ctx: &mut Context<impl Config>, image: Wire, offset: Wire) -> (CodeWord, Wire, Wire) {
    let len = ctx.code_len(image);
    let (lane, index) = ctx.b.apply(split, (width(offset, 32), 5));
    (CodeWord::read(ctx, image, len, index), lane, len)
}

/// At most n - 1 bytes can come from the second word. Gate that prefix
/// before alignment, then the n-byte result. A missing first word implies
/// a missing second one, and the final physical word has canonical padding.
fn code_bytes(
    ctx: &mut Context<impl Config>,
    image: Wire,
    offset: Wire,
    n: usize,
    high_bits: usize,
) -> Wire {
    let (first, lane, len) = locate(ctx, image, offset);
    let raw = if n == 1 {
        first.word
    } else {
        let second = CodeWord::read(ctx, image, len, first.next);
        let (prefix, _) = ctx.b.apply(split, (second.word, 8 * (n - 1)));
        let prefix = second.gate(ctx.b, prefix);
        ctx.b.apply(join, (first.word, prefix))
    };
    let bytes = bytes::read::align_window(ctx.b, raw, lane, n, high_bits);
    first.gate(ctx.b, bytes)
}

impl<C: Config> CodeReader for Context<'_, '_, C> {
    fn code_len(&mut self, image: Wire) -> Wire {
        let header = zero(self.b, 32);
        history::get(self, image, header).1
    }
    fn code_byte(&mut self, image: Wire, offset: Wire) -> Wire {
        code_bytes(self, image, offset, 1, 0)
    }
    fn is_jumpdest(&mut self, image: Wire, offset: Wire) -> Wire {
        let (record, lane, _) = locate(self, image, offset);
        let flags = bytes::read::lane_at(self.b, lane, record.jumps);
        record.gate(self.b, flags)
    }
}

/// Only a length check against the seal can construct this view.
pub struct ImageWords(pub(super) Wire);

impl<C: Config> bytes::WordSource<C> for ImageWords {
    fn read_word(&self, ctx: &mut Context<C>, index: Wire) -> Wire {
        let index = ctx.b.apply(zero_ext_high, (index, 32));
        let slot = bump(ctx.b, index);
        history::get(ctx, self.0, slot).0
    }
}

/// High bits of the byte offset checked by opcode fetch and each PUSH1–PUSH32.
/// They select one of 16 groups. The remaining bit selects within the group.
pub const OPCODE_OFFSET_BITS: usize = 4;

impl<C: Config> Context<'_, '_, C> {
    /// Only the dedicated fetch component splits by PC. Other callers of
    /// code_byte can have their own independent branch decisions.
    pub(crate) fn fetch_opcode(&mut self) -> Wire {
        code_bytes(self, self.hot.code, self.hot.pc, 1, OPCODE_OFFSET_BITS)
    }

    pub fn code_size(&mut self) -> Wire {
        let size = self.code_len(self.hot.code);
        self.b.apply(zero_ext_high, (size, 256))
    }

    /// Read n bytes following the current PC as a big-endian stack integer.
    /// The final physical word is canonically padded, missing words are zero.
    pub fn push_immediate(&mut self, n: usize) -> Wire {
        self.immediate(n, 0)
    }

    // Only the PUSH opcode chooses one width per component. A caller
    // reading several widths would multiply the paths for the same PC.
    pub(crate) fn opcode_immediate(&mut self, n: usize) -> Wire {
        self.immediate(n, OPCODE_OFFSET_BITS)
    }

    fn immediate(&mut self, n: usize, high_bits: usize) -> Wire {
        assert!((1..=32).contains(&n));
        let image = self.hot.code;
        let pc = bump(self.b, self.hot.pc);
        let bytes = code_bytes(self, image, pc, n, high_bits);
        let high = self.b.apply(zero_ext_low, (bytes, 256));
        self.b.apply(bytes::swap_bytes, high)
    }

    /// Return the candidate PC and a bit that checks the entire stack word.
    pub fn jump_target(&mut self, dst: Wire) -> (Wire, Wire) {
        let (pc, high) = self.b.apply(split, (width(dst, 256), 32));
        let fits = is_zero(self.b, high);
        let valid = self.is_jumpdest(self.hot.code, pc);
        (pc, self.b.and(fits, valid))
    }

    pub fn try_jumpdest(&mut self, dst: Wire) -> Option<Wire> {
        let (pc, ok) = self.jump_target(dst);
        self.b.branch(ok).then_some(pc)
    }
}

impl<C: Config> Context<'_, '_, C> {
    /// An EIP-7702 designation is exactly EF 01 00 followed by 20 bytes.
    /// Decode the first authenticated word in network order.
    pub fn delegation(&mut self, image: Wire) -> (Wire, Wire) {
        let length = self.code_len(image);
        let index = zero(self.b, 27);
        let first = CodeWord::read(self, image, length, index);
        let raw = first.gate(self.b, first.word);
        let marker = self.b.constant(24, &[0x01ef]);
        let prefix = self.b.apply(split, (raw, 24)).0;
        let matches = crate::account::same(self.b, prefix, marker);
        let bytes = self.b.constant(32, &[23]);
        let exact = crate::account::same(self.b, length, bytes);
        let big = self.b.apply(bytes::swap_bytes, raw);
        let payload = self.b.apply(split, (big, 72)).1;
        let address = self.b.apply(split, (payload, 160)).0;
        (self.b.and(matches, exact), address)
    }
}
