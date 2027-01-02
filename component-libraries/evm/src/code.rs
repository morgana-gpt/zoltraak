//! Sealed executable images are independent of the time-zero raw word catalogue.
#[doc(hidden)]
pub mod history;
#[doc(hidden)]
pub mod instruction;
use crate::{Bits, Wire, clocked};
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
    Clock, Clocked, Context, MemoryRange, bytes,
    bytes::stream::{PaidBytes, read_paid, take_word},
    hot::Registers,
    keccak::{Chunk, Keccak256},
};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag, Lanes, component, component_registry, helpers::*, id,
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
fn scan_byte(b: &mut Builder, carry: Bits<6>, byte: Bits<8>) -> (Bits<6>, Bits<1>) {
    let one = b.literal(1);
    let (remaining, start) = carry.overflowing_sub(b, one);
    let (size, prefix) = byte.split::<5, 3>(b);
    let push = b.literal(3);
    let is_push = prefix.equals(b, push);
    let size = size.zero_extend::<6>(b).checked_add(b, one);
    let none = b.literal(0);
    let skip = is_push.select(b, size, none);
    let next = start.select(b, skip, remaining);
    let dest = b.literal(0x5b);
    let dest = byte.equals(b, dest);
    (next, start.and(b, dest))
}

#[scoped]
fn scan(b: &mut Builder, word: Bits<256>, mut carry: Bits<6>) -> (Bits<6>, Bits<32>) {
    let mut flags = Vec::with_capacity(32);
    let mut word = word.untyped();
    for _ in 0..32 {
        let byte = if word.bits() == 8 {
            word
        } else {
            let (lo, hi) = b.apply(split, (word, 8));
            word = hi;
            lo
        };
        let (next, flag) = scan_byte(b, carry, b.typed(byte));
        carry = next;
        flags.push(flag.untyped());
    }
    let jumps = join_words(b, &flags);
    (carry, b.typed(jumps))
}

#[derive(Lanes)]
struct Progress {
    id: Bits<32>,
    count: Bits<32>,
    carry: Bits<6>,
    hash: Keccak256,
}

impl Progress {
    fn new(b: &mut Builder<impl Config>) -> Self {
        let [id] = history::allocate::apply(b, []);
        let id = b.to_wtns(id);
        let id = b.typed::<32>(id);
        let one = b.literal(1);
        id.checked_sub(b, one);
        Self {
            id,
            count: b.literal(0),
            carry: b.literal(0),
            hash: Keccak256::new(b),
        }
    }

    fn append(&mut self, b: &mut Builder<impl CallConvention>, time: Wire, chunk: Chunk) {
        let (carry, jumps) = scan(b, chunk.word, self.carry);
        self.carry = carry;
        self.count = self.count.checked_increment(b);
        history::put(
            b,
            self.id.untyped(),
            self.count.untyped(),
            time,
            chunk.word(),
            jumps.untyped(),
        );
        self.hash.update(b, chunk);
    }

    fn finish(self, b: &mut Builder<impl Config>, time: Wire, len: Bits<32>) -> SealedImage {
        let count = history::word_count(b, len.untyped());
        self.count.assert_equal(b, b.typed(count));
        let digest = self.hash.finish_stack(b);
        let header = zero(b, 32);
        let id = self.id.untyped();
        let byte_len = len.untyped();
        history::put(b, id, header, time, digest, byte_len);
        SealedImage {
            id,
            byte_len,
            digest,
        }
    }
}

