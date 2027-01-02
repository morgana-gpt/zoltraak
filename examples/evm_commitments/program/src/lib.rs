//! Independently exercise indexed commitments and receipt encoding.
use evm::{
    Clock, Clocked, Context, Coordinator, Evm, FrameInfo, Frames, Outcome, Ram,
    transaction::{Buffer, buffer, receipt, rlp},
    trie::{
        self,
        ordered::{self, List},
    },
};
use rcs::dsl::build::{
    helpers::{checked_add, overflowing_sub},
    primitives::zero_ext_high,
    *,
};

pub const LOGS: [(usize, u64, u64); 5] = [(0, 0, 0), (1, 0, 1), (2, 1, 1), (3, 0, 55), (4, 1, 65)];
pub const GAS: u64 = 0x104201;

#[component(unconstr_inputs=[32,8,1])]
pub fn run(b: &mut Builder<Evm>) {
    let [count, kind, success] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let tx = b.constant(24, &[1]);
    let first = b.constant(32, &[0]);
    let one = b.constant(32, &[1]);
    let gas = b.constant(32, &[100000]);
    let frame = FrameInfo {
        account: b.literal(0x456),
        caller: b.literal(0),
        value: b.literal(0),
        read_only: b.literal(0),
    };
    let mut ctx = Context::begin(b, tx, first, gas, frame);
    let (_, more) = overflowing_sub(ctx.b, first, count);
    if ctx.b.branch(more) {
        ctx.call_clocked(id!(item), &[first, count], []);
    }
    if ctx.b.branch(success) {
        let words = ctx.b.constant(21, &[3]);
        ctx.grow_memory(words);
        for i in 0..3 {
            let pos = ctx.b.constant(21, &[i]);
            let value = ctx.b.constant(256, &[0x8055 + i; 4]);
            ctx.store(pos, value);
        }
        let topics: [_; 4] = std::array::from_fn(|i| ctx.b.constant(256, &[i as u64 + 1, 0, 0, 0]));
        for (n, off, len) in LOGS {
            let off = ctx.b.constant(26, &[off]);
            let len = ctx.b.constant(26, &[len]);
            let range = ctx.paid_range(off, len);
            ctx.emit_log(range, &topics[..n]);
        }
    }
    let gas = ctx.b.literal(GAS);
    let ty = ctx.b.typed(kind);
    let ok = ctx.b.typed(success);
    let [index, total] = [first, one].map(|v| ctx.b.typed(v));
    let bloom = receipt::receipt(&mut ctx, ty, ok, gas, index, total);
    let _ = ctx.settle(Outcome::Success);
    let inputs = List::Transactions.root(b);
    let receipts = List::Receipts.root(b);
    let tag = b.constant(64, &[0x1400]);
    let [count, kind, success] = [count, kind, success].map(|w| b.apply(zero_ext_high, (w, 64)));
    b.right(&[
        tag,
        count,
        kind,
        success,
        inputs.untyped(),
        receipts.untyped(),
        bloom.untyped(),
    ]);
}

#[component(wtns_inputs=[32,32,64,40])]
pub fn item(b: &mut Builder) {
    let [index, count] = std::array::from_fn(|i| b.wtns_input(i));
    let one = b.constant(32, &[1]);
    let image = checked_add(b, index, one);
    let mut call = Clocked::receive(b);
    let buf = Buffer::open(&mut call, image);
    let data = buf.bytes(call.b);
    let [ordinal, total] = [index, count].map(|v| call.b.typed(v));
    List::Transactions.include(&mut call, ordinal, total, data);
    buf.close(&mut call);
    let (_, again) = overflowing_sub(call.b, image, count);
    let args = [image, count];
    call.finish_loop(again, &args, (id!(done), &args), []);
}
#[component(wtns_inputs=[32,32,64,40])]
pub fn done(b: &mut Builder) {
    Clocked::receive(b).reply([]);
}

