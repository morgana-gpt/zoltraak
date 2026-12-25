//! Transaction costs, sender validation and assignment of the execution
//! budget. All durable writes precede the root execution checkpoint.
use super::*;
use crate::{
    BlockField, Context, Precompile,
    account::{empty_code_hash, narrow},
    bytes::is_zero,
};
use rcs::dsl::build::custom::mul256;

component_registry!(pub ADMISSION:[debit,warm]);

pub struct Admission {
    pub recipient: Wire,
    pub price: Wire,
    pub priority: Wire,
    pub gas: intrinsic::Gas,
    pub blobs: Wire,
    pub blob_gas: Wire,
}

/// Both budgets are supplied by the block accumulator. The normal budget
/// is a u64 and decreases by actual gas used after each transaction.
pub struct Available {
    pub gas: Wire,
    pub blob_gas: Wire,
}

pub(crate) fn fee(b: &mut Builder<impl CallConvention>, amount: Wire, price: Wire) -> Wire {
    let units = b.apply(zero_ext_high, (width(amount, 32), 256));
    let (low, high) = b.mul256(id!(mul256), units, width(price, 256));
    let clear = zero(b, 256);
    equal(b, high, clear);
    low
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
        let limit = ctx.b.apply(zero_ext_high, (self.gas_limit, 64));
        at_most(ctx.b, limit, width(budget.gas, 64));
        let base = ctx.block_field(BlockField::BaseFee);
        let room = checked_sub(ctx.b, self.fee_cap, base);
        let (_, less) = overflowing_sub(ctx.b, self.tip, room);
        let priority = select(ctx.b, less, self.tip, room);
        let price = checked_add(ctx.b, base, priority);

        let blobs = self.open_environment(ctx, price);
        let blob_gas = ctx.b.apply(shift_up, (blobs, 17));
        at_most(ctx.b, blob_gas, width(budget.blob_gas, 32));
        let blob_base = ctx.block_field(BlockField::BlobBaseFee);
        let no_blobs = is_zero(ctx.b, blobs);
        let zero = zero(ctx.b, 256);
        let blob_price = select(ctx.b, no_blobs, zero, blob_base);
        at_most(ctx.b, blob_price, self.blob_fee_cap);

        let charge = fee(ctx.b, self.gas_limit, price);
        let data = fee(ctx.b, blob_gas, blob_price);
        let debit_amount = checked_add(ctx.b, charge, data);
        let max_gas = fee(ctx.b, self.gas_limit, self.fee_cap);
        let max_blob = fee(ctx.b, blob_gas, self.blob_fee_cap);
        let max_total = checked_add(ctx.b, max_gas, max_blob);
        let required = checked_add(ctx.b, max_total, self.value);
        let [_, a, c, d] = ctx.hot.pack(ctx.b);
        ctx.call_clocked(
            id!(debit),
            &[a, c, d, self.sender, self.nonce, required, debit_amount],
            [],
        );
        let [recipient] = ctx.call_clocked(
            id!(warm),
            &[
                a,
                c,
                d,
                self.sender,
                self.nonce,
                self.destination,
                self.creation,
            ],
            [160],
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

#[component(wtns_inputs=[64,64,59,160,64,256,256,64,40])]
pub fn debit(b: &mut Builder) {
    let [a, c, d, sender, nonce, required, amount] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    call.with_memory([a, c, d], |ctx| {
        let from = ctx.account(sender);
        equal(ctx.b, from.nonce, nonce);
        at_most(ctx.b, required, from.balance);
        let valid = authorization::eligible(ctx, from);
        require(ctx.b, valid);
        let nonce = bump(ctx.b, nonce);
        let balance = checked_sub(ctx.b, from.balance, amount);
        if !ctx.b.branch(from.present) {
            let present = ctx.b.constant(1, &[1]);
            let hash = empty_code_hash(ctx.b);
            ctx.update(sender, 0, present);
            ctx.update(sender, 3, hash);
        }
        ctx.update(sender, 1, nonce);
        ctx.update(sender, 2, balance);
    });
    call.reply([]);
}

#[component(wtns_inputs=[64,64,59,160,64,160,1,64,40])]
pub fn warm(b: &mut Builder) {
    let [a, c, d, sender, nonce, to, create] = std::array::from_fn(|i| b.wtns_input(i));
    let recipient = if b.branch(create) {
        crate::trie::creation_address(b, sender, nonce, None)
    } else {
        to
    };
    let mut call = Clocked::receive(b);
    call.with_memory([a, c, d], |ctx| {
        let coinbase = ctx.block_field(BlockField::Coinbase);
        let coinbase = narrow(ctx.b, coinbase, 160);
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
