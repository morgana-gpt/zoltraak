//! One signed transaction from a bounded input through the final journal
//! release. The block runner owns commitments and schedules the next input.
use super::*;
use crate::{
    BlockField, Context, DataKind, FrameInfo, Frames, HOT_WIDTHS, MemoryRange, OpcodeRunner,
    Outcome, Rom, TxField, bytes::DataWindow, opcodes::message::Execution,
};

component_registry!(pub(crate) TRANSACTION_STEPS: [
    ...super::TRANSACTIONS, crate::code::init_step,
    launch_call, launch_create, fetch, input_bounds, input_word,
    success, revert, fault, accepted, reverted, failed, payments,
    crate::code::instruction::close_short, crate::code::instruction::close_push,
]);
component_registry!(pub ENGINE: [...crate::EXECUTION, ...TRANSACTION_STEPS]);

/// Settle the instruction and raw image histories once, after the last
/// transaction using this engine and before publishing the block result.
pub fn close_images(b: &mut Builder<impl CallConvention>) {
    crate::code::instruction::close(b);
    crate::code::close_images(b);
}

/// Use the normal EVM dispatch convention. TransactionRunner supplies
/// OpcodeRunner for this config, including root calldata and child returns.
pub trait TransactionRunner: CallConvention {
    type Receipt;

    /// Signed transactions read their raw input image. A block runner can
    /// also supply the 32-byte input of an implicit system call.
    fn root_word(ctx: &mut Context<Self>, image: Wire, index: Wire) -> Wire {
        ctx.lookup(image, index)
    }

    /// Resolve a root interval once when its backing is known. Custom readers
    /// keep using root_word unless they explicitly select a raw ROM image.
    fn root_window(_: &mut Context<Self>, _: Wire, base: Wire, len: Wire) -> DataWindow {
        DataWindow::runner(DataKind::Calldata, base, len)
    }

    /// Handle a depth-zero return while the frame and output are live.
    fn finish_root(ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>) {
        finish_signed(ctx, outcome, output)
    }

    /// Bind the input and surviving logs while their histories are live.
    fn receipt(ctx: &mut Context<Self>, tx: Executed) -> Self::Receipt;

    /// All transaction histories are closed. Continue the block or bind
    /// its final state, including the block environment and image catalogue.
    fn advance(b: &mut Builder<Self>, receipt: Self::Receipt);
}

#[derive(Clone, Copy)]
pub struct Executed {
    pub input: Range,
    pub settlement: Settlement,
}

/// Transaction fields carried from settlement into the block's receipt pass.
#[derive(Clone, Copy, Lanes)]
pub struct Settlement {
    pub kind: Bits<8>,
    pub success: Bits<1>,
    pub gas_used: Bits<32>,
    pub blob_gas: Bits<32>,
}

/// Execution and settlement share a single packed word. The image and
/// input length identify the buffer that settlement must close.
#[derive(Clone, Copy, Lanes)]
struct Meta {
    image: Bits<32>,
    len: Bits<32>,
    data: rlp::Bounds,
    limit: Bits<32>,
    floor: Bits<32>,
    blobs: Bits<32>,
    kind: Bits<8>,
    creation: Bits<1>,
}

impl Meta {
    fn encode(self, b: &mut Builder<impl Config>) -> Wire {
        b.pack_lanes::<256>(self).untyped()
    }

    fn decode(b: &mut Builder<impl Config>, entry: Wire) -> Self {
        b.unpack_lanes(entry.expect_width(256))
    }

    fn read(ctx: &mut Context<impl Config>) -> Self {
        let entry = ctx.read_meta();
        Self::decode(ctx.b, entry)
    }
    fn data(&self) -> Range {
        self.data.in_image(self.image)
    }

    fn input_bounds(&self, b: &mut Builder<impl Config>) -> (Wire, Wire) {
        let len = self.data().len(b);
        let blank = b.literal(0);
        (
            self.creation.select(b, blank, self.data.start).untyped(),
            self.creation.select(b, blank, len).untyped(),
        )
    }
}