/// The final word remains pending until the logical length fixes its padding.
#[must_use]
pub struct Pending {
    progress: Progress,
    last: Option<Bits<256>>,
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
        if let Some(previous) = image.last.replace(self.b.typed(word)) {
            let len = self.b.literal(32);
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
            let last_index = checked_sub(b, len.expect_width(32), one);
            let (lane, _) = b.apply(split, (last_index, 5));
            let lane = b.apply(zero_ext_high, (lane, 6));
            let used = checked_increment(b, lane);
            let chunk = Chunk::checked(b, last.untyped(), used);
            let tick = self.fresh_tick();
            pending.progress.append(self.b, tick, chunk);
        }
        let tick = self.fresh_tick();
        pending.progress.finish(self.b, tick, self.b.typed(len))
    }

    /// Resolve the account hash to a sealed image in this block.
    pub fn load_advised_code(&mut self, expected: Wire) -> SealedImage {
        let [id, byte_len] =
            self.call_clocked(id!(resolve), &[expected.expect_width(256)], [32, 32]);
        SealedImage {
            id,
            byte_len,
            digest: expected,
        }
    }

    /// Publish a paid frame slice, with no second copy of its bytes.
    pub fn load_memory_code(&mut self, range: MemoryRange) -> SealedImage {
        let input = PaidBytes::new(self, range);
        let [location, counters, identity] = input.frame.wires();
        let len = input.left.zero_extend::<32>(self.b);
        let p = Progress::new(self.b);
        load_stream(
            self,
            p,
            len.untyped(),
            [location, counters, identity, input.start.untyped()],
            id!(memory_step),
        )
    }

    /// Root deployment reads init code directly from the signed envelope.
    pub(crate) fn load_init(&mut self, data: crate::transaction::rlp::Range) -> SealedImage {
        let len = data.len(self.b);
        let offset = checked_narrow(self.b, data.start, 26);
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
        let [len] = history::source_len::apply(call.b, [p.id.untyped(), expected]);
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
    assert_equal(call.b, image.digest, expected);
    call.reply([image.id, image.byte_len]);
}

// Source metadata is fixed across steps. A memory source carries the three
// packed frame lanes. An initcode source uses the first lane for (image, end).
// Advice is indexed by the number of words already published.
#[derive(Lanes)]
struct Load {
    progress: Progress,
    byte_len: Bits<32>,
    left: Bits<32>,
    location: Bits<64>,
    counters: Bits<64>,
    identity: Bits<59>,
    start: Bits<26>,
}

fn load_stream<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    progress: Progress,
    len: Wire,
    [location, counters, identity, start]: [Wire; 4],
    step: Wire,
) -> SealedImage {
    let b = call.clock().b;
    let byte_len = b.typed::<32>(len);
    let empty = byte_len.is_zero(b);
    let target = select(b, empty.untyped(), id!(seal), step);
    let id = progress.id.untyped();
    let stream = Load {
        progress,
        byte_len,
        left: byte_len,
        location: b.typed(location),
        counters: b.typed(counters),
        identity: b.typed(identity),
        start: b.typed(start),
    };
    let digest: Bits<256> = call.call_record(target, stream);
    SealedImage {
        id,
        byte_len: len,
        digest: digest.untyped(),
    }
}

#[component(wtns_inputs=clocked::<Load>())]
pub fn advice_step(b: &mut Builder) {
    load_step(b, Source::Advice);
}

#[component(wtns_inputs=clocked::<Load>())]
pub fn memory_step(b: &mut Builder) {
    load_step(b, Source::Memory);
}

#[component(wtns_inputs=clocked::<Load>())]
pub fn init_step(b: &mut Builder) {
    load_step(b, Source::Transaction);
}

enum Source {
    Advice,
    Memory,
    Transaction,
}

fn load_step(b: &mut Builder<impl CallConvention>, source: Source) {
    let mut stream: Load = b.input_lanes(0);
    let (n, rest) = take_word(b, stream.left);
    let mut call = Clocked::receive(b);
    let chunk = match source {
        Source::Memory => {
            let frame = Registers {
                location: stream.location,
                counters: stream.counters,
                identity: stream.identity,
            };
            read_paid(&mut call, frame, stream.start, n)
        }
        Source::Transaction => {
            let (image, end) = stream.location.split::<32, 32>(call.b);
            let pos = stream.start.zero_extend::<32>(call.b);
            let [raw] = call.call_clocked(
                id!(crate::transaction::rlp::window),
                &[image.untyped(), pos.untyped(), end.untyped()],
                [264],
            );
            let raw = call.b.typed(raw);
            Chunk::from_window(call.b, raw, n)
        }
        Source::Advice => {
            let p = &stream.progress;
            let [word] = history::source_word::apply(call.b, [p.id.untyped(), p.count.untyped()]);
            let word = call.b.to_wtns(word);
            Chunk::checked(call.b, word, n.untyped())
        }
    };
    if !matches!(source, Source::Advice) {
        let size = n.zero_extend(call.b);
        stream.start = stream.start.checked_add(call.b, size);
    }
    let tick = call.fresh_tick();
    stream.progress.append(call.b, tick, chunk);
    stream.left = rest;
    let again = stream.left.is_zero(call.b).not(call.b);
    call.finish_record::<Bits<256>>(again, stream, id!(seal));
}

