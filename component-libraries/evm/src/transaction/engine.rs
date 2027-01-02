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
    pub kind: Wire,
    pub success: Wire,
    pub gas_used: Wire,
    pub blob_gas: Wire,
}

struct Meta {
    input: Buffer,
    start: Wire,
    end: Wire,
    limit: Wire,
    floor: Wire,
    blobs: Wire,
    kind: Wire,
    creation: Wire,
}

impl Meta {
    fn encode(&self, b: &mut Builder<impl Config>) -> Wire {
        let entry = join_words(
            b,
            &[
                self.input.image,
                self.input.len,
                self.start,
                self.end,
                self.limit,
                self.floor,
                self.blobs,
                self.kind,
                self.creation,
            ],
        );
        b.apply(zero_ext_high, (entry, 256))
    }

    fn decode(b: &mut Builder<impl Config>, mut entry: Wire) -> Self {
        let [image, len, start, end, limit, floor, blobs] = std::array::from_fn(|_| {
            let (v, rest) = b.apply(split, (entry, 32));
            entry = rest;
            v
        });
        let (kind, rest) = b.apply(split, (entry, 8));
        let creation = checked_narrow(b, rest, 1);
        Self {
            input: Buffer { image, len },
            start,
            end,
            limit,
            floor,
            blobs,
            kind,
            creation,
        }
    }

    fn read(ctx: &mut Context<impl Config>) -> Self {
        let entry = ctx.read_meta();
        Self::decode(ctx.b, entry)
    }
    fn data(&self) -> Range {
        Range {
            image: self.input.image,
            start: self.start,
            end: self.end,
        }
    }

    fn input_bounds(&self, b: &mut Builder<impl Config>) -> (Wire, Wire) {
        let len = self.data().len(b);
        let blank = zero(b, 32);
        (
            select(b, self.creation, blank, self.start),
            select(b, self.creation, blank, len),
        )
    }
}

