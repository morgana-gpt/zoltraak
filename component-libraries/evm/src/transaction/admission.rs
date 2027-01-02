//! Transaction costs, sender validation and assignment of the execution
//! budget. All durable writes precede the root execution checkpoint.
use super::*;
use crate::{
    BlockField, Context, Precompile,
    account::{BALANCE, CODE_HASH, NONCE, PRESENT, empty_code_hash},
};
use rcs::dsl::build::custom::mul256;

component_registry!(pub ADMISSION:[debit,warm]);

pub struct Admission {
    pub recipient: Bits<160>,
    pub price: Bits<256>,
    pub priority: Bits<256>,
    pub gas: intrinsic::Gas,
    pub blobs: Bits<32>,
    pub blob_gas: Bits<32>,
}

/// Both budgets are supplied by the block accumulator. The normal budget
/// is a u64 and decreases by actual gas used after each transaction.
pub struct Available {
    pub gas: Bits<64>,
    pub blob_gas: Bits<32>,
}

pub(crate) fn fee(
    b: &mut Builder<impl CallConvention>,
    amount: Bits<32>,
    price: Bits<256>,
) -> Bits<256> {
    let units = amount.zero_extend::<256>(b);
    let (low, high) = b.mul256(id!(mul256), units.untyped(), price.untyped());
    let clear = zero(b, 256);
    assert_equal(b, high, clear);
    b.typed(low)
}

#[derive(Clone, Copy, Lanes)]
struct Sender {
    frame: Registers,
    address: Bits<160>,
    nonce: Bits<64>,
}

#[derive(Lanes)]
struct Debit {
    sender: Sender,
    required: Bits<256>,
    amount: Bits<256>,
}

#[derive(Lanes)]
struct Warm {
    sender: Sender,
    destination: Bits<160>,
    creation: Bits<1>,
}

impl Envelope {
    /// Use the same chain parameter as the signing hash. The signature,
    /// data, fee caps and list bounds were recovered from the ROM image.
    pub fn admit(
        &self,
        ctx: &mut Context<impl CallConvention>,
        chain: Wire,
        budget: Available,
    ) -> Admission {
        let tx = &self.fields;
        let limit = tx.gas_limit.zero_extend(ctx.b);
        limit.assert_le(ctx.b, budget.gas);
        let base = ctx.block_field(BlockField::BaseFee);
        let base = ctx.b.typed(base);
        let room = tx.fee_cap.checked_sub(ctx.b, base);
        let priority = tx.tip.unsigned_min(ctx.b, room);
        let price = base.checked_add(ctx.b, priority);

        let blobs = self.open_environment(ctx, price);
        let blob_gas = blobs.shift_up(ctx.b, 17);
        blob_gas.assert_le(ctx.b, budget.blob_gas);
        let blob_base = ctx.block_field(BlockField::BlobBaseFee);
        let no_blobs = blobs.is_zero(ctx.b);
        let zero = ctx.b.literal(0);
        let blob_price = no_blobs.select(ctx.b, zero, ctx.b.typed(blob_base));
        blob_price.assert_le(ctx.b, tx.blob_fee_cap);

        // Solvency uses the signed caps and the transfer value. Debit only
        // the effective gas prices before entering the execution checkpoint.
        let charge = fee(ctx.b, tx.gas_limit, price);
        let data = fee(ctx.b, blob_gas, blob_price);
        let amount = charge.checked_add(ctx.b, data);
        let max_gas = fee(ctx.b, tx.gas_limit, tx.fee_cap);
        let max_blob = fee(ctx.b, blob_gas, tx.blob_fee_cap);
        let max_total = max_gas.checked_add(ctx.b, max_blob);
        let required = max_total.checked_add(ctx.b, tx.value);
        let sender = Sender {
            frame: ctx.hot.registers(ctx.b),
            address: tx.sender,
            nonce: tx.nonce,
        };
        ctx.call_record::<()>(
            id!(debit),
            Debit {
                sender,
                required,
                amount,
            },
        );
        let recipient = ctx.call_record(
            id!(warm),
            Warm {
                sender,
                destination: tx.destination,
                creation: tx.creation,
            },
        );
        let authorizations = self.authorize(ctx, chain);
        let gas = self.intrinsic(ctx, authorizations);
        Admission {
            recipient,
            price,
            priority,
            gas,
            blobs,
            blob_gas,
        }
    }
}

#[component(wtns_inputs=clocked::<Debit>())]
pub fn debit(b: &mut Builder) {
    let (
        mut call,
        Debit {
            sender,
            required,
            amount,
        },
    ) = Clocked::receive_record::<Debit>(b);
    call.with_memory(sender.frame, |ctx| {
        let from = ctx.account(sender.address.untyped());
        from.nonce.assert_equal(ctx.b, sender.nonce);
        required.assert_le(ctx.b, from.balance);
        let valid = authorization::eligible(ctx, from);
        require(ctx.b, valid);
        let nonce = sender.nonce.checked_increment(ctx.b);
        let balance = from.balance.checked_sub(ctx.b, amount);
        if !from.present.branch(ctx.b) {
            let present = ctx.b.literal(1);
            let hash = empty_code_hash(ctx.b);
            ctx.set_account_field(from.address, PRESENT, present);
            ctx.set_account_field(from.address, CODE_HASH, ctx.b.typed(hash));
        }
        ctx.set_account_field(from.address, NONCE, nonce);
        ctx.set_account_field(from.address, BALANCE, balance);
    });
    call.reply([]);
}

#[component(wtns_inputs=clocked::<Warm>())]
pub fn warm(b: &mut Builder) {
    let (mut call, input) = Clocked::receive_record::<Warm>(b);
    let sender = input.sender.address.untyped();
    let recipient = if input.creation.branch(call.b) {
        crate::trie::creation_address(call.b, sender, input.sender.nonce.untyped(), None)
    } else {
        input.destination.untyped()
    };
    call.with_memory(input.sender.frame, |ctx| {
        let coinbase = ctx.block_field(BlockField::Coinbase);
        let coinbase = checked_narrow(ctx.b, coinbase, 160);
        for address in [sender, recipient, coinbase] {
            ctx.touch_account(address);
        }
        for which in Precompile::ALL {
            let address = ctx.b.constant(160, &[which as u64, 0, 0]);
            ctx.touch_account(address);
        }
    });
    call.reply([recipient]);
}