/// Image zero marks a system call. The block runner binds its single
/// optional calldata word directly to the authenticated header.
pub(crate) fn system_input(ctx: &mut Context<impl Config>, has_input: bool) {
    let empty = ctx.b.literal(0);
    let len = ctx.b.literal(if has_input { 32 } else { 0 });
    let meta = Meta {
        image: empty,
        len: empty,
        data: rlp::Bounds {
            start: empty,
            end: len,
        },
        limit: empty,
        floor: empty,
        blobs: empty,
        kind: ctx.b.literal(0),
        creation: ctx.b.literal(0),
    };
    let word = meta.encode(ctx.b);
    ctx.publish_meta(word);
}

/// The block runner supplies a strictly increasing nonzero 24-bit transaction
/// index and a 32-bit input image. Both budgets precede this transaction.
pub fn execute<C: TransactionRunner>(
    b: &mut Builder<C>,
    tx: Wire,
    image: Wire,
    available: Available,
) {
    let blank = zero(b, 32);
    let frame = FrameInfo::empty(b);
    let mut ctx = Context::begin(b, tx, blank, blank, frame);
    let chain = ctx.block_field(BlockField::ChainId);
    let chain = checked_narrow(ctx.b, chain, 64);
    let input = Buffer::open(&mut ctx, image);
    let envelope = Envelope::read(&mut ctx, &input, chain);
    let admission = envelope.admit(&mut ctx, chain, available);
    let meta = Meta {
        image: input.image,
        len: input.len,
        data: envelope.data().bounds(),
        limit: envelope.fields.gas_limit,
        floor: admission.gas.floor,
        blobs: admission.blobs,
        kind: envelope.fields.kind,
        creation: envelope.fields.creation,
    };
    let word = meta.encode(ctx.b);
    ctx.publish_meta(word);
    let info = FrameInfo {
        account: admission.recipient,
        caller: envelope.fields.sender,
        value: envelope.fields.value,
        ..frame
    };
    ctx.begin_execution(info, admission.gas.execution.untyped());
    let target = select(
        ctx.b,
        meta.creation.untyped(),
        id!(launch_create),
        id!(launch_call),
    );
    ctx.dispatch(target);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn launch_call<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    let mut ctx = Context::receive(b);
    let info = ctx.initial_frame_info();
    let to = ctx.account(info.account.untyped());
    let target = ctx.resolve_root_code(to);
    let no_value = info.value.is_zero(ctx.b);
    let alias = info.caller.equals(ctx.b, info.account);
    let nonzero = no_value.not(ctx.b);
    let distinct = alias.not(ctx.b);
    let transfer = nonzero.and(ctx.b, distinct);
    if transfer.branch(ctx.b) {
        ctx.transfer_call_value(info.caller.untyped(), to, info.value.untyped());
    }
    match target {
        Execution::Precompile(handler) => ctx.dispatch(handler),
        Execution::Empty => ctx.dispatch(id!(accepted)),
        Execution::Bytecode(code) => {
            ctx.hot.code = ctx.b.typed(code);
            ctx.dispatch(id!(fetch));
        }
    }
    b.wtns_return([]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn launch_create<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    let mut ctx = Context::receive(b);
    let address = ctx.account_at_current_step();
    let to = ctx.account(address);
    let available = to.deployable(ctx.b);
    if ctx.b.branch(available) {
        ctx.initialize_created(to);
        let data = Meta::read(&mut ctx).data();
        let id = ctx.load_init(data).id;
        ctx.hot.code = ctx.b.typed(id);
        ctx.dispatch(id!(fetch));
    } else {
        ctx.dispatch(id!(failed));
    }
    b.wtns_return([]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn fetch<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    crate::code::instruction::fetch(Context::receive(b));
    b.wtns_return([]);
}

impl<C: TransactionRunner> OpcodeRunner for C {
    fn next_at(mut ctx: Context<Self>, pc: Wire) {
        let pending = zero(ctx.b, 8);
        ctx.set_instruction(pc, pending);
        ctx.dispatch(id!(fetch));
    }

    fn execute_push(ctx: Context<Self>) -> crate::Handoff {
        // Normal fetch already executes PUSH. A direct continuation to a
        // PUSH opcode uses the same authenticated path at its original PC,
        // avoiding a second set of 32 width-specific raw readers.
        let pc = ctx.hot.pc();
        ctx.next_at(pc)
    }

    fn taken_jump(ctx: Context<Self>, dst: Wire) -> crate::Handoff {
        crate::code::instruction::taken_jump(ctx, dst)
    }

    fn exit(mut ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>) {
        let target = match outcome {
            Outcome::Success => id!(success),
            Outcome::Revert => id!(revert),
            Outcome::Fault => id!(fault),
        };
        let packed = match output {
            Some(bytes) => bytes.pack(&mut ctx),
            None => zero(ctx.b, 52),
        };
        let lanes = ctx.hot.pack(ctx.b);
        ctx.b
            .call_sync(target, &[&lanes[..], &[packed]].concat(), []);
    }
    fn data_bounds(ctx: &mut Context<Self>, kind: DataKind) -> (Wire, Wire) {
        if kind == DataKind::Returndata {
            return ctx.frame_bounds(kind);
        }
        let [a, c, d] = ctx.hot.registers(ctx.b).wires();
        let [base, len] = ctx.call_clocked(id!(input_bounds), &[a, c, d], [32, 32]);
        (base, len)
    }
    fn data_size(ctx: &mut Context<Self>, kind: DataKind) -> Wire {
        if kind == DataKind::Calldata {
            let root = is_zero(ctx.b, ctx.hot.depth());
            if ctx.b.branch(root) {
                // Root creation gets empty calldata. Signed transactions and
                // system calls both authenticate the byte range in metadata.
                let entry = ctx.meta_at_dispatch();
                let meta = Meta::decode(ctx.b, entry);
                let len = meta.data().len(ctx.b);
                let blank = ctx.b.literal(0);
                return meta.creation.select(ctx.b, blank, len).untyped();
            }
        }
        ctx.frame_size_at_dispatch(kind)
    }
    fn data_window(ctx: &mut Context<Self>, kind: DataKind) -> DataWindow {
        if kind == DataKind::Calldata {
            let root = is_zero(ctx.b, ctx.hot.depth());
            if ctx.b.branch(root) {
                let meta = Meta::read(ctx);
                let (base, len) = meta.input_bounds(ctx.b);
                return C::root_window(ctx, meta.image.untyped(), base, len);
            }
        }
        DataWindow::frame(ctx, kind)
    }
    fn data_word(ctx: &mut Context<Self>, kind: DataKind, index: Wire) -> Wire {
        if kind == DataKind::Returndata {
            let i = checked_narrow(ctx.b, index, 21);
            return ctx.load_child_word(i);
        }
        let [a, c, d] = ctx.hot.registers(ctx.b).wires();
        ctx.call_clocked(id!(input_word), &[a, c, d, index], [256])[0]
    }
}

#[component(wtns_inputs=[64,64,59,64,40])]
pub fn input_bounds(b: &mut Builder) {
    let hot = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let result = call.with_memory(hot, |ctx| {
        let root = is_zero(ctx.b, ctx.hot.depth());
        let (base, len) = if ctx.b.branch(root) {
            let meta = Meta::read(ctx);
            meta.input_bounds(ctx.b)
        } else {
            ctx.frame_bounds(DataKind::Calldata)
        };
        [base, len]
    });
    call.reply(result);
}

#[component(wtns_inputs=[64,64,59,32,64,40])]
pub fn input_word<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    let hot = std::array::from_fn(|i| b.wtns_input(i));
    let index = b.wtns_input(3);
    let mut call = Clocked::receive(b);
    let result = call.with_memory(hot, |ctx| {
        let root = is_zero(ctx.b, ctx.hot.depth());
        if ctx.b.branch(root) {
            let meta = Meta::read(ctx);
            C::root_word(ctx, meta.image.untyped(), index)
        } else {
            let i = checked_narrow(ctx.b, index, 21);
            ctx.load_parent_word(i)
        }
    });
    call.reply([result]);
}

const EXIT: [usize; 5] = [64, 64, 64, 59, 52];

fn leave<C: TransactionRunner>(b: &mut Builder<C>, outcome: Outcome) {
    let packed = b.wtns_input(4);
    let mut ctx = Context::receive(b);
    let output = if outcome == Outcome::Fault {
        let empty = zero(ctx.b, 52);
        assert_equal(ctx.b, packed, empty);
        None
    } else {
        let (off, len) = ctx.b.apply(split, (packed, 26));
        Some(ctx.paid_range(off, len))
    };
    ctx.finish_frame(outcome, output, C::finish_root, Context::deposit_code);
    b.wtns_return([]);
}

#[component(wtns_inputs=EXIT)]
pub fn success<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    leave(b, Outcome::Success)
}
#[component(wtns_inputs=EXIT)]
pub fn revert<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    leave(b, Outcome::Revert)
}
#[component(wtns_inputs=EXIT)]
pub fn fault<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    leave(b, Outcome::Fault)
}

