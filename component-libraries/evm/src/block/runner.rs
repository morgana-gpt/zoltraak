//! One bounded block. Transaction-local cursor IDs increase through the
//! two header calls, signed messages, withdrawals and two request calls.
//! Each asynchronous return consumes the progress record for its own ID.
use super::*;
use crate::{
    Context, Coordinator, Evm, FrameInfo, Frames, MemoryRange, OpcodeRunner, Outcome, Rom,
    TxEnvironment,
    bytes::{DataWindow, swap_bytes},
    channels::Channel,
    environment::publish_aux,
    opcodes::message::Execution,
    transaction::{Available, Executed, TransactionRunner, engine, receipt},
    trie::{
        self,
        ordered::{self, List},
    },
};
use rcs::dsl::build::{
    BuiltProgram, ComponentIds, Program,
    helpers::{assert_equal, equals, is_zero, require, zero},
};
use requests::{Deposits, Request};

component_registry!(pub BLOCK:[
    run,beacon,history,next,signed,record,withdrawals,withdrawal_requests,
    consolidation_requests,system_return,finish,
    ...crate::EXECUTION_CORE,...crate::bytes::copy::FRAME_COPIES,...engine::TRANSACTION_STEPS,
    ...trie::TRIE,...ordered::ORDERED,...receipt::RECEIPTS,
    ...header::HEADERS,...body::BODY,...requests::REQUESTS
]);

pub struct Osaka;
impl Config for Osaka {
    type Metadata = ();
    const WORD_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
    const COMPONENT_ID_BITS: usize = 64;
}
impl CallConvention for Osaka {
    fn accept(b: &mut Builder<Self>, ids: ComponentIds<'_>, args: &[Wire]) -> Wire {
        Evm::accept(b, ids, args)
    }
    fn call_tuple(b: &mut Builder<Self>, id: Wire, args: &[Wire], results: &[Wire]) -> Vec<Wire> {
        Evm::call_tuple(b, id, args, results)
    }
}

/// Public statement order is tag, trusted parent hash, child hash. The
/// child includes the beacon root, header fields and all body commitments.
pub const TAG: u64 = 0x1500;
pub const START: u64 = 4;
const WITHDRAWALS: u64 = (1 << 24) - 3;
const FIRST_REQUEST: u64 = WITHDRAWALS + 1;
const LAST_REQUEST: u64 = WITHDRAWALS + 2;
const SYSTEM_DATA: u8 = 1;

pub struct Target;
impl Program for Target {
    type Config = Osaka;
    type State = Coordinator;
    type Inputs = [u64; 3];
    fn build() -> BuiltProgram {
        BLOCK.target(run::ID).build(&Osaka).unwrap()
    }
    fn inputs() -> Self::Inputs {
        [0; 3]
    }
}

/// Counters that advance as the runner includes transactions.
#[derive(Clone, Copy, Lanes)]
struct Totals {
    index: Bits<32>,
    count: Bits<32>,
    withdrawals: Bits<32>,
    extra: Bits<8>,
    gas: Bits<64>,
    blobs: Bits<32>,
    size: Bits<32>,
}

#[derive(Clone, Copy, Lanes)]
struct Limits {
    blob_gas: Bits<32>,
    gas: Bits<64>,
    header_bytes: Bits<32>,
}

#[derive(Lanes)]
struct Metadata {
    limits: Limits,
    deposit_count: Bits<32>,
    deposit_tail: Bits<8>,
    request_present: Bits<1>,
}

/// Exact argument and return layout shared by all block continuations.
#[derive(Lanes)]
pub struct PackedProgress {
    totals: Bits<{ Totals::BITS }>,
    metadata: Bits<{ Metadata::BITS }>,
    bloom: Bits<2048>,
    deposits: Bits<256>,
    withdrawals_root: Bits<256>,
    request: Bits<256>,
}

struct Progress {
    totals: Totals,
    limits: Limits,
    deposits: Deposits,
    bloom: Bits<2048>,
    withdrawals_root: Bits<256>,
    request: Request,
}

