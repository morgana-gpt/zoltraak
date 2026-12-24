use crate::{Context, Hot, Wire, channels::*, hints, hot::Clock};
use rcs::dsl::build::{
    Builder, Config,
    helpers::{checked_add, checked_sub},
    primitives::join,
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

// A view describes the frame incarnation and its paid word extent. Depth
// follows from the relationship. It cannot be supplied by the caller.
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
        let no_parent = zero(b, 61);
        let mut ctx = Self { b, hot };
        ctx.open_frame(info, no_parent);
        ctx
    }

    fn open_frame(&mut self, info: FrameInfo, parent: Wire) {
        let born = self.hot.clock.full(self.b);
        let args = [born, info.account, info.caller, info.value, parent];
        hints::open_frame::apply(self.b, args);
        let empty = zero(self.b, 61);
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
        let born = Clock {
            tx: current.tx,
            step: self.hot.born,
        }
        .full(b);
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

    fn retire(&mut self, outcome: Outcome) -> Wire {
        self.access_frame(FrameAccess::Retire);
        if outcome != Outcome::Success {
            self.rewind();
        }
        match outcome {
            Outcome::Fault => zero(self.b, 32),
            _ => self.hot.gas,
        }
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
        self.read_view(depth, view, index)
    }

    fn load_child_word(&mut self, index: Wire) -> Wire {
        let view = self.access_frame(FrameAccess::Read).child;
        let depth = bump(self.b, self.hot.depth);
        self.read_view(depth, view, index)
    }

    fn enter(&mut self, code: Wire, gas: Wire, info: FrameInfo) {
        self.charge(gas);
        let birth = self.tick();
        let b = &mut *self.b;
        // Static execution is inherited. A child may add the restriction.
        b.assert_and(self.hot.read_only, info.read_only, self.hot.read_only);
        let depth = bump(b, self.hot.depth);
        let saved = self.hot.pack(b);
        hints::suspend::apply(b, saved);
        Channel::Parent.send(b, &saved);
        let parent = b.apply(join, (self.hot.born, self.hot.words));
        self.hot = Hot::fresh(b, birth, depth, code, gas, info.read_only);
        self.open_frame(info, parent);
    }

    fn leave(&mut self, outcome: Outcome) {
        let returned = self.retire(outcome);
        let b = &mut *self.b;
        let clock = self.hot.clock;
        let birth = Clock {
            tx: clock.tx,
            step: self.hot.born,
        }
        .full(b);
        let [location, counters, identity] = hints::resume::apply(b, [birth]).map(|v| b.to_wtns(v));
        let saved = [birth, location, counters, identity];
        Channel::Parent.receive(b, &saved);
        let mut parent = Hot::unpack(b, saved);
        let depth = bump(b, parent.depth);
        equal(b, depth, self.hot.depth);
        parent.clock = clock;
        parent.gas = checked_add(b, parent.gas, returned);
        let child = if outcome == Outcome::Fault {
            zero(b, 61)
        } else {
            b.apply(join, (self.hot.born, self.hot.words))
        };
        self.hot = parent;
        self.access_frame(FrameAccess::Resume { child });
    }

    fn settle(mut self, outcome: Outcome) -> Wire {
        let root = zero(self.b, 10);
        equal(self.b, root, self.hot.depth);
        let gas = self.retire(outcome);
        self.close_journal();
        self.close_local_histories();
        gas
    }
}