/// Image zero marks a system call. The block runner binds its single
/// optional calldata word directly to the authenticated header.
pub(crate) fn system_input(ctx: &mut Context<impl Config>, has_input: bool) {
    let empty = zero(ctx.b, 32);
    let len = ctx.b.constant(32, &[if has_input { 32 } else { 0 }]);
    let meta = Meta {
        input: Buffer {
            image: empty,
            len: empty,
        },
        start: empty,
        end: len,
        limit: empty,
        floor: empty,
        blobs: empty,
        kind: zero(ctx.b, 8),
        creation: zero(ctx.b, 1),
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
    let address = zero(b, 160);
    let frame = FrameInfo {
        account: address,
        caller: address,
        value: zero(b, 256),
        read_only: zero(b, 1),
    };
    let mut ctx = Context::begin(b, tx, blank, blank, frame);
    let chain = ctx.block_field(BlockField::ChainId);
    let chain = checked_narrow(ctx.b, chain, 64);
    let input = Buffer::open(&mut ctx, image);
    let envelope = Envelope::read(&mut ctx, &input, chain);
    let admission = envelope.admit(&mut ctx, chain, available);
    let meta = Meta {
        input,
        start: envelope.data.start,
        end: envelope.data.end,
        limit: envelope.gas_limit,
        floor: admission.gas.floor,
        blobs: admission.blobs,
        kind: envelope.kind,
        creation: envelope.creation,
    };
    let word = meta.encode(ctx.b);
    ctx.publish_meta(word);
    let info = FrameInfo {
        account: admission.recipient,
        caller: envelope.sender,
        value: envelope.value,
        ..frame
    };
    ctx.begin_execution(info, admission.gas.execution);
    let target = select(ctx.b, meta.creation, id!(launch_create), id!(launch_call));
    ctx.dispatch(target);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn launch_call<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    let mut ctx = Context::receive(b);
    let info = ctx.initial_frame_info();
    let to = ctx.account(info.account);
    let target = ctx
        .resolve_code(to, false)
        .expect("root resolution has no CALL surcharge");
    let no_value = is_zero(ctx.b, info.value);
    let alias = equals(ctx.b, info.caller, info.account);
    let nonzero = ctx.b.apply(not, no_value);
    let distinct = ctx.b.apply(not, alias);
    let transfer = ctx.b.and(nonzero, distinct);
    if ctx.b.branch(transfer) {
        ctx.transfer_call_value(info.caller, to, info.value);
    }
    match target {
        Execution::Precompile(handler) => ctx.dispatch(handler),
        Execution::Empty => ctx.dispatch(id!(accepted)),
        Execution::Bytecode(code) => {
            ctx.hot.code = code;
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
        ctx.hot.code = ctx.load_init(data).id;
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
        let pc = ctx.hot.pc;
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
        let [_, a, c, d] = ctx.hot.pack(ctx.b);
        let [base, len] = ctx.call_clocked(id!(input_bounds), &[a, c, d], [32, 32]);
        (base, len)
    }
    fn data_size(ctx: &mut Context<Self>, kind: DataKind) -> Wire {
        if kind == DataKind::Calldata {
            let root = is_zero(ctx.b, ctx.hot.depth);
            if ctx.b.branch(root) {
                // Root creation gets empty calldata. Signed transactions and
                // system calls both authenticate the byte range in metadata.
                let entry = ctx.meta_at_dispatch();
                let meta = Meta::decode(ctx.b, entry);
                let len = meta.data().len(ctx.b);
                let blank = zero(ctx.b, 32);
                return select(ctx.b, meta.creation, blank, len);
            }
        }
        ctx.frame_size_at_dispatch(kind)
    }
    fn data_window(ctx: &mut Context<Self>, kind: DataKind) -> DataWindow {
        if kind == DataKind::Calldata {
            let root = is_zero(ctx.b, ctx.hot.depth);
            if ctx.b.branch(root) {
                let meta = Meta::read(ctx);
                let (base, len) = meta.input_bounds(ctx.b);
                return C::root_window(ctx, meta.input.image, base, len);
            }
        }
        DataWindow::frame(ctx, kind)
    }
    fn data_word(ctx: &mut Context<Self>, kind: DataKind, index: Wire) -> Wire {
        if kind == DataKind::Returndata {
            let i = checked_narrow(ctx.b, index, 21);
            return ctx.load_child_word(i);
        }
        let [_, a, c, d] = ctx.hot.pack(ctx.b);
        ctx.call_clocked(id!(input_word), &[a, c, d, index], [256])[0]
    }
}

#[component(wtns_inputs=[64,64,59,64,40])]
pub fn input_bounds(b: &mut Builder) {
    let hot = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let mut result = None;
    call.with_memory(hot, |ctx| {
        let root = is_zero(ctx.b, ctx.hot.depth);
        let (base, len) = if ctx.b.branch(root) {
            let meta = Meta::read(ctx);
            meta.input_bounds(ctx.b)
        } else {
            ctx.frame_bounds(DataKind::Calldata)
        };
        result = Some([base, len]);
    });
    call.reply(result.unwrap());
}

#[component(wtns_inputs=[64,64,59,32,64,40])]
pub fn input_word<C>(b: &mut Builder<C>)
where
    C: TransactionRunner,
{
    let hot = std::array::from_fn(|i| b.wtns_input(i));
    let index = b.wtns_input(3);
    let mut call = Clocked::receive(b);
    let mut result = None;
    call.with_memory(hot, |ctx| {
        let root = is_zero(ctx.b, ctx.hot.depth);
        result = Some(if ctx.b.branch(root) {
            let meta = Meta::read(ctx);
            C::root_word(ctx, meta.input.image, index)
        } else {
            let i = checked_narrow(ctx.b, index, 21);
            ctx.load_parent_word(i)
        });
    });
    call.reply([result.unwrap()]);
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
            let create = Meta::read(&mut ctx).creation;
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
    let remaining = ctx.retire_root(outcome, Some((meta.limit, meta.floor)));
    let used = checked_sub(ctx.b, meta.limit, remaining);
    let [_, a, c, d] = ctx.hot.pack(ctx.b);
    ctx.call_clocked(id!(payments), &[a, c, d, remaining, used], []);
    let result = Executed {
        input: meta.input.bytes(ctx.b),
        kind: meta.kind,
        success: ctx.b.constant(1, &[(outcome == Outcome::Success) as u64]),
        gas_used: used,
        blob_gas: ctx.b.apply(shift_up, (meta.blobs, 17)),
    };
    let receipt = C::receipt(&mut ctx, result);
    blobs::close_environment(&mut ctx, meta.blobs);
    meta.input.close(&mut ctx);
    ctx.close_journal();
    ctx.close_local_histories();
    C::advance(b, receipt);
    b.wtns_return([]);
}

// Apply the miner payment and the gas reimbursement before releasing
// SELFDESTRUCT. A recipient can coincide with the sender or be deleted.
#[component(wtns_inputs=[64,64,59,32,32,64,40])]
pub fn payments(b: &mut Builder) {
    let [a, c, d, remaining, used] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    call.with_memory([a, c, d], |ctx| {
        let sender = ctx.tx_field(TxField::Origin);
        let sender = checked_narrow(ctx.b, sender, 160);
        let miner = ctx.block_field(BlockField::Coinbase);
        let miner = checked_narrow(ctx.b, miner, 160);
        let base = ctx.block_field(BlockField::BaseFee);
        let price = ctx.tx_field(TxField::GasPrice);
        let priority = checked_sub(ctx.b, price, base);
        let refund = admission::fee(ctx.b, remaining, price);
        let reward = admission::fee(ctx.b, used, priority);
        ctx.credit(sender, refund);
        ctx.credit(miner, reward);
    });
    call.reply([]);
}