impl Progress {
    fn pack(&self, b: &mut Builder<impl Config>) -> PackedProgress {
        let metadata = Metadata {
            limits: self.limits,
            deposit_count: self.deposits.count,
            deposit_tail: self.deposits.tail,
            request_present: self.request.present,
        };
        PackedProgress {
            totals: b.pack_lanes(self.totals),
            metadata: b.pack_lanes(metadata),
            bloom: self.bloom,
            deposits: self.deposits.state,
            withdrawals_root: self.withdrawals_root,
            request: self.request.raw,
        }
    }

    fn unpack(b: &mut Builder<impl Config>, packed: PackedProgress) -> Self {
        let totals = b.unpack_lanes(packed.totals);
        let metadata: Metadata = b.unpack_lanes(packed.metadata);
        Self {
            totals,
            limits: metadata.limits,
            deposits: Deposits {
                count: metadata.deposit_count,
                tail: metadata.deposit_tail,
                state: packed.deposits,
            },
            bloom: packed.bloom,
            withdrawals_root: packed.withdrawals_root,
            request: Request {
                present: metadata.request_present,
                raw: packed.request,
            },
        }
    }

    fn receive(b: &mut Builder<impl Config>) -> Self {
        let args = b.input_lanes(0);
        Self::unpack(b, args)
    }

    fn send(&self, b: &mut Builder<impl CallConvention>, target: Wire) {
        let args = self.pack(b);
        b.call_sync_record::<()>(target, args);
    }

    // Store through the existing immutable environment history. This
    // avoids carrying a 2048-bit block bloom through every instruction.
    fn save(&self, b: &mut Builder<impl Config>, tx: Wire) {
        let p = self.pack(b);
        let bloom: [Bits<256>; 8] = b.unpack_lanes(p.bloom);
        let words = [
            p.totals.zero_extend(b),
            p.metadata.zero_extend(b),
            p.deposits,
            p.withdrawals_root,
            p.request,
        ];
        for (i, word) in words.into_iter().chain(bloom).enumerate() {
            publish_aux(b, tx, 2 + i as u8, word.untyped());
        }
    }

    fn take(ctx: &mut Context<impl Config>) -> Self {
        let [
            totals,
            metadata,
            deposits,
            withdrawals_root,
            request,
            bloom @ ..,
        ]: [Bits<256>; 13] = std::array::from_fn(|i| {
            let word = ctx.close_aux(2 + i as u8);
            ctx.b.typed(word)
        });
        let packed = PackedProgress {
            bloom: ctx.b.pack_lanes(bloom),
            totals: totals.checked_narrow(ctx.b),
            metadata: metadata.checked_narrow(ctx.b),
            deposits,
            withdrawals_root,
            request,
        };
        Self::unpack(ctx.b, packed)
    }

    fn image(&self, b: &mut Builder<impl Config>) -> Bits<32> {
        let base = b.literal::<32>(3);
        let extra = self.totals.extra.zero_extend(b);
        let offset = base.checked_add(b, extra);
        offset.checked_add(b, self.totals.index)
    }
}

/// Both ends of the channel commit to these fields in declaration order.
#[derive(Lanes)]
struct Commitments {
    initial: Bits<256>,
    state: Bits<256>,
    transactions: Bits<256>,
    receipts: Bits<256>,
    bloom: Bits<2048>,
    gas: Bits<64>,
    blob_gas: Bits<64>,
    withdrawals: Bits<256>,
    requests: Bits<256>,
}

fn begin<'a, 'cfg>(b: &'a mut Builder<'cfg, Osaka>, id: u64) -> Context<'a, 'cfg, Osaka> {
    let tx = b.constant(24, &[id]);
    let zero32 = zero(b, 32);
    let frame = FrameInfo::empty(b);
    Context::begin(b, tx, zero32, zero32, frame)
}

