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
    helpers::{assert_equal, checked_narrow, equals, is_zero, require, zero},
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

#[derive(Clone, Copy)]
pub struct Progress {
    index: Wire,
    count: Wire,
    withdrawals: Wire,
    extra: Wire,
    gas: Wire,
    blobs: Wire,
    size: Wire,
    max: Wire,
    limit: Wire,
    header: Wire,
    deposits: Deposits,
    bloom: Wire,
    withdrawals_root: Wire,
    request: Request,
}

const PROGRESS: [usize; 6] = [232, 169, 2048, 256, 256, 256];

fn unpack<const N: usize>(
    b: &mut Builder<impl Config>,
    mut v: Wire,
    widths: [usize; N],
) -> [Wire; N] {
    std::array::from_fn(|i| {
        if i + 1 == N {
            return v.expect_width(widths[i]);
        }
        let (field, rest) = b.apply(split, (v, widths[i]));
        v = rest;
        field
    })
}

impl Progress {
    fn pack(&self, b: &mut Builder<impl Config>) -> [Wire; 6] {
        let a = join_words(
            b,
            &[
                self.index,
                self.count,
                self.withdrawals,
                self.extra,
                self.gas,
                self.blobs,
                self.size,
            ],
        );
        let c = join_words(
            b,
            &[
                self.max,
                self.limit,
                self.header,
                self.deposits.count.untyped(),
                self.deposits.tail.untyped(),
                self.request.present.untyped(),
            ],
        );
        [
            a,
            c,
            self.bloom,
            self.deposits.state.untyped(),
            self.withdrawals_root,
            self.request.raw.untyped(),
        ]
    }

    fn unpack(
        b: &mut Builder<impl Config>,
        [a, c, bloom, state, withdrawals_root, raw]: [Wire; 6],
    ) -> Self {
        let [index, count, withdrawals, extra, gas, blobs, size] =
            unpack(b, a, [32, 32, 32, 8, 64, 32, 32]);
        let [max, limit, header, num, tail, present] = unpack(b, c, [32, 64, 32, 32, 8, 1]);
        let deposits = Deposits {
            count: b.typed(num),
            tail: b.typed(tail),
            state: b.typed(state),
        };
        Self {
            index,
            count,
            withdrawals,
            extra,
            gas,
            blobs,
            size,
            max,
            limit,
            header,
            deposits,
            bloom,
            withdrawals_root,
            request: Request {
                present: b.typed(present),
                raw: b.typed(raw),
            },
        }
    }
    fn receive(b: &mut Builder<impl Config>) -> Self {
        let args = std::array::from_fn(|i| b.wtns_input(i));
        Self::unpack(b, args)
    }
    fn send(&self, b: &mut Builder<impl CallConvention>, target: Wire) {
        let args = self.pack(b);
        b.call_sync(target, &args, []);
    }

    // Store through the existing immutable environment history. This
    // avoids carrying a 2048-bit block bloom through every instruction.
    fn save(&self, b: &mut Builder<impl Config>, tx: Wire) {
        let [a, c, bloom, state, withdrawals, request] = self.pack(b);
        let large = unpack(b, bloom, [256; 8]);
        for (i, word) in [a, c, state, withdrawals, request]
            .into_iter()
            .chain(large)
            .enumerate()
        {
            let word = if word.bits() == 256 {
                word
            } else {
                b.apply(zero_ext_high, (word, 256))
            };
            publish_aux(b, tx, 2 + i as u8, word);
        }
    }
    fn take(ctx: &mut Context<impl Config>) -> Self {
        let [a, c, state, withdrawals, request] =
            std::array::from_fn(|i| ctx.close_aux(2 + i as u8));
        let large: [Wire; 8] = std::array::from_fn(|i| ctx.close_aux(7 + i as u8));
        let bloom = join_words(ctx.b, &large);
        let a = checked_narrow(ctx.b, a, PROGRESS[0]);
        let c = checked_narrow(ctx.b, c, PROGRESS[1]);
        Self::unpack(ctx.b, [a, c, bloom, state, withdrawals, request])
    }
    fn image(&self, b: &mut Builder<impl Config>) -> Wire {
        let base = b.constant(32, &[3]);
        let extra = b.apply(zero_ext_high, (self.extra, 32));
        let offset = checked_add(b, base, extra);
        checked_add(b, offset, self.index)
    }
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
    Channel::Block.send(
        b,
        &[
            parent.state.untyped(),
            child.state.untyped(),
            child.transactions.untyped(),
            child.receipts.untyped(),
            child.bloom.untyped(),
            child.used.untyped(),
            child.blob_used.untyped(),
            child.withdrawals.untyped(),
            child.requests.untyped(),
        ],
    );
    let empty = zero(b, 32);
    let p = Progress {
        index: empty,
        count,
        withdrawals,
        extra,
        gas: zero(b, 64),
        blobs: empty,
        size: empty,
        max,
        limit: child.limit.untyped(),
        header: child.bytes.untyped(),
        deposits: Deposits::new(b),
        bloom: zero(b, 2048),
        withdrawals_root: zero(b, 256),
        request: Request {
            present: b.literal(0),
            raw: b.literal(0),
        },
    };
    p.send(b, id!(beacon));
}

#[component(wtns_inputs=PROGRESS)]
pub fn next(b: &mut Builder<Osaka>) {
    let p = Progress::receive(b);
    let (_, more) = overflowing_sub(b, p.index, p.count);
    let target = select(b, more, id!(signed), id!(withdrawals));
    p.send(b, target);
    b.wtns_return([]);
}