// A second fixture uses the same RLP, trie and state workers. It tests
// header pricing and withdrawals in isolation from transaction execution.
#[component(unconstr_inputs=[32])]
pub fn headers(b: &mut Builder<Evm>) {
    use evm::block::{Header, body};
    let count = b.to_wtns(b.unconstr_input(0));
    let tx = b.constant(24, &[1]);
    let blank = b.constant(32, &[0]);
    let address = b.constant(160, &[0; 3]);
    let frame = FrameInfo {
        account: b.typed(address),
        caller: b.typed(address),
        value: b.literal(0),
        read_only: b.literal(0),
    };
    let mut ctx = Context::begin(b, tx, blank, blank, frame);
    let [child, parent, withdrawals] = [1, 2, 4].map(|i| ctx.b.constant(32, &[i]));
    let child = Header::read(&mut ctx, child);
    let parent = Header::read(&mut ctx, parent);
    let (env, maximum) = child.validate(&mut ctx, &parent);
    let price = env.blob_base_fee;
    let extra = ctx.b.literal(1);
    body::open_history(&mut ctx, env, &parent, extra);
    let one = ctx.b.literal(1);
    let previous = parent
        .number
        .checked_sub(ctx.b, one)
        .zero_extend::<256>(ctx.b);
    let ancestor = ctx.block_hash(previous);
    let [image, count, empty] = [withdrawals, count, blank].map(|v| ctx.b.typed(v));
    let (root, len) = body::withdrawals(&mut ctx, image, count);
    root.assert_equal(ctx.b, child.withdrawals);
    let size = child.check_size(ctx.b, empty, len);
    body::close_history(&mut ctx, extra);
    let _ = ctx.settle(Outcome::Success);
    trie::authenticate(b, parent.state.untyped(), child.state.untyped());
    let tag = b.constant(64, &[0x1401]);
    let [size, maximum] = [size, maximum].map(|v| v.zero_extend::<64>(b).untyped());
    b.right(&[
        tag,
        parent.hash.untyped(),
        child.hash.untyped(),
        ancestor.untyped(),
        size,
        maximum,
        price.untyped(),
    ]);
}

pub fn event_data() -> [[u64; 4]; 18] {
    let mut data = std::array::from_fn(|i| [i as u64 + 1; 4]);
    for (i, n) in [
        (0, 160u64),
        (1, 256),
        (2, 320),
        (3, 384),
        (4, 512),
        (5, 48),
        (8, 32),
        (10, 8),
        (12, 96),
        (16, 8),
    ] {
        data[i] = [0, 0, 0, n.swap_bytes()];
    }
    data
}

#[component(unconstr_inputs=[1,26,26,1])]
pub fn requests(b: &mut Builder<Evm>) {
    use evm::block::requests::{self, Deposits, Request};
    let [include, n, m, bad] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let tx = b.constant(24, &[1]);
    let gas = b.constant(32, &[200000]);
    let blank = b.constant(32, &[0]);
    let deposit = b.constant(160, &requests::DEPOSIT);
    let frame = FrameInfo {
        account: b.typed(deposit),
        caller: b.literal(0),
        value: b.literal(0),
        read_only: b.literal(0),
    };
    let mut ctx = Context::begin(b, tx, blank, gas, frame);
    let size = ctx.b.constant(21, &[18]);
    ctx.grow_memory(size);
    for (i, word) in event_data().into_iter().enumerate() {
        let pos = ctx.b.constant(21, &[i as u64]);
        let mut data = ctx.b.constant(256, &word);
        if i == 10 {
            let diff = ctx.b.apply(zero_ext_high, (bad, 256));
            data = ctx.b.apply(primitives::xor, (data, diff));
        }
        ctx.store(pos, data);
    }
    let start = ctx.b.constant(26, &[0]);
    let len = ctx.b.constant(26, &[576]);
    let topic = ctx.b.constant(256, &requests::TOPIC);
    let wrong = ctx.b.constant(256, &[1, 0, 0, 0]);
    let log = ctx.paid_range(start, len);
    ctx.emit_log(log, &[wrong]);
    if ctx.b.branch(include) {
        for _ in 0..2 {
            let log = ctx.paid_range(start, len);
            ctx.emit_log(log, &[topic]);
        }
    }
    let mut deposits = Deposits::new(ctx.b);
    deposits.collect(&mut ctx);
    let first = deposits.finish(&mut ctx);
    let offset = ctx.b.constant(26, &[7]);
    let other = ctx.paid_range(offset, n);
    let second = Request::system(&mut ctx, 1, Some(other));
    let last = ctx.paid_range(offset, m);
    let third = Request::system(&mut ctx, 2, Some(last));
    let root = requests::root(&mut ctx, [first, second, third]);
    let _ = ctx.settle(Outcome::Success);
    let tag = b.constant(64, &[0x1402]);
    b.right(&[tag, root]);
}

pub struct Target;
impl Program for Target {
    type Config = Evm;
    type State = Coordinator;
    type Inputs = [u64; 3];
    fn build() -> BuiltProgram {
        component_registry!(run,item,done,headers,...ordered::ORDERED,...trie::TRIE,...receipt::RECEIPTS,
            requests,...evm::block::requests::REQUESTS,evm::precompile::digest::sha::compress,
            ...evm::block::header::HEADERS,...evm::block::body::BODY,custom::mul256,
            ...buffer::BUFFERS,...rlp::READER,...evm::RESOURCES,evm::logs::data_step,
            evm::bytes::copy::copy_done,...evm::keccak::HASHING,custom::keccak)
        .target(run::ID)
        .build(&Evm)
        .unwrap()
    }
    fn inputs() -> Self::Inputs {
        [0, 2, 1]
    }
}