#[component(unconstr_inputs=[32,32,8])]
pub fn run(b: &mut Builder<Osaka>) {
    let [count, withdrawals, extra] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    // Even one byte per envelope would be bounded by the block size.
    let max = b.constant(32, &[1 << 23]);
    assert_le(b, count, max);
    let mut ctx = begin(b, 1);
    let [first, second] = [1, 2].map(|i| ctx.b.constant(32, &[i]));
    let child = Header::read(&mut ctx, first);
    let parent = Header::read(&mut ctx, second);
    let (env, max) = child.validate(&mut ctx, &parent);
    body::open_history(&mut ctx, env, &parent, extra);
    let _ = ctx.settle(Outcome::Success);
    for (id, word) in [(2, child.beacon), (3, parent.hash)] {
        let tx = b.constant(24, &[id]);
        let raw = b.apply(swap_bytes, word.untyped());
        publish_aux(b, tx, SYSTEM_DATA, raw);
    }
    let tag = b.constant(64, &[TAG]);
    b.right(&[tag, parent.hash.untyped(), child.hash.untyped()]);
    let commitments = Commitments {
        initial: parent.state,
        state: child.state,
        transactions: child.transactions,
        receipts: child.receipts,
        bloom: child.bloom,
        gas: child.used,
        blob_gas: child.blob_used,
        withdrawals: child.withdrawals,
        requests: child.requests,
    };
    Channel::Block.send(b, &commitments.into_lanes());
    let empty = b.literal(0);
    let p = Progress {
        totals: Totals {
            index: empty,
            count: b.typed(count),
            withdrawals: b.typed(withdrawals),
            extra: b.typed(extra),
            gas: b.literal(0),
            blobs: empty,
            size: empty,
        },
        limits: Limits {
            blob_gas: max,
            gas: child.limit,
            header_bytes: child.bytes,
        },
        deposits: Deposits::new(b),
        bloom: b.literal(0),
        withdrawals_root: b.literal(0),
        request: Request {
            present: b.literal(0),
            raw: b.literal(0),
        },
    };
    p.send(b, id!(beacon));
}

#[component(wtns_inputs=PackedProgress::widths())]
pub fn next(b: &mut Builder<Osaka>) {
    let p = Progress::receive(b);
    let (_, more) = p.totals.index.overflowing_sub(b, p.totals.count);
    let target = select(b, more.untyped(), id!(signed), id!(withdrawals));
    p.send(b, target);
    b.wtns_return([]);
}

#[component(wtns_inputs=PackedProgress::widths())]
pub fn signed(b: &mut Builder<Osaka>) {
    let p = Progress::receive(b);
    let first = b.literal(START);
    let tx = p.totals.index.checked_add(b, first).checked_narrow::<24>(b);
    let image = p.image(b);
    let gas = p.limits.gas.checked_sub(b, p.totals.gas);
    let blob_gas = p.limits.blob_gas.checked_sub(b, p.totals.blobs);
    p.save(b, tx.untyped());
    engine::execute(
        b,
        tx.untyped(),
        image.untyped(),
        Available { gas, blob_gas },
    );
    b.wtns_return([]);
}

// A transaction input always starts at zero. Carry its image and length.
#[derive(Lanes)]
struct Record {
    frame: Registers,
    image: Bits<32>,
    end: Bits<32>,
    settlement: engine::Settlement,
}

#[component(wtns_inputs=clocked::<Record>())]
pub fn record(b: &mut Builder) {
    let (mut call, receipt) = Clocked::receive_record::<Record>(b);
    let tx = Executed {
        input: rlp::Range {
            image: receipt.image,
            start: call.b.literal(0),
            end: receipt.end,
        },
        settlement: receipt.settlement,
    };
    let result = call.with_memory(receipt.frame, |ctx| {
        let mut p = Progress::take(ctx);
        let totals = &mut p.totals;
        let (gas, bloom) = receipt::include(ctx, tx, totals.index, totals.count, totals.gas);
        totals.gas = gas;
        totals.blobs = totals.blobs.checked_add(ctx.b, tx.settlement.blob_gas);
        p.bloom = receipt::union(ctx.b, p.bloom, bloom);
        p.deposits.collect(ctx);
        let size = header::transaction_size(ctx.b, tx);
        totals.size = totals.size.checked_add(ctx.b, size);
        totals.index = totals.index.checked_increment(ctx.b);
        p.pack(ctx.b)
    });
    call.reply_record(result);
}

#[component(wtns_inputs=PackedProgress::widths())]
pub fn withdrawals(b: &mut Builder<Osaka>) {
    let mut p = Progress::receive(b);
    p.totals.index.assert_equal(b, p.totals.count);
    let image = p.image(b);
    let mut ctx = begin(b, WITHDRAWALS);
    let (root, len) = body::withdrawals(&mut ctx, image, p.totals.withdrawals);
    p.withdrawals_root = root;
    header::check_size(ctx.b, p.limits.header_bytes, p.totals.size, len);
    let _ = ctx.settle(Outcome::Success);
    p.send(b, id!(withdrawal_requests));
    b.wtns_return([]);
}

