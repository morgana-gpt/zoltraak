use crate::{Context, Wire, channels::*, hints};
use rcs::dsl::build::{Builder, Config, helpers::*, primitives::*, scoped};

pub trait Stack {
    fn push(&mut self, value: Wire);
    fn pop(&mut self) -> Wire;
    /// Zero denotes the top of the current frame.
    fn peek(&mut self, distance: Wire) -> Wire;
    fn replace(&mut self, distance: Wire, value: Wire);
}

pub trait Ram<C: Config> {
    /// Grow to a nondecreasing extent in 32-byte words and charge the
    /// difference. All indices below are word indices, counted from zero.
    fn grow_memory(&mut self, words: Wire);
    fn load(&mut self, index: Wire) -> Wire;
    fn store(&mut self, index: Wire, value: Wire);
    fn update_word(&mut self, index: Wire, f: impl FnOnce(&mut Builder<C>, Wire) -> Wire) -> Wire;
}

/// One table of immutable cells. Each table fixes its key and value widths.
/// A read must follow the unique write to that key in execution order.
/// Duplicate writes (even identical ones) and reads of absent cells are invalid.
/// These rules must hold across components, including after a frame reverts.
/// The implementation owns any history bookkeeping and finalization.
pub trait WriteOnceRom {
    fn write_once(&mut self, key: Wire, value: Wire);
    fn read(&mut self, key: Wire) -> Wire;
}

/// Raw 256-bit words published by [`crate::Catalog`]. Both operations require
/// a published word index. See [`crate::CodeReader`] for byte offsets and STOP.
pub trait Rom {
    fn lookup(&mut self, code: Wire, index: Wire) -> Wire;
    fn fetch(&mut self, index: Wire) -> Wire;
}

/// Scratch addresses have one shared layout on the wire and in the coordinator.
/// Low bits are the word index, followed by one bank bit and 10 bits of depth.
#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Bank {
    Stack,
    Ram,
}

impl Bank {
    const INDEX_BITS: usize = 21;
    const DEPTH_SHIFT: usize = Self::INDEX_BITS + 1;

    pub(crate) fn address(self, b: &mut Builder<impl Config>, depth: Wire, index: Wire) -> Wire {
        let bit = b.constant(1, &[self as u64]);
        let index = b.apply(zero_ext_high, (index, Self::INDEX_BITS));
        join_words(b, &[index, bit, depth])
    }

    pub(crate) fn pack(self, depth: usize, index: usize) -> u64 {
        ((depth << Self::DEPTH_SHIFT) | ((self as usize) << Self::INDEX_BITS) | index) as u64
    }

    pub(crate) fn unpack(address: u32) -> (usize, Self, usize) {
        let bit = 1 << Self::INDEX_BITS;
        let bank = if address & bit == 0 {
            Self::Stack
        } else {
            Self::Ram
        };
        (
            (address >> Self::DEPTH_SHIFT) as usize,
            bank,
            (address & (bit - 1)) as usize,
        )
    }
}

pub(crate) fn ram_value(b: &mut Builder<impl Config>, prev: Wire, born: Wire, raw: Wire) -> Wire {
    let (_, stale) = overflowing_sub(b, prev, born);
    let empty = zero(b, 256);
    select(b, stale, empty, raw)
}

impl<C: Config> Context<'_, '_, C> {
    fn stack_index(&mut self, distance: Wire) -> Wire {
        let one = self.b.constant(11, &[1]);
        let top = checked_sub(self.b, self.hot.height, one);
        let offset = self.b.apply(zero_ext_high, (width(distance, 10), 11));
        checked_sub(self.b, top, offset)
    }

    fn write_cell(&mut self, bank: Bank, index: Wire, value: Wire) {
        let time = self.tick();
        let b = &mut *self.b;
        let addr = bank.address(b, self.hot.depth, index);
        let [prev, old] = hints::write_scratch::apply(b, [addr, time.step, width(value, 256)])
            .map(|v| b.to_wtns(v));
        before(b, prev, time.step);
        Channel::Scratch.receive(b, &[time.tx, addr, prev, old]);
        Channel::Scratch.send(b, &[time.tx, addr, time.step, value]);
    }

