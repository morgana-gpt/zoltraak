//! Instruction bodies use the same cursor and resource traits as continuations.
use crate::{
    Bits, Context, DataKind, Frames, MemoryRange, Outcome, Wire, channels::*, opcodes::gas,
};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag,
    helpers::{assert_equal, overflowing_sub, zero},
    primitives::{split, zero_ext_high},
};

/// The default fetch reads the sealed image. The program owns frame exits.
/// Consuming methods must transfer or settle the cursor on every path.
pub trait OpcodeRunner: CallConvention {
    /// Map each Osaka address to a distinct single-ID handler above 255 via id!(handler).
    fn precompile_id(_: &mut Builder<Self>, which: crate::Precompile) -> Wire {
        rcs::dsl::registry::component_word(which.handler())
    }

    /// Fetch the byte at this exact 32-bit PC in the current sealed image,
    /// set (PC, opcode) and dispatch once. Fallthrough past the end fetches
    /// STOP. The caller computes the PC and validates any taken jump.
    /// See [`crate::CodeReader`] for the read interface.
    fn next_at(mut ctx: Context<Self>, pc: Wire) {
        use crate::CodeReader;
        let byte = ctx.code_byte(ctx.hot().code_id(), pc);
        ctx.set_instruction(pc, byte);
        ctx.dispatch_opcode();
    }
    /// Execute PUSH1..32 entered through an opcode dispatch. A runner
    /// that fuses these instructions into fetch can reuse its fetch path.
    fn execute_push(ctx: Context<Self>) -> Handoff {
        crate::opcodes::push_from_bytes(ctx)
    }

    /// Check a taken jump against the current image. A runner that already
    /// authenticated the JUMPDEST may execute it without fetching it again.
    fn taken_jump(mut ctx: Context<Self>, dst: Wire) -> Handoff {
        match ctx.try_jumpdest(dst) {
            Some(pc) => ctx.next_at(pc),
            None => ctx.exit(Outcome::Fault),
        }
    }

    /// Delegate to [`Context::finish_frame`] with root and code deposit handlers.
    /// None means empty output. Fault always supplies None.
    fn exit(ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>);

    /// Authenticate the current frame's (byte base, byte length), both 32 bits.
    /// An absent buffer has length zero. Bind these to the same source as data_word.
    fn data_bounds(ctx: &mut Context<Self>, kind: DataKind) -> (Wire, Wire) {
        ctx.frame_bounds(kind)
    }

    /// Authenticated length for CALLDATASIZE or RETURNDATASIZE, in 32 bits.
    /// Called once at dispatch, before any stack or backing store access.
    fn data_size(ctx: &mut Context<Self>, kind: DataKind) -> Wire {
        let (base, len) = Self::data_bounds(ctx, kind);
        rcs::dsl::build::helpers::checked_add(ctx.b, base, len);
        len
    }

    /// Resolve bounds and the source of a read or copy together. The default
    /// retains the runner's data_bounds and data_word conventions.
    /// Keep these hooks stack-neutral. CALLDATALOAD reuses its popped
    /// operand slot for the result, so it cannot serve as temporary storage.
    fn data_window(ctx: &mut Context<Self>, kind: DataKind) -> crate::bytes::DataWindow {
        let (base, len) = Self::data_bounds(ctx, kind);
        crate::bytes::DataWindow::runner(kind, base, len)
    }

    /// Raw backing word at a 32-bit absolute word index, lowest address first.
    /// Override for transaction input and any buffers backed by other resources.
    fn data_word(ctx: &mut Context<Self>, kind: DataKind, index: Wire) -> Wire {
        let (word, high) = ctx.b.apply(split, (width(index, 32), 21));
        let clear = zero(ctx.b, 11);
        assert_equal(ctx.b, high, clear);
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
            assert_equal(ctx.b, opcode, accepted);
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
}

impl<C: Config> Context<'_, '_, C> {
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
}

impl<C: OpcodeRunner> Context<'_, '_, C> {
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
        if rate == 0 {
            width(len, 256);
            return true;
        }
        self.try_pay_words(len, rate).is_some()
    }

    /// A positive fee proves the length fits in 37 bits on success. Propagate
    /// that fact without splitting or constraining the stack operand again.
    pub(crate) fn try_pay_words(
        &mut self,
        len: Wire,
        rate: u32,
    ) -> Option<Bits<{ gas::PAID_LENGTH_BITS }>> {
        let gas = self.b.typed(self.hot.gas);
        let len = self.b.typed(len);
        let quote = gas::word_charge(self.b, gas, len, rate);
        if !crate::bytes::branch_zero(self.b, quote.errors.untyped()) {
            return None;
        }
        self.hot.gas = quote.remaining.untyped();
        Some(quote.bytes)
    }
}
