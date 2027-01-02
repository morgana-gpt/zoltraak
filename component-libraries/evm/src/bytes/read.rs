//! Fetch each intersecting word once, then align the whole window in byte steps.
use super::*;
use crate::Rom;

/// Source for a byte view. The view supplies absolute word indices and
/// owns the byte bounds. The first byte of each 256-bit word is low.
pub trait WordSource<C: Config> {
    fn read_word(&self, ctx: &mut Context<C>, index: Wire) -> Wire;

    /// True only if every view of this source ends at a boundary whose
    /// unused bytes in the last physical word are constrained to zero.
    fn zero_padded(&self) -> bool {
        false
    }
}

pub(super) struct Current;

impl<C: Config> WordSource<C> for Current {
    fn read_word(&self, ctx: &mut Context<C>, index: Wire) -> Wire {
        ctx.load(index)
    }
}

impl<C: OpcodeRunner> WordSource<C> for DataKind {
    fn read_word(&self, ctx: &mut Context<C>, index: Wire) -> Wire {
        let index = ctx.b.apply(zero_ext_high, (index, 32));
        C::data_word(ctx, *self, index)
    }
}

// The copy ticket carries the same depth, frame birth and paid extent
// for every step. Only derive the depth when there is an actual read.
#[derive(Clone, Copy, rcs::dsl::build::Lanes)]
pub(super) struct FrameWords {
    depth: Bits<10>,
    memory: Bits<61>,
}

impl FrameWords {
    pub fn new(ctx: &mut Context<impl Config>, kind: DataKind, memory: Bits<61>) -> Self {
        let one = ctx.b.literal(1);
        let depth = match kind {
            DataKind::Calldata => ctx.hot.depth.checked_sub(ctx.b, one),
            DataKind::Returndata => ctx.hot.depth.checked_add(ctx.b, one),
        };
        Self { depth, memory }
    }
}

impl<C: Config> WordSource<C> for FrameWords {
    fn read_word(&self, ctx: &mut Context<C>, index: Wire) -> Wire {
        let index = checked_narrow(ctx.b, index, 21);
        ctx.read_view(self.depth.untyped(), self.memory.untyped(), index)
    }
}

impl<C: OpcodeRunner> WordSource<C> for DataSource {
    fn read_word(&self, ctx: &mut Context<C>, index: Wire) -> Wire {
        match self.0 {
            Backing::Runner(kind) => kind.read_word(ctx, index),
            Backing::Frame(kind, memory) => {
                FrameWords::new(ctx, kind, memory).read_word(ctx, index)
            }
            Backing::Rom(image) => RomWords(image).read_word(ctx, index),
        }
    }
}

/// Immutable words in a single published ROM image.
pub struct RomWords(pub(super) Bits<32>);

impl<C: Config> WordSource<C> for RomWords {
    fn read_word(&self, ctx: &mut Context<C>, index: Wire) -> Wire {
        let index = ctx.b.apply(zero_ext_high, (index, 32));
        ctx.lookup(self.0.untyped(), index)
    }
}

// Select one of 32 lanes, starting at the least significant end. Each
// step halves the remaining word. The full tree costs 31 products per
// result bit for bytes, sign bits and jump-destination flags.
pub(crate) fn lane_at(b: &mut Builder<impl Config>, index: Wire, mut lanes: Wire) -> Wire {
    for bit in (0..5).rev() {
        let (low, high) = b.apply(split, (lanes, lanes.bits() / 2));
        let take_high = b.apply(broadcast, (index, bit, 1));
        lanes = select(b, take_high, high, low);
    }
    lanes
}

// Keep only the bits needed by the remaining smaller shifts. A 1-byte
// window takes 31 byte selections. Each additional byte costs five more.
pub(crate) fn align(b: &mut Builder<impl Config>, data: Wire, lane: Wire, bytes: usize) -> Wire {
    align_bytes(b, data, lane, bytes, false)
}