    fn access_cell(
        &mut self,
        bank: Bank,
        depth: Wire,
        born: Wire,
        index: Wire,
        update: impl FnOnce(&mut Builder<C>, Wire) -> Option<Wire>,
    ) -> Wire {
        let time = self.tick();
        let b = &mut *self.b;
        let addr = bank.address(b, depth, index);
        // Every active stack slot is overwritten on push. RAM instead
        // materializes zero on first access in this incarnation of the depth.
        let birth = match bank {
            Bank::Stack => zero(b, 40),
            Bank::Ram => born,
        };
        let [prev, raw] =
            hints::read_scratch::apply(b, [addr, time.step, birth]).map(|v| b.to_wtns(v));
        before(b, prev, time.step);
        Channel::Scratch.receive(b, &[time.tx, addr, prev, raw]);
        let value = match bank {
            Bank::Stack => raw,
            Bank::Ram => ram_value(b, prev, birth, raw),
        };
        let new = if let Some(new) = update(b, value) {
            hints::patch_scratch::apply(b, [addr, time.step, width(new, 256)]);
            new
        } else {
            value
        };
        Channel::Scratch.send(b, &[time.tx, addr, time.step, new]);
        value
    }

    pub(crate) fn read_view(&mut self, depth: Wire, view: Wire, index: Wire) -> Wire {
        let (born, words) = self.b.apply(split, (view, 40));
        before(self.b, width(index, 21), words);
        self.access_cell(Bank::Ram, depth, born, index, |_, _| None)
    }

    fn read_cell(&mut self, bank: Bank, index: Wire) -> Wire {
        self.access_cell(bank, self.hot.depth, self.hot.born, index, |_, _| None)
    }
}

impl<C: Config> Stack for Context<'_, '_, C> {
    fn push(&mut self, value: Wire) {
        let index = self.hot.height;
        let (_, overflow) = self.b.apply(split, (index, 10));
        let clear = zero(self.b, 1);
        equal(self.b, overflow, clear);
        self.hot.height = bump(self.b, index);
        self.write_cell(Bank::Stack, index, value);
    }

    fn pop(&mut self) -> Wire {
        let one = self.b.constant(11, &[1]);
        self.hot.height = checked_sub(self.b, self.hot.height, one);
        self.read_cell(Bank::Stack, self.hot.height)
    }

    fn peek(&mut self, distance: Wire) -> Wire {
        let index = self.stack_index(distance);
        self.read_cell(Bank::Stack, index)
    }

    fn replace(&mut self, distance: Wire, value: Wire) {
        let index = self.stack_index(distance);
        self.write_cell(Bank::Stack, index, value);
    }
}

// For w < 2^21, 3w + floor(w²/512) fits 34 bits, even for quotes
// exceeding the entire gas budget. Never truncate before checking the fee.
#[scoped]
pub(crate) fn memory_cost(b: &mut Builder, words: Wire) -> Wire {
    let square = mul(b, words, words);
    let (_, quadratic) = b.apply(split, (square, 9));
    let quadratic = b.apply(zero_ext_high, (quadratic, 34));
    let w = b.apply(zero_ext_high, (words, 34));
    let double = b.apply(shift_up, (w, 1));
    let linear = checked_add(b, w, double);
    checked_add(b, linear, quadratic)
}

impl<C: Config> Ram<C> for Context<'_, '_, C> {
    fn grow_memory(&mut self, words: Wire) {
        let b = &mut *self.b;
        let old = memory_cost(b, self.hot.words);
        let new = memory_cost(b, width(words, 21));
        let fee = checked_sub(b, new, old);
        let (low, high) = b.apply(split, (fee, 32));
        let empty = zero(b, 2);
        equal(b, high, empty);
        self.charge(low);
        self.hot.words = words;
    }
    fn load(&mut self, index: Wire) -> Wire {
        before(self.b, width(index, 21), self.hot.words);
        self.read_cell(Bank::Ram, index)
    }
    fn store(&mut self, index: Wire, value: Wire) {
        before(self.b, width(index, 21), self.hot.words);
        self.write_cell(Bank::Ram, index, value);
    }
    fn update_word(&mut self, index: Wire, f: impl FnOnce(&mut Builder<C>, Wire) -> Wire) -> Wire {
        before(self.b, width(index, 21), self.hot.words);
        self.access_cell(Bank::Ram, self.hot.depth, self.hot.born, index, |b, w| {
            Some(f(b, w))
        })
    }
}

pub(crate) fn lookup_at(b: &mut Builder<impl Config>, code: Wire, index: Wire, time: Wire) -> Wire {
    let [prev, word] = hints::code_word::apply(b, [code, index, time]).map(|v| b.to_wtns(v));
    before(b, prev, time);
    Channel::Code.receive(b, &[code, index, prev, word]);
    Channel::Code.send(b, &[code, index, time, word]);
    word
}

impl<C: Config> Rom for Context<'_, '_, C> {
    fn lookup(&mut self, code: Wire, index: Wire) -> Wire {
        let time = self.tick().full(self.b);
        lookup_at(self.b, code, index, time)
    }

    fn fetch(&mut self, index: Wire) -> Wire {
        self.lookup(self.hot.code, index)
    }
}