const BEACON: [u64; 3] = [0xb8bb8522d0beac02, 0xd732807ef1319fb7, 0xf3df6];
const HISTORY: [u64; 3] = [0x335b175320002935, 0x27f1c53a10cb7a02, 0xf908];
const WITHDRAW: [u64; 3] = [0xd83579a64c007002, 0xef480eb55e80d19a, 0x961];
const CONSOLIDATE: [u64; 3] = [0x8b00f3a590007251, 0xc7ce488642fb579f, 0xbbdd];

#[component(wtns_inputs=PackedProgress::widths())]
pub fn beacon(b: &mut Builder<Osaka>) {
    system(b, 2, BEACON)
}
#[component(wtns_inputs=PackedProgress::widths())]
pub fn history(b: &mut Builder<Osaka>) {
    system(b, 3, HISTORY)
}
#[component(wtns_inputs=PackedProgress::widths())]
pub fn withdrawal_requests(b: &mut Builder<Osaka>) {
    system(b, FIRST_REQUEST, WITHDRAW)
}
#[component(wtns_inputs=PackedProgress::widths())]
pub fn consolidation_requests(b: &mut Builder<Osaka>) {
    system(b, LAST_REQUEST, CONSOLIDATE)
}

fn system(b: &mut Builder<Osaka>, id: u64, address: [u64; 3]) {
    let p = Progress::receive(b);
    let tx = b.constant(24, &[id]);
    p.save(b, tx);
    let account = b.constant(160, &address);
    let caller = b.constant(160, &[u64::MAX - 1, u64::MAX, u32::MAX as u64]);
    let info = FrameInfo {
        account: b.typed(account),
        caller: b.typed(caller),
        value: b.literal(0),
        read_only: b.literal(0),
    };
    let gas = b.constant(32, &[30_000_000]);
    let code = zero(b, 32);
    let mut ctx = Context::begin(b, tx, code, gas, info);
    let gas_price = ctx.block_field(crate::BlockField::BaseFee);
    TxEnvironment {
        origin: caller,
        gas_price,
    }
    .open(ctx.b, tx, &[]);
    engine::system_input(&mut ctx, id < START);
    let to = ctx.account(account);
    if id >= FIRST_REQUEST {
        let empty = to.empty_code(ctx.b);
        let valid = ctx.b.apply(not, empty);
        require(ctx.b, valid);
    }
    match ctx.resolve_root_code(to) {
        Execution::Bytecode(code) => {
            ctx.hot.code = ctx.b.typed(code);
            ctx.dispatch(id!(engine::fetch));
        }
        Execution::Empty => Osaka::exit(ctx, Outcome::Success, None),
        Execution::Precompile(handler) => ctx.dispatch(handler),
    }
    b.wtns_return([]);
}

impl TransactionRunner for Osaka {
    type Receipt = PackedProgress;
    fn root_window(ctx: &mut Context<Self>, image: Wire, base: Wire, len: Wire) -> DataWindow {
        let system = is_zero(ctx.b, image);
        if ctx.b.branch(system) {
            DataWindow::runner(crate::DataKind::Calldata, base, len)
        } else {
            DataWindow::rom(image, base, len)
        }
    }
    fn root_word(ctx: &mut Context<Self>, image: Wire, index: Wire) -> Wire {
        let system = is_zero(ctx.b, image);
        if ctx.b.branch(system) {
            let first = zero(ctx.b, 32);
            assert_equal(ctx.b, index, first);
            ctx.read_aux(SYSTEM_DATA)
        } else {
            ctx.lookup(image, index)
        }
    }

