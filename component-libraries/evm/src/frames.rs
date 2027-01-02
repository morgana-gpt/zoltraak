use crate::{
    Bits, Context, DataKind, Forwarded, Hot, Wire, channels::Channel, hints, hot::Timestamp,
};
use rcs::dsl::build::{
    Builder, Config,
    helpers::{
        assert_equal, assert_lt, checked_add, checked_increment, checked_sub, overflowing_sub,
        select, zero,
    },
    primitives::{shift_up, split, zero_ext_high},
    scoped,
};

/// Account identity is separate from the executable code handle. These
/// parameters are chosen by the call site, including for delegated execution.
#[derive(Clone, Copy)]
pub struct FrameInfo {
    pub account: Bits<160>,
    pub caller: Bits<160>,
    pub value: Bits<256>,
    pub read_only: Bits<1>,
}

impl FrameInfo {
    /// Initial context before the transaction's sender and destination are known.
    pub(crate) fn empty(b: &mut Builder<impl Config>) -> Self {
        let address = b.literal(0);
        Self {
            account: address,
            caller: address,
            value: b.literal(0),
            read_only: b.literal(0),
        }
    }
}

/// The surrounding component authenticates which exit is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Revert,
    Fault,
}

// One timestamp per immutable field. The coordinator uses the same
// order for the mask and the three predecessor timestamps.
const ACCOUNT: usize = 0;
const CALLER: usize = 1;
const VALUE: usize = 2;
const FIELDS: [Channel; 3] = [
    Channel::FrameAccount,
    Channel::FrameCaller,
    Channel::FrameValue,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameAccess {
    Read,
    FirstRead,
    Retire,
}

// Both views pack the backing frame birth (40), paid words (21), byte
// offset (26) and length (26). Depth follows from the relationship.
enum ViewAccess {
    Read,
    Retire,
    Resume(Bits<113>),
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
        assert_lt(b, reserved, tx.expect_width(24));
        let step = zero(b, 40);
        let depth = zero(b, 10);
        hints::begin::apply(b, [tx]);
        Channel::Journal.send(b, &[tx, step, step]);
        let hot = Hot::fresh(
            b,
            Timestamp::new(b, tx, step),
            depth,
            code,
            gas,
            info.read_only,
        );
        let no_parent = b.literal(0);
        let mut ctx = Self { b, hot };
        ctx.open_frame(info, no_parent);
        ctx
    }

    fn open_frame(&mut self, info: FrameInfo, parent: Bits<113>) {
        let parent = parent.untyped();
        let born = self.hot.frame_id(self.b);
        let account = info.account.untyped();
        let caller = info.caller.untyped();
        let value = info.value.untyped();
        let args = [born, account, caller, value, parent];
        hints::open_frame::apply(self.b, args);
        let empty = zero(self.b, 113);
        for (channel, word) in FIELDS.into_iter().zip([account, caller, value]) {
            channel.send(self.b, &[born, self.hot.frame_start(), word]);
        }
        Channel::InputView.send(self.b, &[born, self.hot.frame_start(), parent]);
        Channel::OutputView.send(self.b, &[born, self.hot.frame_start(), empty]);
    }

    /// Admission runs at depth zero and pays intrinsic gas before this
    /// boundary. Give execution its own birth timestamp at the same depth
    /// so a root failure rewinds only the execution writes.
    pub(crate) fn begin_execution(&mut self, info: FrameInfo, gas: Wire) {
        let root = zero(self.b, 10);
        assert_equal(self.b, self.hot.depth(), root);
        self.retire(Outcome::Success);
        let clock = self.tick();
        let blank = zero(self.b, 32);
        self.hot = Hot::fresh(self.b, clock, root, blank, gas, info.read_only);
        let parent = self.b.literal(0);
        self.open_frame(info, parent);
    }

    // Bind each field to its own predecessor. A one-field read does not
    // materialize the other values. Retire all histories before popping.
    fn access_frame<const N: usize>(
        &mut self,
        fields: [usize; N],
        access: FrameAccess,
    ) -> [Wire; N] {
        let step = self.hot.step();
        let mask = if access == FrameAccess::Retire {
            assert_eq!(fields.as_slice(), [ACCOUNT, CALLER, VALUE]);
            self.access_view(DataKind::Calldata, step, ViewAccess::Retire);
            self.access_view(DataKind::Returndata, step, ViewAccess::Retire);
            0
        } else {
            fields.iter().fold(0u64, |mask, i| mask | (1 << i))
        };
        let b = &mut *self.b;
        let born = self.hot.frame_id(b);
        let mask = b.constant(3, &[mask]);
        let [a, c, v, account, caller, value] = hints::frame_info::apply(b, [born, step, mask]);
        if access == FrameAccess::FirstRead {
            assert_lt(b, self.hot.frame_start(), step);
        }
        fields.map(|i| {
            let previous = if access == FrameAccess::FirstRead {
                self.hot.frame_start()
            } else {
                b.to_wtns([a, c, v][i])
            };
            let word = b.to_wtns([account, caller, value][i]);
            FIELDS[i].receive(b, &[born, previous, word]);
            // Each immutable history opens once at birth. Every edge
            // increases its timestamp strictly. Retirement consumes the
            // final tuple without creating another edge.
            if access == FrameAccess::Read {
                assert_lt(b, previous, step);
            }
            if access != FrameAccess::Retire {
                FIELDS[i].send(b, &[born, step, word]);
            }
            word
        })
    }

    /// Read just the account that owns this frame's storage and balance.
    pub fn frame_account(&mut self) -> Wire {
        self.tick();
        self.account_at_current_step()
    }

    pub(crate) fn account_at_current_step(&mut self) -> Wire {
        self.access_frame([ACCOUNT], FrameAccess::Read)[0]
    }

    // Immediately after opening the transaction execution frame, all
    // three histories still have the same authenticated birth step.
    pub(crate) fn initial_frame_info(&mut self) -> FrameInfo {
        self.read_info(FrameAccess::FirstRead)
    }

    pub(crate) fn info_at_current_step(&mut self) -> FrameInfo {
        self.read_info(FrameAccess::Read)
    }

    fn read_info(&mut self, access: FrameAccess) -> FrameInfo {
        let [account, caller, value] = self.access_frame([ACCOUNT, CALLER, VALUE], access);
        FrameInfo {
            account: self.b.typed(account),
            caller: self.b.typed(caller),
            value: self.b.typed(value),
            read_only: self.hot.read_only,
        }
    }

    // Only the zero-operand getters use the incoming dispatch step.
    pub(crate) fn frame_getter(&mut self, opcode: u8) -> Wire {
        let field = match opcode {
            0x30 => ACCOUNT,
            0x33 => CALLER,
            0x34 => VALUE,
            _ => unreachable!(),
        };
        self.access_frame([field], FrameAccess::Read)[0]
    }

    fn access_view(&mut self, kind: DataKind, step: Wire, access: ViewAccess) -> Bits<113> {
        let b = &mut *self.b;
        let born = self.hot.frame_id(b);
        let channel = match kind {
            DataKind::Calldata => Channel::InputView,
            DataKind::Returndata => Channel::OutputView,
        };
        let output = b.constant(1, &[(kind == DataKind::Returndata) as u64]);
        let [previous, view] =
            hints::frame_memory::apply(b, [born, step, output]).map(|v| b.to_wtns(v));
        assert_lt(b, previous, step);
        channel.receive(b, &[born, previous, view]);
        let latest = match access {
            ViewAccess::Retire => return b.typed(view),
            ViewAccess::Read => view,
            ViewAccess::Resume(child) => {
                assert_eq!(kind, DataKind::Returndata);
                hints::returned::apply(b, [child.untyped()]);
                child.untyped()
            }
        };
        channel.send(b, &[born, step, latest]);
        b.typed(view)
    }

    pub(crate) fn frame_size_at_dispatch(&mut self, kind: DataKind) -> Wire {
        let view = self.access_view(kind, self.hot.step(), ViewAccess::Read);
        let (_, len) = view.split::<87, 26>(self.b);
        len.zero_extend::<32>(self.b).untyped()
    }

    fn view_record(&mut self, kind: DataKind) -> Bits<113> {
        let step = self.tick().step.untyped();
        self.access_view(kind, step, ViewAccess::Read)
    }

    /// The authenticated (base, length) in bytes. Root input defaults to empty.
    pub fn frame_bounds(&mut self, kind: DataKind) -> (Wire, Wire) {
        let (_, base, len) = self.frame_view(kind);
        (base.untyped(), len.untyped())
    }

    // The backing memory and the byte interval belong to one frame read.
    pub(crate) fn frame_view(&mut self, kind: DataKind) -> (Bits<61>, Bits<32>, Bits<32>) {
        let view = self.view_record(kind);
        let (memory, range) = view.split::<61, 52>(self.b);
        let (base, len) = range.split::<26, 26>(self.b);
        (memory, base.zero_extend(self.b), len.zero_extend(self.b))
    }

    fn load_frame_word(&mut self, kind: DataKind, index: Wire) -> Wire {
        let view = self.view_record(kind);
        let depth = self.related_depth(kind);
        let (memory, _) = view.split::<61, 52>(self.b);
        self.read_view(depth, memory, self.b.typed(index))
    }

    pub(crate) fn related_depth(&mut self, kind: DataKind) -> Bits<10> {
        let one = self.b.literal(1);
        match kind {
            DataKind::Calldata => self.hot.depth.checked_sub(self.b, one),
            DataKind::Returndata => self.hot.depth.checked_add(self.b, one),
        }
    }

    pub(crate) fn set_return(&mut self, child: Bits<61>, returndata: Bits<52>) {
        let child = child.join(self.b, returndata);
        let step = self.tick().step.untyped();
        self.access_view(DataKind::Returndata, step, ViewAccess::Resume(child));
    }

    pub(crate) fn retire(&mut self, outcome: Outcome) -> (Wire, Wire) {
        self.tick();
        let [account, _, _] = self.access_frame([ACCOUNT, CALLER, VALUE], FrameAccess::Retire);
        if outcome != Outcome::Success {
            self.rewind();
        }
        let gas = match outcome {
            Outcome::Fault => zero(self.b, 32),
            _ => self.hot.gas(),
        };
        (gas, account)
    }

    pub(crate) fn suspend(
        &mut self,
        code: Wire,
        gas: impl Into<Forwarded>,
        info: FrameInfo,
        calldata: Bits<52>,
        continuation: Bits<54>,
    ) {
        let Forwarded { debit, grant } = gas.into();
        self.charge(debit.untyped());
        let birth = self.tick();
        let b = &mut *self.b;
        b.assert_and(
            self.hot.read_only(),
            info.read_only.untyped(),
            self.hot.read_only(),
        );
        let depth = checked_increment(b, self.hot.depth());
        // The parent's clock at suspension is exactly the child's frame ID.
        let [id, location, counters, identity] = self.hot.pack(b).wires();
        let saved = [id, location, counters, identity, continuation.untyped()];
        hints::suspend::apply(b, saved);
        Channel::Parent.send(b, &saved);
        let parent = self.hot.born.join::<21, 61>(b, self.hot.words);
        self.hot = Hot::fresh(b, birth, depth, code, grant.untyped(), info.read_only);
        let view = parent.join(self.b, calldata);
        self.open_frame(info, view);
    }
}

