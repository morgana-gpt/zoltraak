use crate::{Context, DataKind, Forwarded, Hot, Wire, channels::*, hints, hot::Clock};
use rcs::dsl::build::{
    Builder, Config,
    helpers::{checked_add, checked_sub, overflowing_sub, select},
    primitives::{join, shift_up, split, zero_ext_high},
    scoped,
};

/// Account identity is separate from the executable code handle. These
/// parameters are chosen by the call site, including for delegated execution.
#[derive(Clone, Copy)]
pub struct FrameInfo {
    pub account: Wire,
    pub caller: Wire,
    pub value: Wire,
    pub read_only: Wire,
}

/// The surrounding component authenticates which exit is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Revert,
    Fault,
}

// Both views pack the backing frame birth (40), paid words (21), byte
// offset (26) and length (26). Depth follows from the relationship.
enum ViewAccess {
    Read,
    Retire,
    Resume(Wire),
}

pub trait Frames {
    /// Forward gas to a child. The current instruction is saved as the
    /// continuation, so the caller must advance it before entering.
    fn enter(&mut self, code: Wire, gas: Wire, info: FrameInfo);
    fn frame_info(&mut self) -> FrameInfo;
    /// Read the suspended caller's paid RAM. Slice bounds for calldata
    /// are the responsibility of the surrounding call protocol.
    fn load_parent_word(&mut self, index: Wire) -> Wire;
    /// Read the most recently returned child's paid RAM. A fault leaves
    /// no view. A revert preserves the data. Slice bounds belong to the caller.
    fn load_child_word(&mut self, index: Wire) -> Wire;
    fn leave(&mut self, outcome: Outcome);
    /// Close a root and return unspent execution gas only.
    /// Use Context::settle_with_refund for transaction pricing.
    fn settle(self, outcome: Outcome) -> Wire;
}

impl<'a, 'cfg, C: Config> Context<'a, 'cfg, C> {
    pub fn begin(
        b: &'a mut Builder<'cfg, C>,
        tx: Wire,
        code: Wire,
        gas: Wire,
        info: FrameInfo,
    ) -> Self {
        let reserved = zero(b, 24);
        before(b, reserved, width(tx, 24));
        let step = zero(b, 40);
        let depth = zero(b, 10);
        hints::begin::apply(b, [tx]);
        Channel::Journal.send(b, &[tx, step, step]);
        let hot = Hot::fresh(b, Clock { tx, step }, depth, code, gas, info.read_only);
        let no_parent = zero(b, 113);
        let mut ctx = Self { b, hot };
        ctx.open_frame(info, no_parent);
        ctx
    }

    fn open_frame(&mut self, info: FrameInfo, parent: Wire) {
        let born = self.hot.frame_id(self.b);
        let args = [born, info.account, info.caller, info.value, parent];
        hints::open_frame::apply(self.b, args);
        let empty = zero(self.b, 113);
        Channel::Frame.send(
            self.b,
            &[born, self.hot.born, info.account, info.caller, info.value],
        );
        Channel::InputView.send(self.b, &[born, self.hot.born, parent]);
        Channel::OutputView.send(self.b, &[born, self.hot.born, empty]);
    }

    /// Admission runs at depth zero and pays intrinsic gas before this
    /// boundary. Give execution its own birth timestamp at the same depth
    /// so a root failure rewinds only the execution writes.
    pub(crate) fn begin_execution(&mut self, info: FrameInfo, gas: Wire) {
        let root = zero(self.b, 10);
        equal(self.b, self.hot.depth, root);
        self.retire(Outcome::Success);
        let clock = self.tick();
        let blank = zero(self.b, 32);
        self.hot = Hot::fresh(self.b, clock, root, blank, gas, info.read_only);
        let parent = zero(self.b, 113);
        self.open_frame(info, parent);
    }

