//! The continuation belongs to the suspended parent. The child can choose
//! its return range, but cannot change the destination or result policy.
use crate::{
    Bits, Context, FrameInfo, Handoff, Hot, MemoryRange, OpcodeRunner, Outcome, Stack, Wire,
    channels::Channel, hints, hot::PackedHot,
};
use rcs::dsl::build::{
    Builder, Config, Dag, Lanes,
    helpers::{is_zero, zero},
    primitives::*,
};

/// The caller pays the capped debit. Value-bearing CALL and CALLCODE
/// grant a stipend on top. Other entries use equal amounts.
#[derive(Clone, Copy)]
pub struct Forwarded {
    pub debit: Bits<32>,
    pub grant: Bits<32>,
}
impl From<Wire> for Forwarded {
    fn from(gas: Wire) -> Self {
        let gas = gas.try_into().expect("forwarded gas must be 32 bits");
        Self {
            debit: gas,
            grant: gas,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Raw = 0,
    Call = 1,
    Create = 2,
}

impl Kind {
    fn continuation(self, b: &mut Builder<impl Config>, destination: Bits<52>) -> Bits<54> {
        let kind = b.literal::<2>(self as u64);
        destination.join(b, kind)
    }
}

struct Suspended {
    parent: Hot,
    output: Bits<52>,
    kind: Bits<2>,
}

impl<C: Config> Context<'_, '_, C> {
    pub(crate) fn enter_raw(&mut self, code: Wire, gas: Wire, info: FrameInfo) {
        let empty = self.b.literal(0);
        let raw = self.b.literal(0);
        self.suspend(code, gas, info, empty, raw);
    }

    /// CALL, CALLCODE, DELEGATECALL and STATICCALL share this continuation.
    /// The opcode supplies its account rules, forwarded gas and paid windows.
    pub fn enter_call(
        &mut self,
        code: Wire,
        gas: impl Into<Forwarded>,
        info: FrameInfo,
        input: MemoryRange,
        output: MemoryRange,
    ) {
        let calldata = input.pack(self);
        let destination = output.pack(self);
        let continuation = Kind::Call.continuation(self.b, destination);
        self.advance_pc();
        self.suspend(code, gas, info, calldata, continuation);
    }

    /// CREATE and CREATE2 execute init code with empty calldata.
    /// info.account is the address returned on success.
    pub fn enter_create(&mut self, code: Wire, gas: Wire, info: FrameInfo) {
        let writable = self.b.literal(0);
        self.hot.read_only.assert_equal(self.b, writable);
        info.read_only.assert_equal(self.b, writable);
        let empty = self.b.literal(0);
        let continuation = Kind::Create.continuation(self.b, empty);
        self.advance_pc();
        self.suspend(code, gas, info, empty, continuation);
    }

    /// A failed attempt or an immediate empty-code success. No gas is forwarded.
    /// The opcode proves this case and advances normally with ctx.next().
    pub fn call_without_child(&mut self, success: bool) {
        let empty = self.b.literal(0);
        let range = self.b.literal(0);
        self.set_return(empty, range);
        let result = self.b.constant(256, &[success as u64, 0, 0, 0]);
        self.push(result);
    }

    fn suspended(&mut self) -> Suspended {
        let b = &mut *self.b;
        let id = self.hot.frame_id(b);
        let [location, counters, identity, continuation] =
            hints::resume::apply(b, [id]).map(|v| b.to_wtns(v));
        Channel::Parent.receive(b, &[id, location, counters, identity, continuation]);
        let parent = PackedHot::from_lanes([id, location, counters, identity]).unpack(b);
        let depth = parent.depth.checked_increment(b);
        depth.assert_equal(b, self.hot.depth);
        let (output, kind) = b.typed::<54>(continuation).split(b);
        Suspended {
            parent,
            output,
            kind,
        }
    }

    pub(crate) fn leave_raw(&mut self, outcome: Outcome) {
        let saved = self.suspended();
        self.restore(saved, Kind::Raw, outcome, None);
    }

    /// Straight-line CALL return. The parent resumes at its saved next PC.
    pub fn leave_call(&mut self, outcome: Outcome, output: Option<MemoryRange>) {
        let data = output.map(|bytes| bytes.pack(self));
        let saved = self.suspended();
        self.restore(saved, Kind::Call, outcome, data);
    }

    /// Straight-line CREATE return after the program has handled code deposit.
    /// Only a revert carries bytes back to the caller.
    pub fn leave_create(&mut self, outcome: Outcome, revert: Option<MemoryRange>) {
        assert!(outcome == Outcome::Revert || revert.is_none());
        let data = revert.map(|bytes| bytes.pack(self));
        let saved = self.suspended();
        self.restore(saved, Kind::Create, outcome, data);
    }

    fn restore(
        &mut self,
        saved: Suspended,
        kind: Kind,
        outcome: Outcome,
        output: Option<Bits<52>>,
    ) {
        assert!(outcome != Outcome::Fault || output.is_none());
        let expected = self.b.literal(kind as u64);
        saved.kind.assert_equal(self.b, expected);
        let data = output.unwrap_or_else(|| self.b.literal(0));
        let (refund, account) = self.retire(outcome);
        let b = &mut *self.b;
        let child_born = self.hot.born;
        let child =
            if outcome == Outcome::Fault || (kind == Kind::Create && outcome == Outcome::Success) {
                b.literal(0)
            } else {
                child_born.join(b, self.hot.words)
            };
        let mut parent = saved.parent;
        parent.clock = self.hot.clock;
        parent.gas = parent.gas.checked_add(b, b.typed(refund));
        self.hot = parent;
        self.set_return(child, data);
        if kind == Kind::Raw {
            return;
        }
        if kind == Kind::Call && output.is_some() {
            self.copy_return(child_born, data, saved.output);
        }
        let result = match (kind, outcome) {
            (Kind::Call, Outcome::Success) => self.b.constant(256, &[1, 0, 0, 0]),
            (Kind::Create, Outcome::Success) => self.b.apply(zero_ext_high, (account, 256)),
            _ => zero(self.b, 256),
        };
        self.push(result);
    }
}

impl<C: OpcodeRunner> Context<'_, '_, C> {
    /// Suspend this CALL-family opcode and fetch the child's first instruction.
    pub fn call(
        mut self,
        code: Wire,
        gas: Wire,
        info: FrameInfo,
        input: MemoryRange,
        output: MemoryRange,
    ) -> Handoff {
        self.enter_call(code, gas, info, input, output);
        let pc = self.hot.pc();
        self.next_at(pc)
    }

    /// Suspend CREATE or CREATE2 and start the supplied init code at PC zero.
    pub fn create(mut self, code: Wire, gas: Wire, info: FrameInfo) -> Handoff {
        self.enter_create(code, gas, info);
        let pc = self.hot.pc();
        self.next_at(pc)
    }

    /// Standard runner exit. The program binds root outputs and handles
    /// successful init code while the child and its journal are still live.
    /// A failed code deposit faults the creation.
    pub fn finish_frame(
        mut self,
        mut outcome: Outcome,
        output: Option<MemoryRange>,
        root: impl FnOnce(Self, Outcome, Option<MemoryRange>),
        deposit: impl FnOnce(&mut Self, Option<&MemoryRange>) -> bool,
    ) {
        assert!(outcome != Outcome::Fault || output.is_none());
        let mut data = output.as_ref().map(|bytes| bytes.pack(&mut self));
        let top = is_zero(self.b, self.hot.depth());
        if self.b.branch(top) {
            return root(self, outcome, output);
        }
        let saved = self.suspended();
        let (_, create) = saved.kind.split::<1, 1>(self.b);
        let kind = if create.branch(self.b) {
            if outcome == Outcome::Success {
                if !deposit(&mut self, output.as_ref()) {
                    outcome = Outcome::Fault;
                }
                data = None;
            }
            Kind::Create
        } else {
            Kind::Call
        };
        self.restore(saved, kind, outcome, data);
        let pc = self.hot.pc();
        C::next_at(self, pc);
    }
}