#[component(wtns_inputs=clocked::<Load>())]
pub fn seal(b: &mut Builder) {
    let stream: Load = b.input_lanes(0);
    let clear = b.literal(0);
    stream.left.assert_equal(b, clear);
    let mut call = Clocked::receive(b);
    let tick = call.fresh_tick();
    let image = stream.progress.finish(call.b, tick, stream.byte_len);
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
        let next = checked_increment(ctx.b, index);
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
    let (lane, index) = ctx.b.apply(split, (offset.expect_width(32), 5));
    (CodeWord::read(ctx, image, len, index), lane, len)
}

/// At most n - 1 bytes can come from the second word. Gate that prefix
/// before alignment, then the n-byte result. A missing first word implies
/// a missing second one, and the final physical word has canonical padding.
fn code_bytes(ctx: &mut Context<impl Config>, image: Wire, offset: Wire, n: usize) -> Wire {
    let (first, lane, len) = locate(ctx, image, offset);
    let raw = if n == 1 {
        first.word
    } else {
        let second = CodeWord::read(ctx, image, len, first.next);
        let (prefix, _) = ctx.b.apply(split, (second.word, 8 * (n - 1)));
        let prefix = second.gate(ctx.b, prefix);
        ctx.b.apply(join, (first.word, prefix))
    };
    let bytes = bytes::read::align(ctx.b, raw, lane, n);
    first.gate(ctx.b, bytes)
}

impl<C: Config> CodeReader for Context<'_, '_, C> {
    fn code_len(&mut self, image: Wire) -> Wire {
        let header = zero(self.b, 32);
        history::get(self, image, header).1
    }
    fn code_byte(&mut self, image: Wire, offset: Wire) -> Wire {
        code_bytes(self, image, offset, 1)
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
        let slot = checked_increment(ctx.b, index);
        history::get(ctx, self.0, slot).0
    }

    fn zero_padded(&self) -> bool {
        // Both code copy instructions expose the suffix through the seal.
        // Sealing checks the final word, including any unused lanes.
        true
    }
}

impl<C: Config> Context<'_, '_, C> {
    pub(crate) fn code_size_at_dispatch(&mut self) -> Wire {
        let header = zero(self.b, 32);
        let time = self.hot.clock.full(self.b);
        history::get_at(self.b, self.hot.code_id(), header, time).1
    }

    pub fn code_size(&mut self) -> Wire {
        let size = self.code_len(self.hot.code_id());
        self.b.apply(zero_ext_high, (size, 256))
    }

    /// Read n bytes following the current PC as a big-endian stack integer.
    /// The final physical word is canonically padded, missing words are zero.
    pub fn push_immediate(&mut self, n: usize) -> Wire {
        assert!((1..=32).contains(&n));
        let image = self.hot.code_id();
        let pc = checked_increment(self.b, self.hot.pc());
        let bytes = code_bytes(self, image, pc, n);
        let high = self.b.apply(zero_ext_low, (bytes, 256));
        self.b.apply(bytes::swap_bytes, high)
    }

    /// Return the candidate PC and a bit that checks the entire stack word.
    pub fn jump_target(&mut self, dst: Wire) -> (Wire, Wire) {
        let (pc, high) = self.b.apply(split, (dst.expect_width(256), 32));
        let fits = is_zero(self.b, high);
        let valid = self.is_jumpdest(self.hot.code_id(), pc);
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
        let matches = equals(self.b, prefix, marker);
        let bytes = self.b.constant(32, &[23]);
        let exact = equals(self.b, length, bytes);
        let big = self.b.apply(bytes::swap_bytes, raw);
        let payload = self.b.apply(split, (big, 72)).1;
        let address = self.b.apply(split, (payload, 160)).0;
        (self.b.and(matches, exact), address)
    }
}
