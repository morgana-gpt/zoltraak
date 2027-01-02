use crate::{Bits, Context, Wire, channels::Channel, hints};
use rcs::dsl::build::{Builder, Config, Lanes, helpers::*, primitives::*, scoped};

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

    pub(crate) fn address(
        self,
        b: &mut Builder<impl Config>,
        depth: Bits<10>,
        index: Wire,
    ) -> Bits<32> {
        let bit = b.constant(1, &[self as u64]);
        let index = b.apply(zero_ext_high, (index, Self::INDEX_BITS));
        let address = join_words(b, &[index, bit, depth.untyped()]);
        b.typed(address)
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

/// Scratch addresses are reused across frames. The timestamp identifies
/// the last access at this depth, even if it belonged to an older frame.
#[derive(Clone, Copy, Lanes)]
pub(crate) struct ScratchCell {
    pub step: Bits<40>,
    pub word: Bits<256>,
}

impl ScratchCell {
    pub fn at(self, tx: Bits<24>, address: Bits<32>) -> [Wire; 4] {
        [
            tx.untyped(),
            address.untyped(),
            self.step.untyped(),
            self.word.untyped(),
        ]
    }

    pub fn consume(
        self,
        b: &mut Builder<impl Config>,
        tx: Bits<24>,
        address: Bits<32>,
        step: Bits<40>,
    ) {
        self.step.assert_lt(b, step);
        Channel::Scratch.receive(b, &self.at(tx, address));
    }

    pub fn ram_value(self, b: &mut Builder<impl Config>, born: Bits<40>) -> Bits<256> {
        let (_, stale) = self.step.overflowing_sub(b, born);
        let empty = b.literal(0);
        stale.select(b, empty, self.word)
    }
}

impl<C: Config> Context<'_, '_, C> {
    fn top_index(&mut self) -> Bits<11> {
        let one = self.b.literal(1);
        self.hot.height.checked_sub(self.b, one)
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
    // share the incoming step. Do not touch a popped slot again at this step.
    pub(crate) fn pop_operand_at_dispatch(&mut self) -> Wire {
        self.discard_top();
        self.stack_at_current_step(self.hot.height(), |_, _| None)
    }

    pub(crate) fn pop_at_dispatch<const N: usize>(&mut self) -> [Wire; N] {
        std::array::from_fn(|_| self.pop_operand_at_dispatch())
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
        self.stack_at_current_step(top.untyped(), |ctx, value| {
            let other = ctx.write_at_current_step(Bank::Stack, index, value);
            Some(other)
        });
    }

    fn stack_index(&mut self, distance: Wire) -> Wire {
        let top = self.top_index();
        let offset = self.b.typed::<10>(distance).zero_extend(self.b);
        top.checked_sub(self.b, offset).untyped()
    }

    fn check_push(&mut self, index: Bits<11>) {
        index.checked_narrow::<10>(self.b);
    }

    // The last operand is the result slot. It is distinct from the slots
    // already popped at dispatch. The callback must leave the stack alone.
    // On a fault, keep the pop and close the read with the original value.
    pub(crate) fn update_top_at_dispatch(
        &mut self,
        update: impl FnOnce(&mut Self, Wire) -> Option<Wire>,
    ) -> bool {
        let height = self.hot.height;
        let index = self.top_index();
        self.hot.height = index;
        let mut success = false;
        self.stack_at_current_step(index.untyped(), |ctx, old| {
            let new = update(ctx, old);
            assert_eq!(ctx.hot.height, index, "operation changed stack height");
            let new = new?;
            ctx.check_push(index);
            ctx.hot.height = height;
            success = true;
            Some(new)
        });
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
        self.hot.height = index.checked_increment(self.b);
        index.untyped()
    }

    fn write_cell(&mut self, bank: Bank, index: Wire, value: Wire) {
        self.tick();
        self.write_at_current_step(bank, index, value);
    }

    // Return the displaced raw word. Only an active stack slot is
    // guaranteed to contain a live value without a frame birth check.
    fn write_at_current_step(&mut self, bank: Bank, index: Wire, value: Wire) -> Wire {
        let (tx, step) = (self.hot.clock.tx, self.hot.clock.step);
        let b = &mut *self.b;
        let addr = bank.address(b, self.hot.depth, index);
        let next = ScratchCell {
            step,
            word: b.typed(value),
        };
        let old = ScratchCell::from_lanes(
            hints::write_scratch::apply(b, [addr.untyped(), step.untyped(), value])
                .map(|v| b.to_wtns(v)),
        );
        old.consume(b, tx, addr, step);
        Channel::Scratch.send(b, &next.at(tx, addr));
        old.word.untyped()
    }

    fn access_cell(
        &mut self,
        bank: Bank,
        depth: Bits<10>,
        born: Bits<40>,
        index: Wire,
        update: impl FnOnce(&mut Self, Wire) -> Option<Wire>,
    ) -> Wire {
        self.tick();
        self.access_at_current_step(bank, depth, born, index, update)
    }

    fn access_at_current_step(
        &mut self,
        bank: Bank,
        depth: Bits<10>,
        born: Bits<40>,
        index: Wire,
        update: impl FnOnce(&mut Self, Wire) -> Option<Wire>,
    ) -> Wire {
        let (tx, step) = (self.hot.clock.tx, self.hot.clock.step);
        let b = &mut *self.b;
        let addr = bank.address(b, depth, index);
        // Every active stack slot is overwritten on push. RAM instead
        // materializes zero on first access in this incarnation of the depth.
        let birth = match bank {
            Bank::Stack => b.literal(0),
            Bank::Ram => born,
        };
        let previous = ScratchCell::from_lanes(
            hints::read_scratch::apply(b, [addr.untyped(), step.untyped(), birth.untyped()])
                .map(|v| b.to_wtns(v)),
        );
        previous.consume(b, tx, addr, step);
        let value = match bank {
            Bank::Stack => previous.word,
            Bank::Ram => previous.ram_value(b, birth),
        };
        let word = if let Some(new) = update(self, value.untyped()) {
            let word = self.b.typed(new);
            hints::patch_scratch::apply(self.b, [addr.untyped(), step.untyped(), new]);
            word
        } else {
            value
        };
        Channel::Scratch.send(self.b, &ScratchCell { step, word }.at(tx, addr));
        value.untyped()
    }

    pub(crate) fn read_view(&mut self, depth: Bits<10>, view: Bits<61>, index: Bits<21>) -> Wire {
        let (born, words) = view.split::<40, 21>(self.b);
        index.assert_lt(self.b, words);
        self.access_cell(Bank::Ram, depth, born, index.untyped(), |_, _| None)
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
        self.read_cell(Bank::Stack, self.hot.height())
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
fn memory_cost(b: &mut Builder, words: Bits<21>) -> Bits<34> {
    let quadratic = quadratic_cost(b, words);
    with_linear_cost(b, words, quadratic)
}

// Both straight-line users pay the full difference. The path-sensitive
// runner below uses the separate no-growth, small and large formulas.
pub(crate) fn cost_difference(
    b: &mut Builder<impl Config>,
    old: Bits<21>,
    new: Bits<21>,
) -> Bits<34> {
    let before = memory_cost(b, old);
    let after = memory_cost(b, new);
    after.checked_sub(b, before)
}

fn quadratic_cost(b: &mut Builder<impl Config>, words: Bits<21>) -> Bits<33> {
    let square = words.full_mul::<42>(b, words);
    square.split::<9, 33>(b).1
}

fn with_linear_cost(
    b: &mut Builder<impl Config>,
    words: Bits<21>,
    quadratic: Bits<33>,
) -> Bits<34> {
    let quadratic = quadratic.zero_extend(b);
    let linear: Bits<34> = crate::opcodes::gas::triple(b, words);
    linear.checked_add(b, quadratic)
}

// For w = 16h + l, w² mod 512 = l² + 32lh + 256(h mod 2) mod 512.
// Only four bits of h matter. The cross term affects bits 5 through 8.
fn square_remainder(b: &mut Builder<impl Config>, words: Bits<21>) -> Bits<9> {
    let (lo, rest) = words.split::<4, 17>(b);
    let hi = rest.low::<4>(b);
    let parity = hi.low::<1>(b);
    let square = lo.full_mul::<8>(b, lo);
    let ends: Bits<9> = square.join(b, parity);
    let (bottom, top) = ends.split::<5, 4>(b);
    let cross = lo.full_mul::<8>(b, hi).low::<4>(b);
    let (top, _) = top.overflowing_add(b, cross);
    bottom.join(b, top)
}

// None means the requested extent is already paid. In the growing branch
// !(old - needed) is exactly the increment minus one, in 21 bits.
pub(crate) fn growth_fee(
    b: &mut Builder<impl Config>,
    old: Bits<21>,
    needed: Bits<21>,
) -> Option<Bits<34>> {
    let (difference, grow) = old.overflowing_sub(b, needed);
    if !grow.branch(b) {
        return None;
    }
    let extra = difference.not(b);
    Some(word_growth_cost(b, old, needed, extra))
}

#[scoped]
fn word_growth_cost(b: &mut Builder, old: Bits<21>, new: Bits<21>, extra: Bits<21>) -> Bits<34> {
    let (low, high) = extra.split::<2, 19>(b);
    let small = high.is_zero(b);
    if !small.branch(b) {
        // Subtract the rounded squares separately. Charge 3d just once.
        let before = quadratic_cost(b, old);
        let after = quadratic_cost(b, new);
        let quadratic = after.checked_sub(b, before);
        let delta = extra.checked_increment(b);
        return with_linear_cost(b, delta, quadratic);
    }

    // new² = old² + d * (old + new). Keep the old division remainder
    // so that the two floors are exact even when a step crosses a boundary.
    // For 1..=4 words the fee is
    // floor((d * (old + new + 3 * 512) + (old² mod 512)) / 512).
    // The factor fits 23 bits, and four times its maximum plus 511 fits 25.
    let residue = square_remainder(b, old).zero_extend::<25>(b);
    let old = old.zero_extend::<25>(b);
    let new = new.zero_extend::<25>(b);
    let sum = old.checked_add(b, new);
    let linear = b.literal(3 * 512);
    let factor = sum.checked_add(b, linear);
    let twice = factor.shift_up(b, 1);
    // d = 1 + bit0 + 2 * bit1.
    let (bit0, bit1) = low.split::<1, 1>(b);
    let first = bit0.select(b, twice, factor);
    let none = b.literal(0);
    let second = bit1.select(b, twice, none);
    let product = first.checked_add(b, second);
    let total = product.checked_add(b, residue);
    let (_, fee) = total.split::<9, 16>(b);
    fee.zero_extend(b)
}

impl<C: Config> Ram<C> for Context<'_, '_, C> {
    fn grow_memory(&mut self, words: Wire) {
        let b = &mut *self.b;
        let old = self.hot.words;
        let new = b.typed(words);
        let fee = cost_difference(b, old, new).checked_narrow::<32>(b);
        self.charge(fee.untyped());
        self.hot.words = new;
    }
    fn load(&mut self, index: Wire) -> Wire {
        assert_lt(self.b, index.expect_width(21), self.hot.memory_words());
        self.read_cell(Bank::Ram, index)
    }
    fn store(&mut self, index: Wire, value: Wire) {
        assert_lt(self.b, index.expect_width(21), self.hot.memory_words());
        self.write_cell(Bank::Ram, index, value);
    }
    fn update_word(&mut self, index: Wire, f: impl FnOnce(&mut Builder<C>, Wire) -> Wire) -> Wire {
        assert_lt(self.b, index.expect_width(21), self.hot.memory_words());
        self.access_cell(Bank::Ram, self.hot.depth, self.hot.born, index, |ctx, w| {
            Some(f(ctx.b, w))
        })
    }
}

pub(crate) fn lookup_at(b: &mut Builder<impl Config>, code: Wire, index: Wire, time: Wire) -> Wire {
    let [prev, word] = hints::code_word::apply(b, [code, index, time]).map(|v| b.to_wtns(v));
    assert_lt(b, prev, time);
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
        self.lookup(self.hot.code_id(), index)
    }
}
