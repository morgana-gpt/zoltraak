//! Channel 2 replies carry the ticket, final step and payload.
//! The permutation binds the two endpoints, even across many loop steps.
use crate::{Context, Wire, channels::*, hot::Clock as Timestamp};
use rcs::dsl::build::{Builder, CallConvention, Config, Val, primitives::split};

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
        now.step = bump(b, now.step);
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
        let ticket = self.fresh_tick();
        let ClockRef { b, now } = self.clock();
        let values = invoke(b, target, &[args, &[ticket]].concat(), &bits);
        Channel::Reply.receive(b, &message(ticket, now.step, &values));
        values.try_into().unwrap()
    }

    /// Lend the clock to a helper that needs ticks or nested calls.
    /// The helper returns its final step alongside the application results.
    fn call_clocked<const N: usize>(
        &mut self,
        target: Wire,
        args: &[Wire],
        bits: [usize; N],
    ) -> [Wire; N] {
        let ticket = self.fresh_tick();
        let ClockRef { b, now } = self.clock();
        let args = [args, &[ticket, now.step]].concat();
        let mut values = invoke(b, target, &args, &result_bits(&bits));
        let end = values.pop().unwrap();
        // The channel binds the step to a matching reply. Monotonicity
        // follows from checked issuance and linear forwarding (CONTROLLER.md).
        Channel::Reply.receive(b, &message(ticket, end, &values));
        now.step = end;
        values.try_into().unwrap()
    }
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

fn reply<const N: usize>(
    b: &mut Builder<impl CallConvention>,
    ticket: Wire,
    end: Wire,
    payload: [Wire; N],
) {
    Channel::Reply.send(b, &message(ticket, end, &payload));
    b.wtns_return([]);
    b.unconstr_return(payload);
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
        let ticket = width(b.wtns_input(i), 64);
        Self { b, ticket }
    }

    /// Project the final step from the ticket. WG1 returns only the payload.
    pub fn reply<const N: usize>(self, payload: [Wire; N]) {
        let (step, _) = self.b.apply(split, (self.ticket, 40));
        reply(self.b, self.ticket, step, payload);
    }

    /// Give the original ticket to another [`TailOnly`] helper, with no new tick.
    pub fn forward<const N: usize>(self, target: Wire, args: &[Wire], bits: [usize; N]) {
        self.b
            .forward_call(target, &[args, &[self.ticket]].concat(), &bits);
    }

    /// Forward the ticket to the next iteration or the exit.
    pub fn finish_loop<const N: usize>(
        self,
        again: Wire,
        next: &[Wire],
        exit: (Wire, &[Wire]),
        bits: [usize; N],
    ) {
        forward(self.b, again, next, exit, &[self.ticket], &bits);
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
        let ticket = width(b.wtns_input(i), 64);
        let step = width(b.wtns_input(i + 1), 40);
        let (_, tx) = b.apply(split, (ticket, 40));
        Self {
            b,
            ticket,
            now: Timestamp { tx, step },
        }
    }

    // A copy borrows the caller's frame for memory accesses. Only the clock
    // advances. Keep the ticket frozen and never restore an old step.
    pub(crate) fn with_memory(
        &mut self,
        [location, counters, identity]: [Wire; 3],
        access: impl FnOnce(&mut Context<C>),
    ) {
        let time = self.now.full(self.b);
        let hot = crate::Hot::unpack(self.b, [time, location, counters, identity]);
        let mut ctx = Context { b: self.b, hot };
        access(&mut ctx);
        self.now = ctx.hot.clock;
    }

    /// Send the final step even when the helper spent no additional ticks.
    pub fn reply<const N: usize>(self, payload: [Wire; N]) {
        reply(self.b, self.ticket, self.now.step, payload);
        self.b.unconstr_return([self.now.step]);
    }

    /// Transfer both the original ticket and live step to another clocked helper.
    pub fn forward<const N: usize>(self, target: Wire, args: &[Wire], bits: [usize; N]) {
        self.b.forward_call(
            target,
            &[args, &[self.ticket, self.now.step]].concat(),
            &result_bits(&bits),
        );
    }

    /// Both successors inherit the original ticket and the current step.
    pub fn finish_loop<const N: usize>(
        self,
        again: Wire,
        next: &[Wire],
        exit: (Wire, &[Wire]),
        bits: [usize; N],
    ) {
        forward(
            self.b,
            again,
            next,
            exit,
            &[self.ticket, self.now.step],
            &result_bits(&bits),
        );
    }
}