    // Each frame owns three independent histories keyed by the same birth.
    // On retirement consume all three at one step before WG1 pops the frame.
    fn access_frame(&mut self, retire: bool) -> FrameInfo {
        let current = self.tick();
        if retire {
            self.access_view(DataKind::Calldata, current.step, ViewAccess::Retire);
            self.access_view(DataKind::Returndata, current.step, ViewAccess::Retire);
        }
        let b = &mut *self.b;
        let born = self.hot.frame_id(b);
        let done = b.constant(1, &[retire as u64]);
        let [previous, account, caller, value] =
            hints::frame_info::apply(b, [born, current.step, done]).map(|v| b.to_wtns(v));
        before(b, previous, current.step);
        Channel::Frame.receive(b, &[born, previous, account, caller, value]);
        if !retire {
            Channel::Frame.send(b, &[born, current.step, account, caller, value]);
        }
        FrameInfo {
            account,
            caller,
            value,
            read_only: self.hot.read_only,
        }
    }

    fn access_view(&mut self, kind: DataKind, step: Wire, access: ViewAccess) -> Wire {
        let b = &mut *self.b;
        let born = self.hot.frame_id(b);
        let channel = match kind {
            DataKind::Calldata => Channel::InputView,
            DataKind::Returndata => Channel::OutputView,
        };
        let output = b.constant(1, &[(kind == DataKind::Returndata) as u64]);
        let [previous, view] =
            hints::frame_memory::apply(b, [born, step, output]).map(|v| b.to_wtns(v));
        before(b, previous, step);
        channel.receive(b, &[born, previous, view]);
        let latest = match access {
            ViewAccess::Retire => return view,
            ViewAccess::Read => view,
            ViewAccess::Resume(child) => {
                assert_eq!(kind, DataKind::Returndata);
                hints::returned::apply(b, [child]);
                child
            }
        };
        channel.send(b, &[born, step, latest]);
        view
    }

    fn view_record(&mut self, kind: DataKind) -> Wire {
        let step = self.tick().step;
        self.access_view(kind, step, ViewAccess::Read)
    }

    /// The authenticated (base, length) in bytes. Root input defaults to empty.
    pub fn frame_bounds(&mut self, kind: DataKind) -> (Wire, Wire) {
        let (_, base, len) = self.frame_view(kind);
        (base, len)
    }

    // The backing memory and the byte interval belong to one frame read.
    pub(crate) fn frame_view(&mut self, kind: DataKind) -> (Wire, Wire, Wire) {
        let view = self.view_record(kind);
        let (memory, range) = self.b.apply(split, (view, 61));
        let (base, len) = self.b.apply(split, (width(range, 52), 26));
        (
            memory,
            self.b.apply(zero_ext_high, (base, 32)),
            self.b.apply(zero_ext_high, (len, 32)),
        )
    }

    pub(crate) fn set_return(&mut self, child: Wire, returndata: Wire) {
        let child = self.b.apply(join, (child, returndata));
        let step = self.tick().step;
        self.access_view(DataKind::Returndata, step, ViewAccess::Resume(child));
    }

    pub(crate) fn retire(&mut self, outcome: Outcome) -> (Wire, Wire) {
        let account = self.access_frame(true).account;
        if outcome != Outcome::Success {
            self.rewind();
        }
        let gas = match outcome {
            Outcome::Fault => zero(self.b, 32),
            _ => self.hot.gas,
        };
        (gas, account)
    }

    pub(crate) fn suspend(
        &mut self,
        code: Wire,
        gas: impl Into<Forwarded>,
        info: FrameInfo,
        calldata: Wire,
        continuation: Wire,
    ) {
        let Forwarded { debit, grant } = gas.into();
        self.charge(debit);
        let birth = self.tick();
        let b = &mut *self.b;
        b.assert_and(self.hot.read_only, info.read_only, self.hot.read_only);
        let depth = bump(b, self.hot.depth);
        // The parent's clock at suspension is exactly the child's frame ID.
        let [id, location, counters, identity] = self.hot.pack(b);
        let saved = [id, location, counters, identity, continuation];
        hints::suspend::apply(b, saved);
        Channel::Parent.send(b, &saved);
        let parent = b.apply(join, (self.hot.born, self.hot.words));
        self.hot = Hot::fresh(b, birth, depth, code, grant, info.read_only);
        let view = self.b.apply(join, (parent, calldata));
        self.open_frame(info, view);
    }
}