    fn finish_root(mut ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>) {
        let tx = ctx.hot.transaction();
        let first = ctx.b.constant(24, &[START]);
        let end = ctx.b.constant(24, &[WITHDRAWALS]);
        let (_, before) = overflowing_sub(ctx.b, tx, first);
        let (_, after) = overflowing_sub(ctx.b, end, tx);
        let implicit = ctx.b.apply(xor, (before, after));
        if ctx.b.branch(implicit) {
            let hot = ctx.hot.pack(ctx.b);
            let packed = match output {
                Some(range) => range.pack(&mut ctx),
                None => zero(ctx.b, 52),
            };
            let success = ctx.b.constant(1, &[(outcome == Outcome::Success) as u64]);
            ctx.b.call_sync(
                id!(system_return),
                &[&hot[..], &[packed, success]].concat(),
                [],
            );
        } else {
            engine::finish_signed(ctx, outcome, output);
        }
    }
    fn receipt(ctx: &mut Context<Self>, tx: Executed) -> Self::Receipt {
        let frame = ctx.hot.registers(ctx.b);
        let first = ctx.b.literal(0);
        tx.input.start.assert_equal(ctx.b, first);
        let request = Record {
            frame,
            image: tx.input.image,
            end: tx.input.end,
            settlement: tx.settlement,
        };
        ctx.call_record(id!(record), request)
    }

    fn advance(b: &mut Builder<Self>, receipt: Self::Receipt) {
        b.call_sync_record::<()>(id!(next), receipt);
    }
}

#[component(wtns_inputs=[64,64,64,59,52,1])]
pub fn system_return(b: &mut Builder<Osaka>) {
    let [packed, ok] = std::array::from_fn(|i| b.wtns_input(4 + i));
    let mut ctx = Context::receive(b);
    let tx = ctx.hot.transaction();
    let mut p = Progress::take(&mut ctx);
    let first = ctx.b.constant(24, &[START]);
    let (_, pre) = overflowing_sub(ctx.b, tx, first);
    let mut final_hash = None;
    let target = if ctx.b.branch(pre) {
        ctx.close_aux(SYSTEM_DATA);
        let two = ctx.b.constant(24, &[2]);
        let beacon = equals(ctx.b, tx, two);
        select(ctx.b, beacon, id!(history), id!(next))
    } else {
        require(ctx.b, ok);
        let (offset, len) = ctx.b.apply(split, (packed, 26));
        let range = ctx.paid_range(offset, len);
        let first = ctx.b.constant(24, &[FIRST_REQUEST]);
        let withdrawal = equals(ctx.b, tx, first);
        if ctx.b.branch(withdrawal) {
            p.request = Request::system(&mut ctx, 1, Some(range));
            id!(consolidation_requests)
        } else {
            let last = ctx.b.constant(24, &[LAST_REQUEST]);
            assert_equal(ctx.b, tx, last);
            let deposit = p.deposits.finish(&mut ctx);
            let last = Request::system(&mut ctx, 2, Some(range));
            final_hash = Some(requests::root(&mut ctx, [deposit, p.request, last]));
            body::close_history(&mut ctx, p.totals.extra.untyped());
            id!(finish)
        }
    };
    ctx.close_meta();
    TxEnvironment::close(ctx.b, tx, 0);
    // The two unchecked system calls ignore gas and output on failure.
    // Both a revert and an exceptional exit rewind the system checkpoint.
    let outcome = if ctx.b.branch(ok) {
        Outcome::Success
    } else {
        Outcome::Fault
    };
    let _ = ctx.settle(outcome);
    if let Some(hash) = final_hash {
        let args = Final {
            progress: p.pack(b),
            requests: b.typed(hash),
        };
        b.call_sync_record::<()>(target, args);
    } else {
        p.send(b, target);
    }
    b.wtns_return([]);
}

#[derive(Lanes)]
struct Final {
    progress: PackedProgress,
    requests: Bits<256>,
}

#[component(wtns_inputs=Final::widths())]
pub fn finish(b: &mut Builder<Osaka>) {
    let input: Final = b.input_lanes(0);
    let p = Progress::unpack(b, input.progress);
    engine::close_images(b);
    let [initial, state] = trie::state_roots(b);
    let transactions = List::Transactions.root(b);
    let receipts = List::Receipts.root(b);
    let commitments = Commitments {
        initial: b.typed(initial),
        state: b.typed(state),
        transactions: b.typed(transactions),
        receipts: b.typed(receipts),
        bloom: p.bloom,
        gas: p.totals.gas,
        blob_gas: p.totals.blobs.zero_extend(b),
        withdrawals: p.withdrawals_root,
        requests: input.requests,
    };
    Channel::Block.receive(b, &commitments.into_lanes());
    b.wtns_return([]);
}