// For word accesses split all 32 shifts uniformly into two halves. The top
// bit chooses a circuit path. The other four bits select inside that path.
pub(super) fn shift_step(
    b: &mut Builder<impl Config>,
    flag: Wire,
    shifted: Wire,
    current: Wire,
    split_half: bool,
) -> Wire {
    if split_half {
        if b.branch(flag) { shifted } else { current }
    } else {
        select(b, flag, shifted, current)
    }
}

#[scoped]
pub(super) fn align_bytes(
    b: &mut Builder,
    mut data: Wire,
    lane: Wire,
    bytes: usize,
    word_access: bool,
) -> Wire {
    // A masked prefix can already fit in the requested width. Keep that
    // width and shift in zeros instead of selecting from 31 extra bytes.
    let short = word_access && data.bits() == bytes * 8;
    let shifts = if short {
        // For a start in the upper half, discard 16 bytes before the
        // remaining shifts. The caller pads the result to the full width.
        let upper = b.apply(broadcast, (lane, 4, 1));
        if b.branch(upper) {
            data = b.apply(split, (data, 128)).1;
        }
        4
    } else {
        let bits = (bytes + 31) * 8;
        data = if data.bits() > bits {
            low(b, data, bits)
        } else {
            b.apply(zero_ext_high, (data, bits))
        };
        5
    };
    for i in (0..shifts).rev() {
        let step = 8 << i;
        let (left, right) = if short {
            (data, b.apply(shift_down, (data, step)))
        } else {
            (
                low(b, data, data.bits() - step),
                b.apply(split, (data, step)).1,
            )
        };
        let flag = b.apply(broadcast, (lane, i, 1));
        data = shift_step(b, flag, right, left, word_access && i == 4);
    }
    data
}

// The caller proved offset < length. Hence !(offset - length) is exactly
// length - offset - 1. For a complete word window use the MLOAD path, with
// no tail mask and no shift on an aligned address.
pub(super) fn window<C: Config>(
    ctx: &mut Context<C>,
    source: &impl WordSource<C>,
    address: Wire,
    bytes: usize,
    last: Wire,
) -> Wire {
    let b = &mut *ctx.b;
    let end = b.constant(32, &[(bytes - 1) as u64]);
    let (_, short) = overflowing_sub(b, last, end);
    let tail = if bytes.is_multiple_of(32) {
        b.branch(short).then_some(last)
    } else {
        Some(select(b, short, last, end))
    };
    read(ctx, source, address, bytes, tail)
}

// None denotes a fully covered, whole number of words. Otherwise the
// inclusive last byte is relative to address and strictly below bytes.
pub(super) fn read<C: Config>(
    ctx: &mut Context<C>,
    source: &impl WordSource<C>,
    address: Wire,
    bytes: usize,
    tail: Option<Wire>,
) -> Wire {
    let b = &mut *ctx.b;
    let (lane, mut index) = b.apply(split, (address, 5));
    let (words, last) = if let Some(last) = tail {
        // A byte lane plus the inclusive end is at most 31 + bytes - 1.
        let bits = ((bytes + 30).ilog2() as usize + 1).max(6);
        let offset = b.apply(zero_ext_high, (lane, bits));
        let last = low(b, last, bits);
        let last = checked_add(b, offset, last);
        let (last, limit) = b.apply(split, (last, 5));
        // Stop at the first missing word. Only one path per possible count.
        let mut n = 1;
        while n < (bytes + 31).div_ceil(32) {
            let word = b.constant(limit.bits(), &[n as u64]);
            let (_, past) = overflowing_sub(b, limit, word);
            let more = b.apply(not, past);
            if !b.branch(more) {
                break;
            }
            n += 1;
        }
        (n, Some(last))
    } else {
        let aligned = is_zero(b, lane);
        let aligned = b.branch(aligned);
        (bytes / 32 + usize::from(!aligned), None)
    };
    let mut data = Vec::with_capacity(words);
    for i in 0..words {
        if i != 0 {
            index = checked_increment(ctx.b, index);
        }
        data.push(source.read_word(ctx, index).expect_width(256));
    }
    let b = &mut *ctx.b;
    // An in-bounds single byte needs no tail mask.
    if let Some(last) = last
        && bytes > 1
        && !source.zero_padded()
    {
        let mask = through(b, last);
        data[words - 1] = b.and(data[words - 1], mask);
    }
    let data = join_words(b, &data);
    if data.bits() <= bytes * 8 {
        if last.is_none() {
            return data;
        }
        // For an aligned prefix the final mask already zeroed the tail.
        // No shift is needed even when the slice ends inside a word.
        let aligned = is_zero(b, lane);
        if b.branch(aligned) {
            return b.apply(zero_ext_high, (data, bytes * 8));
        }
    }
    // Shift only the words we actually read. Extend a short prefix afterwards.
    let live = bytes.min(words * 32);
    let raw = align_bytes(b, data, lane, live, live.is_multiple_of(32));
    if raw.bits() < bytes * 8 {
        b.apply(zero_ext_high, (raw, bytes * 8))
    } else {
        raw
    }
}

