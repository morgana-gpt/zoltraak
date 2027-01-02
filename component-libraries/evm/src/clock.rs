//! Channel 2 replies carry the ticket, final step and payload.
//! The permutation binds the two endpoints, even across many loop steps.
use crate::{Bits, Context, Wire, channels::Channel, hot::Timestamp};
use rcs::dsl::build::{Builder, CallConvention, Config, Lanes, Val, primitives::split};

/// A borrow of the only live transaction clock. Only the issuer can resume it.
pub struct ClockRef<'a, 'cfg, C: Config> {
    pub(crate) b: &'a mut Builder<'cfg, C>,
    now: &'a mut Timestamp,
}

/// Capability shared by the EVM cursor and a helper with a borrowed clock.
/// The program must use the EVM channel convention and unique transaction IDs.
pub trait Clock<'cfg, C: CallConvention + 'cfg> {
    #[doc(hidden)]
    fn clock(&mut self) -> ClockRef<'_, 'cfg, C>;

    /// Advance the checked 40-bit counter, retaining the transaction prefix.
    fn fresh_tick(&mut self) -> Wire {
        let ClockRef { b, now } = self.clock();
        now.advance(b);
        now.full(b)
    }

    /// Call a helper that can only reply or forward the original ticket.
    /// The caller resumes with the final payload after spending one tick.
    fn call_tail_only<const N: usize>(
        &mut self,
        target: Wire,
        args: &[Wire],
        bits: [usize; N],
    ) -> [Wire; N] {
        self.invoke_tail_only(target, args, &bits)
            .try_into()
            .unwrap()
    }

    /// Send a fixed-width record without lending the clock to the callee.
    fn call_tail_record<R: Lanes>(&mut self, target: Wire, args: impl Lanes) -> R {
        R::from_lanes(self.invoke_tail_only(target, &args.into_lanes(), &R::widths()))
    }

    #[doc(hidden)]
    fn invoke_tail_only(&mut self, target: Wire, args: &[Wire], bits: &[usize]) -> Vec<Wire> {
        let ticket = self.fresh_tick();
        let ClockRef { b, now } = self.clock();
        let values = invoke(b, target, &[args, &[ticket]].concat(), bits);
        Channel::Reply.receive(b, &message(ticket, now.step.untyped(), &values));
        values
    }

    /// Lend the clock to a helper that needs ticks or nested calls.
    /// The helper returns its final step alongside the application results.
    fn call_clocked<const N: usize>(
        &mut self,
        target: Wire,
        args: &[Wire],
        bits: [usize; N],
    ) -> [Wire; N] {
        self.invoke_clocked(target, args, &bits).try_into().unwrap()
    }

    /// Send and receive named records in field order. The clock stays outside
    /// the application record, just as it does for an array of arguments.
    fn call_record<R: Lanes>(&mut self, target: Wire, args: impl Lanes) -> R {
        R::from_lanes(self.invoke_clocked(target, &args.into_lanes(), &R::widths()))
    }

    #[doc(hidden)]
    fn invoke_clocked(&mut self, target: Wire, args: &[Wire], bits: &[usize]) -> Vec<Wire> {
        let ticket = self.fresh_tick();
        let ClockRef { b, now } = self.clock();
        let args = [args, &[ticket, now.step.untyped()]].concat();
        let mut values = invoke(b, target, &args, &result_bits(bits));
        let end = values.pop().unwrap();
        // The channel binds the step to a matching reply. Monotonicity
        // follows from checked issuance and linear forwarding (CONTROLLER.md).
        Channel::Reply.receive(b, &message(ticket, end, &values));
        now.step = b.typed(end);
        values
    }
}

/// Signature for a component that forwards its reply ticket unchanged.
pub fn tail_only<T: Lanes>() -> Vec<usize> {
    let mut widths = T::widths();
    widths.push(64);
    widths
}

/// Signature for a clocked component with a fixed-width argument record.
pub fn clocked<T: Lanes>() -> Vec<usize> {
    let mut widths = tail_only::<T>();
    widths.push(40);
    widths
}

impl<'cfg, C: CallConvention> Clock<'cfg, C> for Context<'_, 'cfg, C> {
    fn clock(&mut self) -> ClockRef<'_, 'cfg, C> {
        ClockRef {
            b: self.b,
            now: &mut self.hot.clock,
        }
    }
}

fn invoke(
    b: &mut Builder<impl CallConvention>,
    target: Wire,
    args: &[Wire],
    bits: &[usize],
) -> Vec<Wire> {
    let inputs: Vec<_> = args.iter().copied().map(Val::from).collect();
    let values = b.invoke_sync_dyn(target, &inputs, bits);
    b.constrain_call(target, args, &[]);
    values.into_iter().map(|v| b.to_wtns(v)).collect()
}

fn result_bits(payload: &[usize]) -> Vec<usize> {
    [payload, &[40]].concat()
}

fn message(ticket: Wire, step: Wire, payload: &[Wire]) -> Vec<Wire> {
    [&[ticket, step][..], payload].concat()
}

fn reply(b: &mut Builder<impl CallConvention>, ticket: Wire, end: Wire, payload: &[Wire]) {
    Channel::Reply.send(b, &message(ticket, end, payload));
    b.wtns_return([]);
    b.unconstr_return(payload.iter().copied());
}

fn forward(
    b: &mut Builder<impl CallConvention>,
    again: Wire,
    next: &[Wire],
    (target, args): (Wire, &[Wire]),
    suffix: &[Wire],
    bits: &[usize],
) {
    b.forward_loop(
        again,
        &[next, suffix].concat(),
        (target, &[args, suffix].concat()),
        bits,
    );
}

