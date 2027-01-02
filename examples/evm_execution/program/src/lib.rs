//! Execute one signed transaction with the full Osaka instruction and
//! precompile registries. Authenticate the two state roots in one trie walk.
use evm::{
    BlockEnvironment, Context, Coordinator, Evm,
    transaction::{self, Available, Executed, TransactionRunner},
    trie,
};
use rcs::dsl::build::{AffineUN as Wire, primitives::zero_ext_high, *};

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
impl TransactionRunner for Runner {
    type Receipt = [Wire; 6];
    fn receipt(ctx: &mut Context<Self>, tx: Executed) -> Self::Receipt {
        let digest = tx.input.digest(ctx).untyped();
        let [kind, ok, gas, blobs, logs] = [
            tx.settlement.kind.untyped(),
            tx.settlement.success.untyped(),
            tx.settlement.gas_used.untyped(),
            tx.settlement.blob_gas.untyped(),
            ctx.log_count(),
        ]
        .map(|x| ctx.b.apply(zero_ext_high, (x, 64)));
        [digest, kind, ok, gas, blobs, logs]
    }
    fn advance(b: &mut Builder<Self>, fields: Self::Receipt) {
        evm::transaction::engine::close_images(b);
        BlockEnvironment::close(b, &[]);
        let roots = trie::state_roots(b);
        let tag = b.constant(64, &[0x1300]);
        b.right(&[&[tag][..], &fields, &roots].concat());
    }
}

pub const COINBASE: u64 = 0x1234;
pub const LIMIT: u64 = 60_000_000;
#[component(unconstr_inputs=[64])]
pub fn run(b: &mut Builder<Runner>) {
    let chain = b.to_wtns(b.unconstr_input(0));
    let expected = b.constant(64, &[1]);
    b.assert_and(chain, chain, expected);
    let z = b.constant(256, &[0; 4]);
    BlockEnvironment {
        coinbase: b.constant(160, &[COINBASE, 0, 0]),
        timestamp: z,
        number: z,
        prev_randao: z,
        gas_limit: b.constant(256, &[LIMIT, 0, 0, 0]),
        chain_id: b.apply(zero_ext_high, (chain, 256)),
        base_fee: b.constant(256, &[2, 0, 0, 0]),
        blob_base_fee: b.constant(256, &[3, 0, 0, 0]),
    }
    .open(b, &[]);
    let tx = b.constant(24, &[1]);
    let image = b.constant(32, &[1]);
    let available = Available {
        gas: b.literal(LIMIT),
        blob_gas: b.literal(9 << 17),
    };
    transaction::engine::execute(b, tx, image, available);
}

pub struct Target;
impl Program for Target {
    type Config = Runner;
    type State = Coordinator;
    type Inputs = [u64; 1];
    fn build() -> BuiltProgram {
        component_registry!(run,...transaction::ENGINE,...trie::TRIE)
            .target(run::ID)
            .build(&Runner)
            .unwrap()
    }
    fn inputs() -> Self::Inputs {
        [1]
    }
}