impl<C: Config> Frames for Context<'_, '_, C> {
    fn frame_info(&mut self) -> FrameInfo {
        self.access_frame(false)
    }

    fn load_parent_word(&mut self, index: Wire) -> Wire {
        let view = self.view_record(DataKind::Calldata);
        let one = self.b.constant(10, &[1]);
        let depth = checked_sub(self.b, self.hot.depth, one);
        let (memory, _) = self.b.apply(split, (view, 61));
        self.read_view(depth, memory, index)
    }

    fn load_child_word(&mut self, index: Wire) -> Wire {
        let view = self.view_record(DataKind::Returndata);
        let depth = bump(self.b, self.hot.depth);
        let (memory, _) = self.b.apply(split, (view, 61));
        self.read_view(depth, memory, index)
    }

    fn enter(&mut self, code: Wire, gas: Wire, info: FrameInfo) {
        self.enter_raw(code, gas, info);
    }

    fn leave(&mut self, outcome: Outcome) {
        self.leave_raw(outcome);
    }

    fn settle(self, outcome: Outcome) -> Wire {
        self.settle_root(outcome, None)
    }
}

impl<C: Config> Context<'_, '_, C> {
    /// Return unused gas after the refund cap and transaction data floor.
    /// The runner authenticates both u32 inputs. The limit includes intrinsic gas.
    pub fn settle_with_refund(
        self,
        outcome: Outcome,
        gas_limit: Wire,
        calldata_floor: Wire,
    ) -> Wire {
        self.settle_root(outcome, Some((gas_limit, calldata_floor)))
    }

    fn settle_root(mut self, outcome: Outcome, pricing: Option<(Wire, Wire)>) -> Wire {
        let gas = self.retire_root(outcome, pricing);
        self.close_journal();
        self.close_local_histories();
        gas
    }

    pub(crate) fn retire_root(&mut self, outcome: Outcome, pricing: Option<(Wire, Wire)>) -> Wire {
        let root = zero(self.b, 10);
        equal(self.b, root, self.hot.depth);
        let (mut gas, _) = self.retire(outcome);
        if let Some((limit, floor)) = pricing {
            // Read after any root rollback and before closing local histories.
            let credit = self.refund_counter();
            gas = refunded_gas(self.b, gas, limit, floor, credit);
        }
        gas
    }
}

// EIP-3529 caps the credit at floor(used / 5). EIP-7623 then imposes
// a lower bound on charged gas, hence an upper bound on returned gas.
#[scoped]
fn refunded_gas(b: &mut Builder, gas: Wire, limit: Wire, floor: Wire, credit: Wire) -> Wire {
    let used = checked_sub(b, width(limit, 32), gas);
    let [q] = hints::refund_limit::apply(b, [used]);
    let q = b.to_wtns(q);
    // The 30-bit quotient can be shifted by two without losing any bits.
    let cap = b.apply(zero_ext_high, (q, 32));
    let four = b.apply(shift_up, (cap, 2));
    let five_q = checked_add(b, four, cap);
    let remainder = checked_sub(b, used, five_q);
    let five = b.constant(32, &[5]);
    before(b, remainder, five);

    let wide = b.apply(zero_ext_high, (cap, 64));
    let (_, below) = overflowing_sub(b, credit, wide);
    let low = b.apply(split, (credit, 32)).0;
    let refund = select(b, below, low, cap);
    let remaining = checked_add(b, gas, refund);
    let maximum = checked_sub(b, limit, width(floor, 32));
    let (_, less) = overflowing_sub(b, remaining, maximum);
    select(b, less, remaining, maximum)
}
