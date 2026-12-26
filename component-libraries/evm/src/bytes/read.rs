//! Fetch each intersecting word once, then align the whole window in byte steps.
use super::*;
use crate::Rom;

/// Source for a byte view. The view supplies absolute word indices and
/// owns the byte bounds. The first byte of each 256-bit word is low.
pub trait WordSource<C: Config> {
    fn read_word(&self, ctx: &mut Context<C>, index: Wire) -> Wire;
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

/// Immutable words in a single published ROM image.
pub struct RomWords(pub(super) Wire);

impl<C: Config> WordSource<C> for RomWords {
    fn read_word(&self, ctx: &mut Context<C>, index: Wire) -> Wire {
        let index = ctx.b.apply(zero_ext_high, (index, 32));
        ctx.lookup(self.0, index)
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
    align_window(b, data, lane, bytes, 0)
}

// A checked high lane bit lets the constructor choose a fixed slice.
// Leave the low bits as selections within each physical component.
#[scoped]
pub(crate) fn align_window(
    b: &mut Builder,
    mut data: Wire,
    lane: Wire,
    bytes: usize,
    high_bits: usize,
) -> Wire {
    assert!(high_bits <= 5);
    let bits = (bytes + 31) * 8;
    data = if data.bits() > bits {
        low(b, data, bits)
    } else {
        b.apply(zero_ext_high, (data, bits))
    };
    for i in (0..5).rev() {
        let step = 8 << i;
        let left = low(b, data, data.bits() - step);
        let right = b.apply(split, (data, step)).1;
        let flag = b.apply(broadcast, (lane, i, 1));
        data = if i < 5 - high_bits {
            select(b, flag, right, left)
        } else if b.branch(flag) {
            right
        } else {
            left
        };
    }
    data
}

// Unbounded requests cover a paid, whole number of RAM words. For bounded
// requests 'available' is the positive number of bytes left in the view.
pub(super) fn read<C: Config>(
    ctx: &mut Context<C>,
    source: &impl WordSource<C>,
    address: Wire,
    bytes: usize,
    available: Option<Wire>,
) -> Wire {
    let b = &mut *ctx.b;
    let (lane, mut index) = b.apply(split, (address, 5));
    let (words, last) = if let Some(available) = available {
        let size = b.constant(32, &[bytes as u64]);
        let (_, short) = overflowing_sub(b, available, size);
        let count = select(b, short, available, size);
        let offset = b.apply(zero_ext_high, (lane, 32));
        let end = checked_add(b, offset, count);
        let one = b.constant(32, &[1]);
        let last = checked_sub(b, end, one);
        let (last, limit) = b.apply(split, (last, 5));
        // Stop at the first missing word. Only one path per possible count.
        let mut n = 1;
        while n < (bytes + 31).div_ceil(32) {
            let word = b.constant(27, &[n as u64]);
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
            index = bump(ctx.b, index);
        }
        data.push(width(source.read_word(ctx, index), 256));
    }
    let b = &mut *ctx.b;
    // An in-bounds single byte needs no tail mask.
    if let Some(last) = last
        && bytes > 1
    {
        let mask = through(b, last);
        data[words - 1] = b.and(data[words - 1], mask);
    }
    let data = join_words(b, &data);
    if last.is_none() && data.bits() == bytes * 8 {
        return data;
    }
    // Shift only the words we actually read. Extend a short prefix afterwards.
    let live = bytes.min(words * 32);
    let raw = align(b, data, lane, live);
    if live < bytes {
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
        let size = self.b.constant(256, &[(N * 32) as u64, 0, 0, 0]);
        let range = self.try_memory_range(offset, size)?;
        let start = low(self.b, range.offset(), 26);
        let raw = read(self, &Current, start, N * 32, None);
        Some(stack_words(self.b, raw))
    }

    /// Runner primitive for preloaded ROM. The runner must authenticate this
    /// image's logical byte length and publish all its words in the catalogue.
    pub fn rom_view(&mut self, image: Wire, byte_len: Wire) -> ByteView<'_, 'a, 'cfg, C, RomWords> {
        let base = zero(self.b, 32);
        ByteView {
            ctx: self,
            source: RomWords(width(image, 32)),
            base,
            length: width(byte_len, 32),
        }
    }
}

impl<C: Config, S: WordSource<C>> ByteView<'_, '_, '_, C, S> {
    /// Read 1 to 8160 bytes in address order, first byte low.
    /// Missing bytes are zero. The relative offset is a full stack word.
    pub fn read_bytes(&mut self, offset: Wire, bytes: usize) -> Wire {
        assert!((1..=MAX_BYTES).contains(&bytes));
        let limit = self.byte_len();
        let b = &mut *self.ctx.b;
        let (_, inside) = overflowing_sub(b, width(offset, 256), limit);
        if !b.branch(inside) {
            return zero(b, bytes * 8);
        }
        let start = low(b, offset, 32);
        let address = checked_add(b, self.base, start);
        let available = checked_sub(b, self.length, start);
        read(self.ctx, &self.source, address, bytes, Some(available))
    }

    /// Read 1 to 255 consecutive stack words. Zero-fill on the right.
    pub fn load_words_padded<const N: usize>(&mut self, offset: Wire) -> [Wire; N] {
        assert!((1..=MAX_BYTES / 32).contains(&N));
        let raw = self.read_bytes(offset, N * 32);
        stack_words(self.ctx.b, raw)
    }
}
