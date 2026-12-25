//! Execute account and environment opcodes from sealed bytecode in a static frame. The
//! catalogue, operand stack and gas are public test inputs. The caller
//! supplies code by digest and checks stack, gas and memory at STOP.
use evm::{
    Boundary, Catalog, Context, Coordinator, Evm, FrameInfo, Frames, HOT_WIDTHS, MemoryRange,
    OpcodeRunner, Outcome, Precompile, Ram, Stack, Table,
    bytes::copy,
    code, keccak as hash,
    opcodes::{environment::ENVIRONMENT, external::ACCOUNTS, pop, stop},
    workers,
};
use rcs::dsl::build::{
    custom::keccak,
    helpers::{checked_add, select},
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
    fn precompile_id(_: &mut Builder<Self>, _: Precompile) -> AffineUN {
        unreachable!("this registry has no message calls")
    }
    fn exit(ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>) {
        assert!(output.is_none());
        match outcome {
            Outcome::Success => ctx.dispatch(id!(success)),
            Outcome::Fault => ctx.dispatch(id!(fault)),
            Outcome::Revert => unreachable!(),
        }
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
    let number = b.constant(256, &[300, 0, 0, 0]);
    let mut field = |v| b.constant(256, &[v, 0, 0, 1 << 63]);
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
    transaction.open(b, tx, &blobs);
}

// A fixed, fully observed RAM prefix makes short and unaligned writes
// visible. Gas is the balance immediately before instruction dispatch.
#[component(unconstr_inputs=[256,32,1,1,64,256,256,256,256,256])]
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
    ] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let tag = b.constant(64, &[0x1000]);
    let [g, w, p] = [gas, warm, present].map(|v| b.apply(zero_ext_high, (v, 64)));
    b.right(&[tag, program, g, w, p, nonce, balance, digest, dst, src, len]);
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
        account: owner,
        caller: other,
        value: zero,
        read_only: b.constant(1, &[1]),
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
        ctx.store(index, guard);
    }
    let address = ctx.b.constant(256, &OPERAND);
    for x in [address, len, src, dst, address] {
        ctx.push(x);
    }
    let pc = ctx.b.constant(32, &[0]);
    Runner::next_at(ctx, pc);
}

fn close(b: &mut Builder<Runner>) {
    let tx = b.constant(24, &[1]);
    evm::TxEnvironment::close(b, tx, 2);
    evm::BlockEnvironment::close(b, &[0, 255]);
    for k in keys(b) {
        b.close_slot(k);
    }
    code::close_images(b);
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

component_registry!(pub COMPONENTS: [
    ...ACCOUNTS, ...ENVIRONMENT, stop = 0, pop = 0x50, run = 256, success = 257, fault = 258,
    workers::restore_slot = 259, workers::release_slot = 260,
    workers::close_scratch = 261, workers::close_transient = 262,
    copy::image_step = 263, copy::copy_done = 264, keccak = 265,
    hash::buffer = 266, hash::absorb = 267,
    code::advice_step = 268, code::seal = 269,
    code::history::close_step = 270, code::history::closed = 271,
]);

/// The default WG1 invocation executes an empty image (implicit STOP).
pub struct State(pub Coordinator);
impl Default for State {
    fn default() -> Self {
        let mut state = Coordinator::default();
        state.supply_code(Vec::new());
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
    type Inputs = [u64; 28];
    fn build() -> BuiltProgram {
        COMPONENTS.target(run::ID).build(&Runner).unwrap()
    }
    fn inputs() -> Self::Inputs {
        let mut inputs = [0; 28];
        inputs[..4].copy_from_slice(&evm::account::EMPTY_CODE_HASH);
        inputs
    }
}