#[component(wtns_inputs=PROGRESS)]
pub fn signed(b: &mut Builder<Osaka>) {
    let p = Progress::receive(b);
    let first = b.constant(32, &[START]);
    let tx = checked_add(b, p.index, first);
    let tx = checked_narrow(b, tx, 24);
    let image = p.image(b);
    let gas = checked_sub(b, p.limit, p.gas);
    let blob_gas = checked_sub(b, p.max, p.blobs);
    p.save(b, tx);
    engine::execute(
        b,
        tx,
        image,
        Available {
            gas: b.typed(gas),
            blob_gas: b.typed(blob_gas),
        },
    );
    b.wtns_return([]);
}

// A transaction input always starts at zero. Carry its image and length.
#[derive(Lanes)]
struct Record {
    frame: Registers,
    image: Bits<32>,
    end: Bits<32>,
    kind: Bits<8>,
    success: Bits<1>,
    gas_used: Bits<32>,
    blob_gas: Bits<32>,
}

#[component(wtns_inputs=clocked::<Record>())]
pub fn record(b: &mut Builder) {
    let (mut call, receipt) = Clocked::receive_record::<Record>(b);
    let input = rlp::Range {
        image: receipt.image,
        start: call.b.literal(0),
        end: receipt.end,
    };
    let tx = Executed {
        input,
        kind: receipt.kind.untyped(),
        success: receipt.success.untyped(),
        gas_used: receipt.gas_used.untyped(),
        blob_gas: receipt.blob_gas.untyped(),
    };
    let result = call.with_memory(receipt.frame, |ctx| {
        let mut p = Progress::take(ctx);
        let (gas, bloom) = receipt::include(ctx, tx, p.index, p.count, p.gas);
        p.gas = gas;
        p.blobs = checked_add(ctx.b, p.blobs, tx.blob_gas);
        p.bloom = receipt::union(ctx.b, p.bloom, bloom);
        p.deposits.collect(ctx);
        let size = header::transaction_size(ctx.b, tx);
        p.size = checked_add(ctx.b, p.size, size);
        p.index = checked_increment(ctx.b, p.index);
        p.pack(ctx.b)
    });
    call.reply(result);
}

#[component(wtns_inputs=PROGRESS)]
pub fn withdrawals(b: &mut Builder<Osaka>) {
    let mut p = Progress::receive(b);
    assert_equal(b, p.index, p.count);
    let image = p.image(b);
    let mut ctx = begin(b, WITHDRAWALS);
    let (root, len) = body::withdrawals(&mut ctx, image, p.withdrawals);
    p.withdrawals_root = root;
    header::check_size(ctx.b, p.header, p.size, len);
    let _ = ctx.settle(Outcome::Success);
    p.send(b, id!(withdrawal_requests));
    b.wtns_return([]);
}

const BEACON: [u64; 3] = [0xb8bb8522d0beac02, 0xd732807ef1319fb7, 0xf3df6];
const HISTORY: [u64; 3] = [0x335b175320002935, 0x27f1c53a10cb7a02, 0xf908];
const WITHDRAW: [u64; 3] = [0xd83579a64c007002, 0xef480eb55e80d19a, 0x961];
const CONSOLIDATE: [u64; 3] = [0x8b00f3a590007251, 0xc7ce488642fb579f, 0xbbdd];

#[component(wtns_inputs=PROGRESS)]
pub fn beacon(b: &mut Builder<Osaka>) {
    system(b, 2, BEACON)
}
#[component(wtns_inputs=PROGRESS)]
pub fn history(b: &mut Builder<Osaka>) {
    system(b, 3, HISTORY)
}
#[component(wtns_inputs=PROGRESS)]
pub fn withdrawal_requests(b: &mut Builder<Osaka>) {
    system(b, FIRST_REQUEST, WITHDRAW)
}
#[component(wtns_inputs=PROGRESS)]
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
    type Receipt = [Wire; 6];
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
            kind: ctx.b.typed(tx.kind),
            success: ctx.b.typed(tx.success),
            gas_used: ctx.b.typed(tx.gas_used),
            blob_gas: ctx.b.typed(tx.blob_gas),
        };
        ctx.call_clocked(id!(record), &request.into_lanes(), PROGRESS)
    }

    fn advance(b: &mut Builder<Self>, receipt: Self::Receipt) {
        b.call_sync(id!(next), &receipt, []);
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
            body::close_history(&mut ctx, p.extra);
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
        let args = p.pack(b);
        b.call_sync(target, &[&args[..], &[hash]].concat(), []);
    } else {
        p.send(b, target);
    }
    b.wtns_return([]);
}

#[component(wtns_inputs=[232,169,2048,256,256,256,256])]
pub fn finish(b: &mut Builder<Osaka>) {
    let p = Progress::receive(b);
    let requests = b.wtns_input(6);
    engine::close_images(b);
    let [initial, state] = trie::state_roots(b);
    let transactions = List::Transactions.root(b);
    let receipts = List::Receipts.root(b);
    let blobs = b.apply(zero_ext_high, (p.blobs, 64));
    Channel::Block.receive(
        b,
        &[
            initial,
            state,
            transactions,
            receipts,
            p.bloom,
            p.gas,
            blobs,
            p.withdrawals_root,
            requests,
        ],
    );
    b.wtns_return([]);
}
