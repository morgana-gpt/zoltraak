//! Execute account, environment and log opcodes from sealed bytecode. The
//! catalogue, operand stack and gas are public test inputs. The caller
//! supplies code by digest and checks stack, gas and memory at STOP.
use evm::{
    Boundary, Catalog, Context, Coordinator, Evm, FrameInfo, Frames, HOT_WIDTHS, MemoryRange,
    OpcodeRunner, Outcome, Ram, Stack, Table,
    bytes::copy,
    code, keccak as hash,
    opcodes::{environment::ENVIRONMENT, external::ACCOUNTS, log, pop, stop},
    workers,
};
use rcs::dsl::build::{
    custom::keccak,
    helpers::{checked_add, overflowing_sub, select},
    primitives::zero_ext_high,
    *,
};

pub struct Runner;
impl Config for Runner {
    type Metadata = ();
    const WORD_BITS: usize = 64;
    const COMPONENT_ID_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
}
impl CallConvention for Runner {
    fn accept(b: &mut Builder<Self>, ids: ComponentIds<'_>, args: &[AffineUN]) -> AffineUN {
        Evm::accept(b, ids, args)
    }
    fn call_tuple(
        b: &mut Builder<Self>,
        target: AffineUN,
        args: &[AffineUN],
        results: &[AffineUN],
    ) -> Vec<AffineUN> {
        Evm::call_tuple(b, target, args, results)
    }
}
impl OpcodeRunner for Runner {
    fn exit(ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>) {
        assert!(output.is_none());
        let (regular, destruction) = match outcome {
            Outcome::Success => (
                select(ctx.b, ctx.hot().read_only(), id!(success), id!(receipt)),
                id!(destroyed),
            ),
            Outcome::Fault => (id!(fault), id!(destruction_fault)),
            Outcome::Revert => unreachable!(),
        };
        // The second fixture uses transaction 2 and has its own catalogue.
        let tx = ctx.hot().transaction();
        let (first, _) = ctx.b.apply(rcs::dsl::build::primitives::split, (tx, 1));
        let target = select(ctx.b, first, regular, destruction);
        ctx.dispatch(target)
    }
}

pub const OWNER_BALANCE: [u64; 4] = [17, 0, 0, 1 << 63];
pub const OPERAND: [u64; 4] = [0x10001, 5, 0xabcdefff_87654321, u64::MAX];
pub const WORDS: usize = 6;
pub const GUARD: u64 = 0xa5a5a5a5a5a5a5a5;

fn addresses(b: &mut Builder<Runner>) -> [AffineUN; 2] {
    [
        b.constant(160, &[0x1000, 0, 0]),
        b.constant(160, &[OPERAND[0], OPERAND[1], OPERAND[2] & 0xffffffff]),
    ]
}
fn keys(b: &mut Builder<Runner>) -> [evm::Slot; 5] {
    let [owner, other] = addresses(b);
    [(owner, 2), (other, 0), (other, 1), (other, 2), (other, 3)]
        .map(|(addr, i)| Table::Account.at(addr, b.constant(256, &[i, 0, 0, 0])))
}

// Fixed header and transaction data make each scalar distinct. Only the
// first and last permitted ancestors are opened in this program.
fn environment(b: &mut Builder<Runner>, tx: AffineUN) {
    let coinbase = b.constant(160, &[11, 12, 13]);
    let origin = b.constant(160, &[1, 2, 3]);
    let [coinbase, origin] = [coinbase, origin].map(|v| b.typed(v));
    let number = b.literal(300);
    let mut field = |v| {
        let word = b.constant(256, &[v, 0, 0, 1 << 63]);
        b.typed(word)
    };
    let block = evm::BlockEnvironment {
        coinbase,
        timestamp: field(0x42),
        number,
        prev_randao: field(0x44),
        gas_limit: field(0x45),
        chain_id: field(0x46),
        base_fee: field(0x48),
        blob_base_fee: field(0x4a),
    };
    let transaction = evm::TxEnvironment {
        origin,
        gas_price: field(0x3a),
    };
    let parents = [(0, field(299)), (255, field(44))];
    let blobs = [field(1000), field(1001)];
    block.open(b, &parents);
    transaction.open(b, b.typed(tx), &blobs);
}

