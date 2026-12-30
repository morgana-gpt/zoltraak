use crate::{Context, Wire, channels::*, hints};
use rcs::dsl::build::{Builder, Config, Dag, helpers::*, primitives::*, scoped};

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
    fn top_index(&mut self) -> Wire {
        let one = self.b.constant(11, &[1]);
        checked_sub(self.b, self.hot.height, one)
    }

    // POP needs no value. A later push overwrites the inactive slot and
    // consumes its previous history, just as settlement does if it stays idle.
    pub(crate) fn discard_top(&mut self) {
        self.hot.height = self.top_index();
    }

    fn stack_at_current_step(
        &mut self,
        index: Wire,
        update: impl FnOnce(&mut Self, Wire) -> Option<Wire>,
    ) -> Wire {
        self.access_at_current_step(Bank::Stack, self.hot.depth, self.hot.born, index, update)
    }

    // Only for the first stack accesses after dispatch. Each checked
    // decrement selects a distinct slot, so the predecessor checks can
    // share the incoming step. Do not reuse this step to write a result.
    pub(crate) fn pop_at_dispatch<const N: usize>(&mut self) -> [Wire; N] {
        std::array::from_fn(|_| {
            self.discard_top();
            self.stack_at_current_step(self.hot.height, |_, _| None)
        })
    }

    // The opcode's underflow check gives the absolute index. For DUP it
    // is below the new slot, and for SWAP it is strictly below the top.
    // Each operation can therefore use the dispatch step for both slots.
    pub(crate) fn dup_at_dispatch(&mut self, index: Wire) {
        let value = self.stack_at_current_step(index, |_, _| None);
        self.push_at_current_step(value);
    }

    pub(crate) fn swap_at_dispatch(&mut self, index: Wire) {
        let top = self.top_index();
        self.stack_at_current_step(top, |ctx, value| {
            let other = ctx.write_at_current_step(Bank::Stack, index, value);
            Some(other)
        });
    }

    fn stack_index(&mut self, distance: Wire) -> Wire {
        let top = self.top_index();
        let offset = self.b.apply(zero_ext_high, (width(distance, 10), 11));
        checked_sub(self.b, top, offset)
    }

    fn check_push(&mut self, index: Wire) {
        let (_, overflow) = self.b.apply(split, (index, 10));
        let clear = zero(self.b, 1);
        equal(self.b, overflow, clear);
    }

    // Pop the operand and write the result back in the same scratch access.
    // The callback may read other cells but must leave this slot untouched.
    // On a fault, keep the pop and close the read with the original value.
    pub(crate) fn update_top(
        &mut self,
        update: impl FnOnce(&mut Self, Wire) -> Option<Wire>,
    ) -> bool {
        let height = self.hot.height;
        let index = self.top_index();
        self.hot.height = index;
        let mut success = false;
        self.access_cell(
            Bank::Stack,
            self.hot.depth,
            self.hot.born,
            index,
            |ctx, old| {
                let new = update(ctx, old);
                assert_eq!(ctx.hot.height, index, "load changed stack height");
                let new = new?;
                ctx.check_push(index);
                ctx.hot.height = height;
                success = true;
                Some(new)
            },
        );
        success
    }

    // A fresh dispatch can share its step with one write to an untouched
    // stack slot. Getter reads use other histories. The usual strict
    // predecessor check still applies to the destination slot.
    pub(crate) fn push_at_current_step(&mut self, value: Wire) {
        let index = self.grow_stack();
        self.write_at_current_step(Bank::Stack, index, value);
    }

    fn grow_stack(&mut self) -> Wire {
        let index = self.hot.height;
        self.check_push(index);
        self.hot.height = bump(self.b, index);
        index
    }

    fn write_cell(&mut self, bank: Bank, index: Wire, value: Wire) {
        self.tick();
        self.write_at_current_step(bank, index, value);
    }

    // Return the displaced raw word. Only an active stack slot is
    // guaranteed to contain a live value without a frame birth check.
    fn write_at_current_step(&mut self, bank: Bank, index: Wire, value: Wire) -> Wire {
        let time = self.hot.clock;
        let b = &mut *self.b;
        let addr = bank.address(b, self.hot.depth, index);
        let [prev, old] = hints::write_scratch::apply(b, [addr, time.step, width(value, 256)])
            .map(|v| b.to_wtns(v));
        before(b, prev, time.step);
        Channel::Scratch.receive(b, &[time.tx, addr, prev, old]);
        Channel::Scratch.send(b, &[time.tx, addr, time.step, value]);
        old
    }

    fn access_cell(
        &mut self,
        bank: Bank,
        depth: Wire,
        born: Wire,
        index: Wire,
        update: impl FnOnce(&mut Self, Wire) -> Option<Wire>,
    ) -> Wire {
        self.tick();
        self.access_at_current_step(bank, depth, born, index, update)
    }

    fn access_at_current_step(
        &mut self,
        bank: Bank,
        depth: Wire,
        born: Wire,
        index: Wire,
        update: impl FnOnce(&mut Self, Wire) -> Option<Wire>,
    ) -> Wire {
        let time = self.hot.clock;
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
        let new = if let Some(new) = update(self, value) {
            hints::patch_scratch::apply(self.b, [addr, time.step, width(new, 256)]);
            new
        } else {
            value
        };
        Channel::Scratch.send(self.b, &[time.tx, addr, time.step, new]);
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
        let index = self.grow_stack();
        self.write_cell(Bank::Stack, index, value);
    }

    fn pop(&mut self) -> Wire {
        self.hot.height = self.top_index();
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
    let quadratic = quadratic_cost(b, words);
    with_linear_cost(b, words, quadratic)
}