fn stack_words<const N: usize>(b: &mut Builder<impl Config>, mut raw: Wire) -> [Wire; N] {
    std::array::from_fn(|i| {
        let word = if i + 1 == N {
            raw
        } else {
            let (word, rest) = b.apply(split, (raw, 256));
            raw = rest;
            word
        };
        b.apply(swap_bytes, word)
    })
}

impl<'a, 'cfg, C: Config> Context<'a, 'cfg, C> {
    pub fn try_mload(&mut self, offset: Wire) -> Option<Wire> {
        self.try_mload_words::<1>(offset).map(|[word]| word)
    }

    /// Read 1 to 255 consecutive EVM stack words, charging expansion once.
    pub fn try_mload_words<const N: usize>(&mut self, offset: Wire) -> Option<[Wire; N]> {
        assert!((1..=MAX_BYTES / 32).contains(&N));
        let start = self.try_fixed_address(offset, N * 32)?;
        let raw = read(self, &Current, start, N * 32, None);
        Some(stack_words(self.b, raw))
    }

    /// Runner primitive for preloaded ROM. The runner must authenticate this
    /// image's logical byte length and publish all its words in the catalogue.
    pub fn rom_view(&mut self, image: Wire, byte_len: Wire) -> ByteView<'_, 'a, 'cfg, C, RomWords> {
        let base = zero(self.b, 32);
        let window = DataWindow::new(RomWords(self.b.typed(image)), base, byte_len);
        ByteView { ctx: self, window }
    }
}

impl<C: Config, S: WordSource<C>> ByteView<'_, '_, '_, C, S> {
    /// Read 1 to 8160 bytes in address order, first byte low.
    /// Missing bytes are zero. The relative offset is a full stack word.
    pub fn read_bytes(&mut self, offset: Wire, bytes: usize) -> Wire {
        assert!((1..=MAX_BYTES).contains(&bytes));
        let b = &mut *self.ctx.b;
        let Some((start, diff)) = offset_delta(b, offset, self.window.length.untyped()) else {
            return zero(b, bytes * 8);
        };
        let address = self.window.base.checked_add(b, b.typed(start));
        let last = b.apply(not, diff);
        window(
            self.ctx,
            &self.window.source,
            address.untyped(),
            bytes,
            last,
        )
    }

    /// Read 1 to 255 consecutive stack words. Zero-fill on the right.
    pub fn load_words_padded<const N: usize>(&mut self, offset: Wire) -> [Wire; N] {
        assert!((1..=MAX_BYTES / 32).contains(&N));
        let raw = self.read_bytes(offset, N * 32);
        stack_words(self.ctx.b, raw)
    }
}