// A fixed, fully observed RAM prefix makes short and unaligned writes
// visible. Gas is the balance immediately before instruction dispatch.
#[component(unconstr_inputs=[256,32,1,1,64,256,256,256,256,256,1])]
pub fn run(b: &mut Builder<Runner>) {
    let [
        program,
        gas,
        warm,
        present,
        nonce,
        balance,
        digest,
        dst,
        src,
        len,
        mutable,
    ] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let tag = b.constant(64, &[0x1000]);
    let [g, w, p] = [gas, warm, present].map(|v| b.apply(zero_ext_high, (v, 64)));
    let mode = b.apply(zero_ext_high, (mutable, 64));
    b.right(&[
        tag, program, g, w, p, nonce, balance, digest, dst, src, len, mode,
    ]);
    let [owner, other] = addresses(b);
    let own = b.constant(256, &OWNER_BALANCE);
    let zero = b.constant(256, &[0; 4]);
    let [exists, sequence] = [present, nonce].map(|x| b.apply(zero_ext_high, (x, 256)));
    for field in [sequence, balance, digest] {
        let canonical = select(b, present, field, zero);
        b.assert_and(field, field, canonical);
    }
    let mut catalog = Catalog::default();
    for (key, word) in keys(b)
        .into_iter()
        .zip([own, exists, sequence, balance, digest])
    {
        catalog.open(b, key, word);
    }
    let info = FrameInfo {
        account: b.typed(owner),
        caller: b.typed(other),
        value: b.typed(zero),
        read_only: b.typed::<1>(mutable).not(b),
    };
    let tx = b.constant(24, &[1]);
    environment(b, tx);
    let first = b.constant(32, &[1]);
    let seed = select(b, warm, other, owner);
    let setup = b.constant(32, &[3 * WORDS as u64]);
    let budget = checked_add(b, gas, setup);
    let mut ctx = Context::begin(b, tx, first, budget, info);
    ctx.touch_account(seed);
    let executable = ctx.load_advised_code(program);
    ctx.b.assert_and(first, first, executable.id);
    let size = ctx.b.constant(21, &[WORDS as u64]);
    ctx.grow_memory(size);
    let guard = ctx.b.constant(256, &[GUARD; 4]);
    for i in 0..WORDS {
        let index = ctx.b.constant(21, &[i as u64]);
        let limbs: [u64; 4] = std::array::from_fn(|j| {
            u64::from_le_bytes(std::array::from_fn(|k| (32 * i + 8 * j + k) as u8))
        });
        let data = ctx.b.constant(256, &limbs);
        let word = select(ctx.b, mutable, data, guard);
        ctx.store(index, word);
    }
    let address = ctx.b.constant(256, &OPERAND);
    if ctx.b.branch(mutable) {
        ctx.push(address);
        for i in (0..4).rev() {
            let topic = ctx.b.constant(256, &[10 + i, 11 + i, 12 + i, 13 + i]);
            ctx.push(topic);
        }
        ctx.push(len);
        ctx.push(dst);
    } else {
        for x in [address, len, src, dst, address] {
            ctx.push(x);
        }
    }
    let pc = ctx.b.constant(32, &[0]);
    Runner::next_at(ctx, pc);
}