fn quadratic_cost(b: &mut Builder<impl Config>, words: Wire) -> Wire {
    let square = mul(b, words, words);
    b.apply(split, (square, 9)).1
}

fn with_linear_cost(b: &mut Builder<impl Config>, words: Wire, quadratic: Wire) -> Wire {
    let quadratic = b.apply(zero_ext_high, (quadratic, 34));
    let w = b.apply(zero_ext_high, (words, 34));
    let double = b.apply(shift_up, (w, 1));
    let linear = checked_add(b, w, double);
    checked_add(b, linear, quadratic)
}

// For w = 16h + l, w² mod 512 = l² + 32lh + 256(h mod 2) mod 512.
// Only four bits of h matter. The cross term affects bits 5 through 8.
fn square_remainder(b: &mut Builder<impl Config>, words: Wire) -> Wire {
    let (lo, rest) = b.apply(split, (words, 4));
    let (hi, _) = b.apply(split, (rest, 4));
    let (parity, _) = b.apply(split, (hi, 1));
    let square = mul(b, lo, lo);
    let ends = b.apply(join, (square, parity));
    let (bottom, top) = b.apply(split, (ends, 5));
    let cross = mul(b, lo, hi);
    let (cross, _) = b.apply(split, (cross, 4));
    let top = wrapping_add(b, top, cross);
    b.apply(join, (bottom, top))
}

// None means the requested extent is already paid. In the growing branch
// !(old - needed) is exactly the increment minus one, in 21 bits.
pub(crate) fn growth_fee(b: &mut Builder<impl Config>, old: Wire, needed: Wire) -> Option<Wire> {
    let (difference, grow) = overflowing_sub(b, old, needed);
    if !b.branch(grow) {
        return None;
    }
    let extra = b.apply(not, difference);
    Some(word_growth_cost(b, old, needed, extra))
}

#[scoped]
fn word_growth_cost(b: &mut Builder, old: Wire, new: Wire, extra: Wire) -> Wire {
    let (low, high) = b.apply(split, (extra, 2));
    let small = crate::bytes::is_zero(b, high);
    if !b.branch(small) {
        // Subtract the rounded squares separately. Charge 3d just once.
        let before = quadratic_cost(b, old);
        let after = quadratic_cost(b, new);
        let quadratic = checked_sub(b, after, before);
        let delta = bump(b, extra);
        return with_linear_cost(b, delta, quadratic);
    }

    // new² = old² + d * (old + new). Keep the old division remainder
    // so that the two floors are exact even when a step crosses a boundary.
    // For 1..=4 words the fee is
    // floor((d * (old + new + 3 * 512) + (old² mod 512)) / 512).
    // The factor fits 23 bits, and four times its maximum plus 511 fits 25.
    let residue = square_remainder(b, old);
    let residue = b.apply(zero_ext_high, (residue, 25));
    let old = b.apply(zero_ext_high, (old, 25));
    let new = b.apply(zero_ext_high, (new, 25));
    let sum = checked_add(b, old, new);
    let linear = b.constant(25, &[3 * 512]);
    let factor = checked_add(b, sum, linear);
    let twice = b.apply(shift_up, (factor, 1));
    // d = 1 + bit0 + 2 * bit1.
    let (bit0, bit1) = b.apply(split, (low, 1));
    let first = select(b, bit0, twice, factor);
    let none = zero(b, 25);
    let second = select(b, bit1, twice, none);
    let product = checked_add(b, first, second);
    let total = checked_add(b, product, residue);
    let (_, fee) = b.apply(split, (total, 9));
    b.apply(zero_ext_high, (fee, 34))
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
        self.access_cell(Bank::Ram, self.hot.depth, self.hot.born, index, |ctx, w| {
            Some(f(ctx.b, w))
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
