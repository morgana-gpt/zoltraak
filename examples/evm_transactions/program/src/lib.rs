//! # Signed transaction admission
//!
//! This example uses the same ROM, account history and signature checks as the
//! execution components. It covers legacy transactions (including unprotected
//! signatures) and EIP-2718 types 1 through 4. The chain ID is public. The fixture
//! provides a sender account, fixed block fees and remaining gas budgets.
//!
//! The public output binds the original transaction and signing hashes, decoded
//! fields, sender, calldata digest, gas budget, first blob hash, authorization
//! refund and sender account after admission. The example ends before the first
//! instruction. A block runner must additionally bind each input to the transaction
//! trie and authenticate account histories against the parent and child state roots.
//!
//! From the repository root, generate the witnesses and run the fixture.
//!
//! ```sh
//! cargo xtask codegen evm_transactions
//! cargo test --locked --manifest-path examples/evm_transactions/Cargo.toml --test envelopes
//! ```
//!
//! To exercise the proof and verification checks on a machine with the RS64 GFNI
//! backend, append `--release --features proof` to the test command. The proof
//! test also changes individual public fields and requires rejection.

use evm::{
    BlockEnvironment, Boundary, Catalog, Context, Coordinator, Evm, FrameInfo, Frames, Outcome,
    Table, precompile,
    transaction::{self, Available, Buffer, Envelope},
};
use rcs::dsl::build::{primitives::zero_ext_high, *};

#[component(unconstr_inputs=[64])]
pub fn run(b: &mut Builder<Evm>) {
    let chain = b.to_wtns(b.unconstr_input(0));
    let tx = b.constant(24, &[1]);
    let image = b.constant(32, &[1]);
    let blank = b.constant(32, &[0]);
    let address = b.constant(160, &[0; 3]);
    let frame = FrameInfo {
        account: b.typed(address),
        caller: b.typed(address),
        value: b.literal(0),
        read_only: b.literal(0),
    };
    let mut ctx = Context::begin(b, tx, blank, blank, frame);
    let input = Buffer::open(&mut ctx, image);
    let raw = input.bytes(ctx.b);
    let digest = raw.digest(&mut ctx);
    let envelope = Envelope::read(&mut ctx, &input, chain);
    let data = envelope.data().digest(&mut ctx);
    let (z, keys, available) = {
        let b = &mut *ctx.b;
        let z = b.constant(256, &[0; 4]);
        let base_fee = b.constant(256, &[2, 0, 0, 0]);
        let blob_base_fee = b.constant(256, &[3, 0, 0, 0]);
        let chain_id = b.apply(zero_ext_high, (chain, 256));
        let gas_limit = b.constant(256, &[60_000_000, 0, 0, 0]);
        BlockEnvironment {
            coinbase: address,
            timestamp: z,
            number: z,
            prev_randao: z,
            gas_limit,
            chain_id,
            base_fee,
            blob_base_fee,
        }
        .open(b, &[]);
        let keys = [0, 1, 2, 3].map(|i| {
            Table::Account.at(
                envelope.fields.sender.untyped(),
                b.constant(256, &[i, 0, 0, 0]),
            )
        });
        let mut catalog = Catalog::default();
        for (key, word) in keys.into_iter().zip([
            [1, 0, 0, 0],
            [5, 0, 0, 0],
            [1_000_000_000, 0, 0, 0],
            evm::account::EMPTY_CODE_HASH,
        ]) {
            let value = b.constant(256, &word);
            catalog.open(b, key, value);
        }
        let available = Available {
            gas: b.literal(60_000_000),
            blob_gas: b.literal(9 << 17),
        };
        (z, keys, available)
    };
    let admitted = envelope.admit(&mut ctx, chain, available);
    let hash = ctx.blob_hash(z);
    let credit = ctx.refund_counter();
    transaction::blobs::close_environment(&mut ctx, admitted.blobs);
    input.close(&mut ctx);
    let _ = ctx.settle(Outcome::Success);
    let final_state = keys.map(|key| b.close_slot(key));
    BlockEnvironment::close(b, &[]);
    evm::code::close_images(b);
    let tag = b.constant(64, &[0x1200]);
    let fields = envelope.fields;
    let kind = fields.kind.zero_extend::<64>(b).untyped();
    let gas = fields.gas_limit.zero_extend::<64>(b).untyped();
    let creation = fields.creation.zero_extend::<64>(b).untyped();
    let sender = fields.sender.zero_extend::<256>(b).untyped();
    let to = fields.destination.zero_extend::<256>(b).untyped();
    let [regular, floor, execution, blob_gas] = [
        admitted.gas.regular.untyped(),
        admitted.gas.floor.untyped(),
        admitted.gas.execution.untyped(),
        admitted.blob_gas.untyped(),
    ]
    .map(|v| b.apply(zero_ext_high, (v, 64)));
    b.right(&[
        tag,
        chain,
        digest.untyped(),
        fields.signing_hash.untyped(),
        sender,
        kind,
        fields.nonce.untyped(),
        gas,
        fields.tip.untyped(),
        fields.fee_cap.untyped(),
        creation,
        to,
        fields.value.untyped(),
        data.untyped(),
        fields.blob_fee_cap.untyped(),
        regular,
        floor,
        execution,
        blob_gas,
        hash,
        admitted.price.untyped(),
        admitted.priority.untyped(),
        credit,
        final_state[0],
        final_state[1],
        final_state[2],
        final_state[3],
    ]);
}

pub struct Target;
impl Program for Target {
    type Config = Evm;
    type State = Coordinator;
    type Inputs = [u64; 1];
    fn build() -> BuiltProgram {
        component_registry!(run,...transaction::TRANSACTIONS,...precompile::curve::CURVES,
            precompile::signature::recover,...evm::keccak::HASHING,...evm::RESOURCES,
            ...evm::code::IMAGES,custom::keccak,custom::mul256)
        .target(run::ID)
        .build(&Evm)
        .unwrap()
    }
    fn inputs() -> Self::Inputs {
        [1]
    }
}