fn close(b: &mut Builder<Runner>) {
    let tx = b.constant(24, &[1]);
    evm::TxEnvironment::close(b, b.typed(tx), 2);
    evm::BlockEnvironment::close(b, &[0, 255]);
    for k in keys(b) {
        b.close_slot(k);
    }
    code::close_images(b);
    b.wtns_return([]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn receipt(b: &mut Builder<Runner>) {
    let mut ctx = Context::receive(b);
    // This fixture expects one event of at most 96 bytes. The opcode
    // itself has only the EVM gas and memory bounds.
    let count = ctx.log_count();
    let one = ctx.b.constant(32, &[1]);
    ctx.b.assert_and(count, count, one);
    let first = ctx.b.constant(32, &[0]);
    let (emitter, topics, bytes) = {
        let log = ctx.log_at(first);
        (log.emitter(), log.topic_count(), log.byte_len())
    };
    let tag = ctx.b.constant(64, &[0x1003]);
    let address = ctx.b.apply(zero_ext_high, (emitter, 192));
    let [n, len] = [topics, bytes].map(|v| ctx.b.apply(zero_ext_high, (v, 64)));
    ctx.b.right(&[tag, address, n, len]);
    for i in 0..4 {
        let index = ctx.b.constant(3, &[i]);
        let (_, inside) = overflowing_sub(ctx.b, index, topics);
        if !ctx.b.branch(inside) {
            break;
        }
        let pos = ctx.b.constant(32, &[i]);
        let topic = ctx.log_at(first).topic(pos);
        let tag = ctx.b.constant(64, &[0x1010 + i]);
        ctx.b.right(&[tag, topic]);
    }
    ctx.dispatch(id!(payload));
    b.wtns_return([]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn payload(b: &mut Builder<Runner>) {
    let mut ctx = Context::receive(b);
    let first = ctx.b.constant(32, &[0]);
    let len = ctx.log_at(first).byte_len();
    let limit = ctx.b.constant(26, &[96]);
    let (_, overflow) = overflowing_sub(ctx.b, limit, len);
    let clear = ctx.b.constant(1, &[0]);
    ctx.b.assert_and(overflow, overflow, clear);
    for i in 0..3 {
        let offset = ctx.b.constant(26, &[32 * i]);
        let (_, inside) = overflowing_sub(ctx.b, offset, len);
        if !ctx.b.branch(inside) {
            break;
        }
        let pos = ctx.b.constant(32, &[i]);
        let data = ctx.log_at(first).data_word(pos);
        let tag = ctx.b.constant(64, &[0x1020 + i]);
        ctx.b.right(&[tag, data]);
    }
    ctx.dispatch(id!(success));
    b.wtns_return([]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn success(b: &mut Builder<Runner>) {
    let mut ctx = Context::receive(b);
    let height = ctx.hot().height();
    let extent = ctx.hot().memory_words();
    let top = ctx.pop();
    let ram: [_; WORDS] = std::array::from_fn(|i| {
        let index = ctx.b.constant(21, &[i as u64]);
        ctx.load(index)
    });
    let gas = ctx.settle(Outcome::Success);
    let tag = b.constant(64, &[0x1001]);
    let [g, h, n] = [gas, height, extent].map(|x| b.apply(zero_ext_high, (x, 64)));
    b.right(&[&[tag, g, h, n, top][..], &ram].concat());
    close(b);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn fault(b: &mut Builder<Runner>) {
    let ctx = Context::receive(b);
    let gas = ctx.settle(Outcome::Fault);
    let tag = b.constant(64, &[0x1002]);
    b.right(&[tag, gas]);
    close(b);
}

// The grandchild's log survives its own successful return. A reverting
// parent must still erase it, and a sibling can reuse both ordinal and RAM.
#[component(unconstr_inputs=[1])]
pub fn nested_logs(b: &mut Builder<Runner>) {
    let revert = b.to_wtns(b.unconstr_input(0));
    let tx = b.constant(24, &[1]);
    let code = b.constant(32, &[1]);
    let gas = b.constant(32, &[5000]);
    let child_gas = b.constant(32, &[2000]);
    let call_gas = b.constant(32, &[1000]);
    let root = b.constant(160, &[10, 0, 0]);
    let child = b.constant(160, &[11, 0, 0]);
    let sibling = b.constant(160, &[12, 0, 0]);
    let zero = b.constant(256, &[0; 4]);
    let first = b.constant(32, &[0]);
    let word = b.constant(21, &[0]);
    let size = b.constant(21, &[1]);
    let base = b.constant(26, &[0]);
    let len = b.constant(26, &[2]);
    let info = FrameInfo {
        account: b.typed(root),
        caller: b.typed(root),
        value: b.typed(zero),
        read_only: b.literal(0),
    };
    let mut ctx = Context::begin(b, tx, code, gas, info);
    ctx.enter(code, child_gas, info);
    ctx.enter(
        code,
        call_gas,
        FrameInfo {
            account: ctx.b.typed(child),
            ..info
        },
    );
    let old = ctx.b.constant(256, &[0xaabb, 0, 0, 0]);
    ctx.grow_memory(size);
    ctx.store(word, old);
    let range = ctx.paid_range(base, len);
    ctx.emit_log(range, &[old]);
    ctx.leave(Outcome::Success);
    if ctx.b.branch(revert) {
        ctx.leave(Outcome::Revert);
    } else {
        ctx.leave(Outcome::Success);
    }
    ctx.enter(
        code,
        child_gas,
        FrameInfo {
            account: ctx.b.typed(sibling),
            ..info
        },
    );
    let new = ctx.b.constant(256, &[0xccdd, 0, 0, 0]);
    ctx.grow_memory(size);
    ctx.store(word, new);
    let range = ctx.paid_range(base, len);
    ctx.emit_log(range, &[new]);
    ctx.store(word, zero);
    ctx.leave(Outcome::Success);
    let count = ctx.log_count();
    let mut log = ctx.log_at(first);
    let emitter = log.emitter();
    let topic = log.topic(first);
    let data = log.data_word(first);
    ctx.settle(Outcome::Success);
    let tag = b.constant(64, &[0x1040]);
    let [flag, n] = [revert, count].map(|v| b.apply(zero_ext_high, (v, 64)));
    let source = b.apply(zero_ext_high, (emitter, 192));
    b.right(&[tag, flag, n, source, topic, data]);
}

component_registry!(pub COMPONENTS: [
    ...ACCOUNTS, ...ENVIRONMENT, stop = 0, pop = 0x50, run = 256, success = 257, fault = 258,
    workers::restore_slot = 259, workers::release_slot = 260,
    workers::close_scratch = 261, workers::close_transient = 262,
    copy::image_step = 263, copy::copy_done = 264, keccak = 265,
    hash::buffer = 266, hash::absorb = 267,
    code::advice_step = 268, code::seal = 269,
    code::history::close_step = 270, code::history::closed = 271,
    log = 0xa0..=0xa4, evm::logs::data_step = 272,
    hash::read_one = 273, hash::read_two = 274, receipt = 275, payload = 276,
    nested_logs = 277,
    workers::release_fresh = 278, workers::release_deletion = 279,
    evm::opcodes::external::selfdestruct = 0xff, evm::opcodes::invalid = 0xfe,
    destruction = 280, destroyed = 281, destruction_fault = 282, code::resolve = 283,
]);

/// The default WG1 invocation executes an empty image (implicit STOP).
pub struct State(pub Coordinator);
impl Default for State {
    fn default() -> Self {
        let mut state = Coordinator::default();
        state.supply_code(evm::account::EMPTY_CODE_HASH, Vec::new());
        Self(state)
    }
}
impl evm::EvmState for State {
    fn evm(&mut self) -> &mut Coordinator {
        &mut self.0
    }
}

pub struct Target;
impl Program for Target {
    type Config = Runner;
    type State = State;
    type Inputs = [u64; 29];
    fn build() -> BuiltProgram {
        COMPONENTS.target(run::ID).build(&Runner).unwrap()
    }
    fn inputs() -> Self::Inputs {
        let mut inputs = [0; 29];
        inputs[..4].copy_from_slice(&evm::account::EMPTY_CODE_HASH);
        inputs
    }
}

fn destruction_slots(b: &mut Builder<Runner>) -> [evm::Slot; 9] {
    let [owner, other] = addresses(b);
    std::array::from_fn(|i| {
        let (account, field) = if i < 5 { (owner, i) } else { (other, i - 5) };
        Table::Account.at(account, b.constant(256, &[field as u64, 0, 0, 0]))
    })
}

// A public snapshot at instruction entry. Actual creation, rollback and
// redeployment are exercised independently by the controller program.
#[component(unconstr_inputs=[256,32,1,1,1,1,1,256])]
pub fn destruction(b: &mut Builder<Runner>) {
    let [program, gas, readonly, created, alias, warm, live, balance] =
        std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let tag = b.constant(64, &[0x1050]);
    let [g, ro, new, same, hit, exists] =
        [gas, readonly, created, alias, warm, live].map(|v| b.apply(zero_ext_high, (v, 64)));
    b.right(&[tag, program, g, ro, new, same, hit, exists, balance]);
    let [owner, other] = addresses(b);
    let one = b.constant(256, &[1, 0, 0, 0]);
    let zero = b.constant(256, &[0; 4]);
    let two = b.constant(256, &[2, 0, 0, 0]);
    let present = select(b, live, one, zero);
    let marker = select(b, created, two, zero);
    let empty = evm::account::empty_code_hash(b);
    let other_hash = select(b, live, empty, zero);
    let mut catalog = Catalog::default();
    for (slot, word) in destruction_slots(b).into_iter().zip([
        one, one, balance, program, marker, present, zero, present, other_hash,
    ]) {
        catalog.open(b, slot, word);
    }
    let info = FrameInfo {
        account: b.typed(owner),
        caller: b.typed(other),
        value: b.typed(zero),
        read_only: b.typed(readonly),
    };
    let tx = b.constant(24, &[2]);
    let first = b.constant(32, &[1]);
    let address = b.constant(256, &OPERAND);
    let self_word = b.apply(zero_ext_high, (owner, 256));
    let beneficiary = select(b, alias, self_word, address);
    let target = select(b, alias, owner, other);
    let initial = b.constant(160, &[0; 3]);
    let seed = select(b, warm, target, initial);
    let mut ctx = Context::begin(b, tx, first, gas, info);
    ctx.touch_account(seed);
    let image = ctx.load_advised_code(program);
    ctx.b.assert_and(first, first, image.id);
    ctx.push(beneficiary);
    let pc = ctx.b.constant(32, &[0]);
    Runner::next_at(ctx, pc);
}

fn settle_destruction(b: &mut Builder<Runner>, outcome: Outcome) {
    let gas = Context::receive(b).settle(outcome);
    let tag = b.constant(
        64,
        &[if outcome == Outcome::Success {
            0x1051
        } else {
            0x1052
        }],
    );
    let gas = b.apply(zero_ext_high, (gas, 64));
    let after = destruction_slots(b).map(|slot| b.close_slot(slot));
    b.right(&[&[tag, gas][..], &after].concat());
    code::close_images(b);
    b.wtns_return([]);
}
#[component(wtns_inputs=HOT_WIDTHS)]
pub fn destroyed(b: &mut Builder<Runner>) {
    settle_destruction(b, Outcome::Success)
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn destruction_fault(b: &mut Builder<Runner>) {
    settle_destruction(b, Outcome::Fault)
}