pub fn finish_signed<C: TransactionRunner>(
    mut ctx: Context<C>,
    outcome: Outcome,
    output: Option<MemoryRange>,
) {
    let target = match outcome {
        Outcome::Success => {
            let create = Meta::read(&mut ctx).creation.untyped();
            if ctx.b.branch(create) && !ctx.deposit_code(output.as_ref()) {
                id!(failed)
            } else {
                id!(accepted)
            }
        }
        Outcome::Revert => id!(reverted),
        Outcome::Fault => id!(failed),
    };
    ctx.dispatch(target);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn accepted<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    settle(b, Outcome::Success)
}
#[component(wtns_inputs=HOT_WIDTHS)]
pub fn reverted<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    settle(b, Outcome::Revert)
}
#[component(wtns_inputs=HOT_WIDTHS)]
pub fn failed<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    settle(b, Outcome::Fault)
}

fn settle<C: TransactionRunner>(b: &mut Builder<C>, outcome: Outcome) {
    let mut ctx = Context::receive(b);
    let word = ctx.close_meta();
    let meta = Meta::decode(ctx.b, word);
    let remaining = ctx.retire_root(outcome, Some((meta.limit.untyped(), meta.floor.untyped())));
    let remaining = ctx.b.typed(remaining);
    let used = meta.limit.checked_sub(ctx.b, remaining);
    let frame = ctx.hot.registers(ctx.b);
    ctx.call_record::<()>(
        id!(payments),
        Payments {
            frame,
            remaining,
            used,
        },
    );
    let input = Buffer {
        image: meta.image,
        len: meta.len,
    };
    let result = Executed {
        input: input.bytes(ctx.b),
        settlement: Settlement {
            kind: meta.kind,
            success: ctx.b.literal((outcome == Outcome::Success) as u64),
            gas_used: used,
            blob_gas: meta.blobs.shift_up(ctx.b, 17),
        },
    };
    let receipt = C::receipt(&mut ctx, result);
    blobs::close_environment(&mut ctx, meta.blobs);
    input.close(&mut ctx);
    ctx.close_journal();
    ctx.close_local_histories();
    C::advance(b, receipt);
    b.wtns_return([]);
}

// Apply the miner payment and the gas reimbursement before releasing
// SELFDESTRUCT. A recipient can coincide with the sender or be deleted.
#[derive(Lanes)]
struct Payments {
    frame: Registers,
    remaining: Bits<32>,
    used: Bits<32>,
}

#[component(wtns_inputs=clocked::<Payments>())]
pub fn payments(b: &mut Builder) {
    let (mut call, input) = Clocked::receive_record::<Payments>(b);
    call.with_memory(input.frame, |ctx| {
        let sender = ctx.tx_field(TxField::Origin);
        let sender = checked_narrow(ctx.b, sender, 160);
        let miner = ctx.block_field(BlockField::Coinbase);
        let miner = checked_narrow(ctx.b, miner, 160);
        let base = ctx.block_field(BlockField::BaseFee);
        let price = ctx.tx_field(TxField::GasPrice);
        let price = ctx.b.typed::<256>(price);
        let priority = price.checked_sub(ctx.b, ctx.b.typed(base));
        let refund = admission::fee(ctx.b, input.remaining, price);
        let reward = admission::fee(ctx.b, input.used, priority);
        ctx.credit(sender, refund.untyped());
        ctx.credit(miner, reward.untyped());
    });
    call.reply([]);
}
