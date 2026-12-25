//! Exercise precompiles in a child with real parent RAM and a short return
//! window. The public statement includes the entire input and output buffers.
use evm::{
    Context, Coordinator, Evm, FrameInfo, Frames, HOT_WIDTHS, MemoryRange, OpcodeRunner, Outcome,
    Precompile, Ram, Stack, precompile,
};
use rcs::dsl::build::{
    AffineUN as Wire,
    helpers::{checked_add, select},
    primitives::zero_ext_high,
    *,
};

pub struct Runner;

impl Config for Runner {
    type Metadata = ();
    const WORD_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
    const COMPONENT_ID_BITS: usize = 64;
}

impl CallConvention for Runner {
    fn accept(b: &mut Builder<Self>, ids: ComponentIds<'_>, args: &[Wire]) -> Wire {
        Evm::accept(b, ids, args)
    }
    fn call_tuple(b: &mut Builder<Self>, id: Wire, args: &[Wire], results: &[Wire]) -> Vec<Wire> {
        Evm::call_tuple(b, id, args, results)
    }
}

impl OpcodeRunner for Runner {
    fn precompile_id(_: &mut Builder<Self>, _: Precompile) -> Wire {
        unreachable!("the fixture calls a constrained subset directly")
    }
    fn exit(mut ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>) {
        ctx.leave_call(outcome, output);
        ctx.dispatch(id!(returned));
    }
}

pub const WORDS: usize = 20;
pub const START: usize = 5;
pub const OFFSET: usize = 11;
pub const GUARD: u64 = 0xabab_abab_abab_abab;

fn target(b: &mut Builder<Runner>, address: Wire) -> Wire {
    let choices = [
        (Precompile::Identity, id!(precompile::identity)),
        (Precompile::ModExp, id!(precompile::modexp::modexp)),
        (Precompile::BlsG1Add, id!(precompile::bls::g1add)),
        (Precompile::BlsG2Add, id!(precompile::bls::g2add)),
        (Precompile::BlsG1Msm, id!(precompile::bls::g1msm)),
        (Precompile::BlsG2Msm, id!(precompile::bls::g2msm)),
        (Precompile::BlsMapFpToG1, id!(precompile::bls::map::map_fp)),
        (
            Precompile::BlsMapFp2ToG2,
            id!(precompile::bls::map::map_fp2),
        ),
        (Precompile::Sha256, id!(precompile::digest::sha256)),
        (Precompile::Ripemd160, id!(precompile::digest::ripemd160)),
        (Precompile::Blake2F, id!(precompile::blake2::blake2f)),
        (Precompile::Bn254Add, id!(precompile::bn254::ecadd)),
        (Precompile::Bn254Mul, id!(precompile::bn254::ecmul)),
        (Precompile::EcRecover, id!(precompile::signature::ecrecover)),
        (
            Precompile::P256Verify,
            id!(precompile::signature::p256verify),
        ),
    ];
    let mut valid = b.constant(1, &[0]);
    let mut target = b.constant(64, &[0]);
    for (which, destination) in choices {
        let required = b.constant(16, &[which as u64]);
        let delta = b.apply(primitives::xor, (address, required));
        let one = b.constant(16, &[1]);
        let matched = helpers::overflowing_sub(b, delta, one).1;
        target = select(b, matched, destination, target);
        valid = b.apply(primitives::xor, (valid, matched));
    }
    let one = b.constant(1, &[1]);
    b.assert_and(valid, valid, one);
    target
}

const INPUT_WIDTHS: [usize; WORDS + 4] = {
    let mut widths = [256; WORDS + 4];
    widths[0] = 16;
    widths[1] = 32;
    widths[2] = 26;
    widths[3] = 26;
    widths
};

#[component(unconstr_inputs = INPUT_WIDTHS)]
pub fn run(b: &mut Builder<Runner>) {
    let [address, gas, n, window] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let input: [Wire; WORDS] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(4 + i)));
    let id = target(b, address);
    let tag = b.constant(64, &[0x1100]);
    let args = [address, gas, n, window].map(|x| b.apply(zero_ext_high, (x, 64)));
    b.right(&[&[tag][..], &args, &input].concat());
    let parent = FrameInfo {
        account: b.constant(160, &[0x1234, 0, 0]),
        caller: b.constant(160, &[0x5678, 0, 0]),
        value: b.constant(256, &[0; 4]),
        read_only: b.constant(1, &[0]),
    };
    let child = FrameInfo {
        account: b.apply(zero_ext_high, (address, 160)),
        caller: parent.account,
        read_only: b.constant(1, &[1]),
        ..parent
    };
    let tx = b.constant(24, &[1]);
    let code = b.constant(32, &[1]);
    let words = 2 * WORDS as u64;
    let cost = b.constant(32, &[3 * words + words * words / 512]);
    let budget = checked_add(b, cost, gas);
    let mut ctx = Context::begin(b, tx, code, budget, parent);
    let size = ctx.b.constant(21, &[2 * WORDS as u64]);
    ctx.grow_memory(size);
    let guard = ctx.b.constant(256, &[GUARD; 4]);
    for (i, word) in input.into_iter().chain([guard; WORDS]).enumerate() {
        let index = ctx.b.constant(21, &[i as u64]);
        ctx.store(index, word);
    }
    let src = ctx.b.constant(26, &[START as u64]);
    let dst = ctx.b.constant(26, &[(32 * WORDS + OFFSET) as u64]);
    let input = ctx.paid_range(src, n);
    let output = ctx.paid_range(dst, window);
    let blank = ctx.b.constant(32, &[0]);
    ctx.enter_call(blank, gas, child, input, output);
    ctx.dispatch(id);
}

#[component(wtns_inputs = HOT_WIDTHS)]
pub fn returned(b: &mut Builder<Runner>) {
    let mut ctx = Context::receive(b);
    let flag = ctx.pop();
    let len = ctx.returndata().byte_len();
    let memory: [Wire; WORDS] = std::array::from_fn(|i| {
        let index = ctx.b.constant(21, &[(WORDS + i) as u64]);
        ctx.load(index)
    });
    let gas = ctx.settle(Outcome::Success);
    let gas = b.apply(zero_ext_high, (gas, 64));
    let tag = b.constant(64, &[0x1101]);
    b.right(&[&[tag, gas, flag, len][..], &memory].concat());
    b.wtns_return([]);
}

pub struct Target;
impl Program for Target {
    type Config = Runner;
    type State = Coordinator;
    type Inputs = [u64; 4 + WORDS * 4];
    fn build() -> BuiltProgram {
        component_registry!(run, returned, precompile::identity, precompile::input_block,
            ...precompile::modexp::MODEXP,
            ...precompile::bls::BLS,
            ...precompile::digest::DIGESTS, ...precompile::blake2::BLAKE2,
            ...precompile::curve::CURVES, precompile::bn254::ecadd, precompile::bn254::ecmul,
            ...precompile::signature::SIGNATURES, custom::keccak, custom::mul256, ...evm::keccak::HASHING,
            ...evm::RESOURCES, ...evm::COPIES)
        .target(run::ID)
        .build(&Runner)
        .unwrap()
    }
    fn inputs() -> Self::Inputs {
        let mut input = [0; 4 + WORDS * 4];
        input[0] = Precompile::Identity as u64;
        input[1] = 15;
        input
    }
}