impl<C: Config> Frames for Context<'_, '_, C> {
    fn frame_info(&mut self) -> FrameInfo {
        self.tick();
        self.info_at_current_step()
    }

    fn load_parent_word(&mut self, index: Wire) -> Wire {
        self.load_frame_word(DataKind::Calldata, index)
    }

    fn load_child_word(&mut self, index: Wire) -> Wire {
        self.load_frame_word(DataKind::Returndata, index)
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
        assert_equal(self.b, root, self.hot.depth());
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
    let used = checked_sub(b, limit.expect_width(32), gas);
    let [q] = hints::refund_limit::apply(b, [used]);
    let q = b.to_wtns(q);
    // The 30-bit quotient can be shifted by two without losing any bits.
    let cap = b.apply(zero_ext_high, (q, 32));
    let four = b.apply(shift_up, (cap, 2));
    let five_q = checked_add(b, four, cap);
    let remainder = checked_sub(b, used, five_q);
    let five = b.constant(32, &[5]);
    assert_lt(b, remainder, five);

    let wide = b.apply(zero_ext_high, (cap, 64));
    let (_, below) = overflowing_sub(b, credit, wide);
    let low = b.apply(split, (credit, 32)).0;
    let refund = select(b, below, low, cap);
    let remaining = checked_add(b, gas, refund);
    let maximum = checked_sub(b, limit, floor.expect_width(32));
    let (_, less) = overflowing_sub(b, remaining, maximum);
    select(b, less, remaining, maximum)
}
