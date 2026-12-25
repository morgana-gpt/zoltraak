use crate::{Context, DataKind, Forwarded, Hot, Wire, channels::*, hints, hot::Clock};
use rcs::dsl::build::{
    Builder, Config,
    helpers::checked_sub,
    primitives::{join, split, zero_ext_high},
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
struct Cold {
    info: FrameInfo,
    parent: Wire,
    child: Wire,
}

enum FrameAccess {
    Read,
    Retire,
    Resume { child: Wire },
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
    /// Consume the root and return the refundable gas balance.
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
            &[
                born,
                self.hot.born,
                info.account,
                info.caller,
                info.value,
                parent,
                empty,
            ],
        );
    }

    fn access_frame(&mut self, access: FrameAccess) -> Cold {
        let retire = matches!(access, FrameAccess::Retire);
        let current = self.tick();
        let b = &mut *self.b;
        let born = self.hot.frame_id(b);
        let done = b.constant(1, &[retire as u64]);
        let [previous, account, caller, value, parent, child] =
            hints::frame_info::apply(b, [born, current.step, done]).map(|v| b.to_wtns(v));
        before(b, previous, current.step);
        Channel::Frame.receive(b, &[born, previous, account, caller, value, parent, child]);
        if !retire {
            let latest = if let FrameAccess::Resume { child: returned } = access {
                hints::returned::apply(b, [returned]);
                returned
            } else {
                child
            };
            Channel::Frame.send(
                b,
                &[born, current.step, account, caller, value, parent, latest],
            );
        }
        Cold {
            info: FrameInfo {
                account,
                caller,
                value,
                read_only: self.hot.read_only,
            },
            parent,
            child,
        }
    }

    /// The authenticated (base, length) in bytes. Root input defaults to empty.
    pub fn frame_bounds(&mut self, kind: DataKind) -> (Wire, Wire) {
        let frame = self.access_frame(FrameAccess::Read);
        let view = match kind {
            DataKind::Calldata => frame.parent,
            DataKind::Returndata => frame.child,
        };
        let (_, range) = self.b.apply(split, (view, 61));
        let (base, len) = self.b.apply(split, (range, 26));
        (
            self.b.apply(zero_ext_high, (base, 32)),
            self.b.apply(zero_ext_high, (len, 32)),
        )
    }

    pub(crate) fn set_return(&mut self, child: Wire, returndata: Wire) {
        let child = self.b.apply(join, (child, returndata));
        self.access_frame(FrameAccess::Resume { child });
    }

    pub(crate) fn retire(&mut self, outcome: Outcome) -> (Wire, Wire) {
        let account = self.access_frame(FrameAccess::Retire).info.account;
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
        self.access_frame(FrameAccess::Read).info
    }

    fn load_parent_word(&mut self, index: Wire) -> Wire {
        let view = self.access_frame(FrameAccess::Read).parent;
        let one = self.b.constant(10, &[1]);
        let depth = checked_sub(self.b, self.hot.depth, one);
        let (memory, _) = self.b.apply(split, (view, 61));
        self.read_view(depth, memory, index)
    }

    fn load_child_word(&mut self, index: Wire) -> Wire {
        let view = self.access_frame(FrameAccess::Read).child;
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

    fn settle(mut self, outcome: Outcome) -> Wire {
        let root = zero(self.b, 10);
        equal(self.b, root, self.hot.depth);
        let (gas, _) = self.retire(outcome);
        self.close_journal();
        self.close_local_histories();
        gas
    }
}
