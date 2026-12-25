//! Instruction bodies use the same cursor and resource traits as continuations.
use crate::{Context, DataKind, Frames, MemoryRange, Outcome, Wire, channels::*};
use rcs::dsl::build::{
    Builder, CallConvention, Dag,
    helpers::overflowing_sub,
    primitives::{split, zero_ext_high},
};

/// The program owns code bounds, instruction fetch, and frame exits.
/// The two consuming methods must transfer or settle the cursor on every path.
pub trait OpcodeRunner: CallConvention {
    /// Fetch the byte at this exact 32-bit PC in the current sealed image,
    /// set (PC, opcode) and dispatch once. Fallthrough past the end fetches
    /// STOP. The caller computes the PC and validates any taken jump.
    /// See [`crate::CodeReader`] for the intended read interface.
    fn next_at(ctx: Context<Self>, pc: Wire);
    /// Delegate to [`Context::finish_frame`] with root and code deposit handlers.
    /// None means empty output. Fault always supplies None.
    fn exit(ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>);

    /// Authenticate the current frame's (byte base, byte length), both 32 bits.
    /// An absent buffer has length zero. Bind these to the same source as data_word.
    fn data_bounds(ctx: &mut Context<Self>, kind: DataKind) -> (Wire, Wire) {
        ctx.frame_bounds(kind)
    }

    /// Raw backing word at a 32-bit absolute word index, lowest address first.
    /// Override for transaction input and any buffers backed by other resources.
    fn data_word(ctx: &mut Context<Self>, kind: DataKind, index: Wire) -> Wire {
        let (word, high) = ctx.b.apply(split, (width(index, 32), 21));
        let clear = zero(ctx.b, 11);
        equal(ctx.b, high, clear);
        match kind {
            DataKind::Calldata => ctx.load_parent_word(word),
            DataKind::Returndata => ctx.load_child_word(word),
        }
    }
}

/// The opcode body must transfer its cursor, including on early returns.
///
/// ```compile_fail
/// use evm::{opcode, Context};
/// #[opcode]
/// fn incomplete(_ctx: Context) {}
/// ```
#[must_use]
pub struct Handoff(());

impl<'a, 'cfg, C: OpcodeRunner> Context<'a, 'cfg, C> {
    #[doc(hidden)]
    pub fn receive_opcode(b: &'a mut Builder<'cfg, C>) -> Self {
        assert_eq!(C::COMPONENT_ID_BITS, 64, "EVM requires 64-bit dispatch IDs");
        let ctx = Self::receive(b);
        // Single-ID calls can also come from a named continuation. Bind the
        // actual instruction byte even when accept() returned a constant.
        let opcode = ctx.b.apply(zero_ext_high, (ctx.hot.opcode, 64));
        let accepted = ctx.b.component_id();
        if opcode != accepted {
            equal(ctx.b, opcode, accepted);
        }
        ctx
    }

    /// Constrain both the underflow and the sufficient-stack case.
    pub fn stack_underflow(&mut self, required: u16) -> bool {
        assert!(required <= 1024);
        let count = self.b.constant(11, &[required.into()]);
        let (_, short) = overflowing_sub(self.b, self.hot.height, count);
        self.b.branch(short)
    }

    /// The false path proves insufficient gas and leaves the cursor unchanged.
    #[must_use]
    pub fn try_charge(&mut self, amount: Wire) -> bool {
        let (remaining, short) = overflowing_sub(self.b, self.hot.gas, width(amount, 32));
        if self.b.branch(short) {
            return false;
        }
        self.hot.gas = remaining;
        true
    }

    /// Fall through by one instruction byte.
    pub fn next(self) -> Handoff {
        let pc = bump(self.b, self.hot.pc);
        self.next_at(pc)
    }

    /// Continue at a computed PC. The opcode must check any jump rules.
    pub fn next_at(self, pc: Wire) -> Handoff {
        C::next_at(self, width(pc, 32));
        Handoff(())
    }

    pub fn exit(self, outcome: Outcome) -> Handoff {
        C::exit(self, outcome, None);
        Handoff(())
    }

    /// RETURN and REVERT pay for the selected output range before retiring.
    pub fn return_bytes(self, offset: Wire, length: Wire) -> Handoff {
        self.finish_bytes(Outcome::Success, offset, length)
    }

    pub fn revert(self, offset: Wire, length: Wire) -> Handoff {
        self.finish_bytes(Outcome::Revert, offset, length)
    }

    fn finish_bytes(mut self, outcome: Outcome, offset: Wire, length: Wire) -> Handoff {
        let Some(output) = self.try_memory_range(offset, length) else {
            return self.exit(Outcome::Fault);
        };
        C::exit(self, outcome, Some(output));
        Handoff(())
    }

    /// Transfer to a named continuation with the current hot context.
    pub fn handoff(self, target: Wire) -> Handoff {
        self.dispatch(target);
        Handoff(())
    }

    /// Charge rate * ceil(len / 32) once, separately from memory expansion.
    /// The opcode fixes the rate. Failure leaves the gas balance unchanged.
    #[must_use]
    pub fn try_charge_words(&mut self, len: Wire, rate: u32) -> bool {
        use rcs::dsl::build::{
            helpers::{checked_add, overflowing_add},
            primitives::shift_up,
        };

        let len = width(len, 256);
        if rate == 0 {
            return true;
        }
        // A positive rate cannot buy 2^32 words. Keep both the high bits
        // and the carry from rounding, including for a maximal stack value.
        let b = &mut *self.b;
        let (bytes, high) = b.apply(split, (len, 37));
        let bias = b.constant(37, &[31]);
        let (rounded, carry) = overflowing_add(b, bytes, bias);
        let (_, words) = b.apply(split, (rounded, 5));
        // Both factors fit in 32 bits. Rates 3 and 6 need one addition.
        let words = b.apply(zero_ext_high, (words, 64));
        let mut fee = words;
        for bit in (0..rate.ilog2()).rev() {
            fee = b.apply(shift_up, (fee, 1));
            if rate & (1 << bit) != 0 {
                fee = checked_add(b, fee, words);
            }
        }
        let gas = b.apply(zero_ext_high, (self.hot.gas, 64));
        let (remaining, short) = overflowing_sub(b, gas, fee);
        let errors = join_words(b, &[high, carry, short]);
        let ok = crate::bytes::is_zero(b, errors);
        if !b.branch(ok) {
            return false;
        }
        self.hot.gas = b.apply(split, (remaining, 32)).0;
        true
    }
}