/// A reply ticket without a mutable clock. Declare a single trailing `64`
/// in the step and exit signatures for [`Clock::call_tail_only`].
#[must_use = "reply, forward, or finish the loop on each path"]
pub struct TailOnly<'a, 'cfg, C: CallConvention> {
    pub b: &'a mut Builder<'cfg, C>,
    ticket: Wire,
}

impl<'a, 'cfg, C: CallConvention> TailOnly<'a, 'cfg, C> {
    pub fn receive(b: &'a mut Builder<'cfg, C>) -> Self {
        let i = b.wtns_arity().checked_sub(1).expect("missing ticket");
        let ticket = b.wtns_input(i).expect_width(64);
        Self { b, ticket }
    }

    /// Project the final step from the ticket. WG1 returns only the payload.
    pub fn reply<const N: usize>(self, payload: [Wire; N]) {
        let (step, _) = self.b.apply(split, (self.ticket, 40));
        reply(self.b, self.ticket, step, &payload);
    }

    /// Give the original ticket to another [`TailOnly`] helper, with no new tick.
    pub fn forward<const N: usize>(self, target: Wire, args: &[Wire], bits: [usize; N]) {
        self.b
            .forward_call(target, &[args, &[self.ticket]].concat(), &bits);
    }

    /// Both successors receive the same application record and ticket.
    pub fn finish_record<R: Lanes>(self, again: Bits<1>, args: impl Lanes, exit: Wire) {
        let fields = args.into_lanes();
        self.finish_loop(again.untyped(), &fields, (exit, &fields), R::widths());
    }

    /// Forward the ticket to the next iteration or the exit.
    pub fn finish_loop(
        self,
        again: Wire,
        next: &[Wire],
        exit: (Wire, &[Wire]),
        bits: impl AsRef<[usize]>,
    ) {
        forward(self.b, again, next, exit, &[self.ticket], bits.as_ref());
    }
}

/// Helper with exclusive access to the live step. Its ticket stays frozen.
/// Both the step and the exit declare a trailing `64, 40` in `wtns_inputs`.
#[must_use = "reply, forward, or finish the loop on each path"]
pub struct Clocked<'a, 'cfg, C: CallConvention> {
    pub b: &'a mut Builder<'cfg, C>,
    ticket: Wire,
    now: Timestamp,
}

impl<'cfg, C: CallConvention> Clock<'cfg, C> for Clocked<'_, 'cfg, C> {
    fn clock(&mut self) -> ClockRef<'_, 'cfg, C> {
        ClockRef {
            b: self.b,
            now: &mut self.now,
        }
    }
}

impl<'a, 'cfg, C: CallConvention> Clocked<'a, 'cfg, C> {
    pub fn receive(b: &'a mut Builder<'cfg, C>) -> Self {
        let i = b
            .wtns_arity()
            .checked_sub(2)
            .expect("missing ticket and step");
        let ticket = b.wtns_input(i).expect_width(64);
        let step = b.wtns_input(i + 1).expect_width(40);
        let (_, tx) = b.apply(split, (ticket, 40));
        let now = Timestamp::new(b, tx, step);
        Self { b, ticket, now }
    }

    /// Read the application arguments and take ownership of their clock.
    pub fn receive_record<T: Lanes>(b: &'a mut Builder<'cfg, C>) -> (Self, T) {
        assert_eq!(b.wtns_arity(), T::COUNT + 2);
        let args = b.input_lanes(0);
        (Self::receive(b), args)
    }

    // A copy borrows the caller's frame for memory accesses. Only the clock
    // advances. Keep the ticket frozen and never restore an old step.
    pub(crate) fn with_memory<R>(
        &mut self,
        registers: impl Into<crate::hot::Registers>,
        access: impl FnOnce(&mut Context<C>) -> R,
    ) -> R {
        let hot = crate::Hot::from_registers(self.b, self.now, registers.into());
        let mut ctx = Context { b: self.b, hot };
        let result = access(&mut ctx);
        self.now = ctx.hot.clock;
        result
    }

    /// Send the final step even when the helper spent no additional ticks.
    pub fn reply(self, payload: impl AsRef<[Wire]>) {
        reply(
            self.b,
            self.ticket,
            self.now.step.untyped(),
            payload.as_ref(),
        );
        self.b.unconstr_return([self.now.step.untyped()]);
    }

    /// Send the fields of a fixed-width reply in their declared order.
    pub fn reply_record(self, payload: impl Lanes) {
        self.reply(payload.into_lanes());
    }

    /// Transfer both the original ticket and live step to another clocked helper.
    pub fn forward<const N: usize>(self, target: Wire, args: &[Wire], bits: [usize; N]) {
        self.b.forward_call(
            target,
            &[args, &[self.ticket, self.now.step.untyped()]].concat(),
            &result_bits(&bits),
        );
    }

    /// Continue with the same record layout on both edges.
    pub fn finish_record<R: Lanes>(self, again: Bits<1>, args: impl Lanes, exit: Wire) {
        let fields = args.into_lanes();
        self.finish_loop(again.untyped(), &fields, (exit, &fields), R::widths());
    }

    /// Both successors inherit the original ticket and the current step.
    pub fn finish_loop(
        self,
        again: Wire,
        next: &[Wire],
        exit: (Wire, &[Wire]),
        bits: impl AsRef<[usize]>,
    ) {
        forward(
            self.b,
            again,
            next,
            exit,
            &[self.ticket, self.now.step.untyped()],
            &result_bits(bits.as_ref()),
        );
    }
}
