//! The full canonical header is hashed from its input buffer. Return only
//! authenticated fields needed by execution or its final commitments.
use super::*;
use crate::{
    keccak::{Chunk, Keccak256},
    transaction::Executed,
};

component_registry!(pub HEADERS:[decode,...fees::FEES]);

#[derive(Clone, Copy)]
pub struct Header {
    pub hash: Wire,
    pub bytes: Wire,
    pub parent: Wire,
    pub miner: Wire,
    pub state: Wire,
    pub transactions: Wire,
    pub receipts: Wire,
    pub bloom: Wire,
    pub number: Wire,
    pub limit: Wire,
    pub used: Wire,
    pub time: Wire,
    pub random: Wire,
    pub base_fee: Wire,
    pub withdrawals: Wire,
    pub blob_used: Wire,
    pub excess: Wire,
    pub beacon: Wire,
    pub requests: Wire,
}

const FIELDS: [usize; 19] = [
    256, 32, 256, 160, 256, 256, 256, 2048, 64, 64, 64, 64, 256, 256, 256, 64, 64, 256, 256,
];

impl Header {
    /// Supply a full parent or proposed child header RLP in the ROM catalogue.
    pub fn read<'cfg, C: CallConvention + 'cfg>(
        call: &mut impl Clock<'cfg, C>,
        image: Wire,
    ) -> Self {
        let [
            hash,
            bytes,
            parent,
            miner,
            state,
            transactions,
            receipts,
            bloom,
            number,
            limit,
            used,
            time,
            random,
            base_fee,
            withdrawals,
            blob_used,
            excess,
            beacon,
            requests,
        ] = call.call_clocked(id!(decode), &[image.expect_width(32)], FIELDS);
        Self {
            hash,
            bytes,
            parent,
            miner,
            state,
            transactions,
            receipts,
            bloom,
            number,
            limit,
            used,
            time,
            random,
            base_fee,
            withdrawals,
            blob_used,
            excess,
            beacon,
            requests,
        }
    }

    /// The caller binds the parent hash and resulting block hash to its
    /// public statement. The parent is an already accepted execution block.
    pub fn validate<'cfg, C: CallConvention + 'cfg>(
        &self,
        call: &mut impl Clock<'cfg, C>,
        parent: &Self,
    ) -> (BlockEnvironment, Wire) {
        let b = call.clock().b;
        assert_equal(b, self.parent, parent.hash);
        assert_lt(b, parent.time, self.time);
        let number = checked_increment(b, parent.number);
        assert_equal(b, self.number, number);
        assert_le(b, self.used, self.limit);
        let [fee] = b.call_sync(
            id!(fees::base),
            &[parent.limit, parent.used, parent.base_fee, self.limit],
            [256],
        );
        assert_equal(b, self.base_fee, fee);
        let schedule = fees::Schedule::mainnet(b, self.time);
        assert_le(b, self.blob_used, schedule.max_gas);
        let whole = b.apply(split, (self.blob_used, 17)).0;
        let blank = zero(b, 17);
        assert_equal(b, whole, blank);
        let excess = schedule.excess(call, parent);
        assert_equal(call.clock().b, self.excess, excess);
        let blob_base_fee = schedule.blob_price(call, excess);
        let b = call.clock().b;
        let max = checked_narrow(b, schedule.max_gas, 32);
        let env = BlockEnvironment {
            coinbase: self.miner,
            timestamp: b.apply(zero_ext_high, (self.time, 256)),
            number: b.apply(zero_ext_high, (number, 256)),
            gas_limit: b.apply(zero_ext_high, (self.limit, 256)),
            chain_id: b.constant(256, &[1, 0, 0, 0]),
            prev_randao: self.random,
            base_fee: fee,
            blob_base_fee,
        };
        (env, max)
    }

    /// Calculate the EIP-7934 size from the canonical block body fields.
    /// Withdrawals include their outer list and the empty ommers list is 0xc0.
    pub fn check_size(
        &self,
        b: &mut Builder<impl CallConvention>,
        transactions: Wire,
        withdrawals: Wire,
    ) -> Wire {
        check_size(b, self.bytes, transactions, withdrawals)
    }
}

pub(crate) fn check_size(
    b: &mut Builder<impl CallConvention>,
    header: Wire,
    transactions: Wire,
    withdrawals: Wire,
) -> Wire {
    let tx = list_size(b, transactions);
    let body = checked_add(b, tx, withdrawals.expect_width(32));
    let size = checked_add(b, header, body);
    let total = checked_increment(b, size);
    let block = list_size(b, total);
    let limit = b.constant(32, &[1 << 23]);
    assert_le(b, block, limit);
    block
}

fn list_size(b: &mut Builder<impl CallConvention>, size: Wire) -> Wire {
    let prefix = rlp::length_prefix(b, size.expect_width(32), true);
    let len = prefix.size(b);
    checked_add(b, size, len)
}

/// A legacy transaction is a list item. A typed envelope is wrapped as a
/// byte string in the block body, while its trie value retains the type.
pub fn transaction_size(b: &mut Builder<impl CallConvention>, tx: Executed) -> Wire {
    let size = tx.input.len(b);
    let prefix = rlp::length_prefix(b, size, false);
    let len = prefix.size(b);
    let wrapped = checked_add(b, size, len);
    let legacy = is_zero(b, tx.kind);
    select(b, legacy, size, wrapped)
}

#[component(wtns_inputs=[32,64,40])]
pub fn decode(b: &mut Builder) {
    let image = b.wtns_input(0);
    let mut call = Clocked::receive(b);
    let buf = Buffer::open(&mut call, image);
    let mut whole = buf.bytes(call.b);
    let hash = whole.digest(&mut call);
    let bytes = whole.len(call.b);
    let mut fields = whole.list(&mut call);
    whole.finish(call.b);
    let parent = fields.fixed::<256, _>(&mut call).untyped();
    let ommers = fields.fixed::<256, _>(&mut call).untyped();
    let mut empty = Keccak256::new(call.b);
    let empty_list = Chunk::literal(call.b, 0xc0, 1);
    empty.update(call.b, empty_list);
    let digest = empty.finish_stack(call.b);
    assert_equal(call.b, ommers, digest);
    let miner = fields.fixed::<160, _>(&mut call).untyped();
    let state = fields.fixed::<256, _>(&mut call).untyped();
    let transactions = fields.fixed::<256, _>(&mut call).untyped();
    let receipts = fields.fixed::<256, _>(&mut call).untyped();
    let mut raw = fields.bytes(&mut call);
    let n = raw.len(call.b);
    let size = call.b.constant(32, &[256]);
    assert_equal(call.b, n, size);
    let step = call.b.literal(32);
    let words: [Wire; 8] = std::array::from_fn(|_| {
        let chunk = raw.window(&mut call);
        raw.start = raw.start.checked_add(call.b, step);
        chunk.low::<256>(call.b).untyped()
    });
    let bloom = join_words(call.b, &words);
    let difficulty = fields.uint::<64, _>(&mut call).untyped();
    let blank = zero(call.b, 64);
    assert_equal(call.b, difficulty, blank);
    let number = fields.uint::<64, _>(&mut call).untyped();
    let limit = fields.uint::<64, _>(&mut call).untyped();
    let used = fields.uint::<64, _>(&mut call).untyped();
    let time = fields.uint::<64, _>(&mut call).untyped();
    let extra = fields.bytes(&mut call);
    let len = extra.len(call.b);
    assert_le(call.b, len, step.untyped());
    let random = fields.fixed::<256, _>(&mut call).untyped();
    let nonce = fields.fixed::<64, _>(&mut call).untyped();
    assert_equal(call.b, nonce, blank);
    let base_fee = fields.uint::<256, _>(&mut call).untyped();
    let withdrawals = fields.fixed::<256, _>(&mut call).untyped();
    let blob_used = fields.uint::<64, _>(&mut call).untyped();
    let excess = fields.uint::<64, _>(&mut call).untyped();
    let beacon = fields.fixed::<256, _>(&mut call).untyped();
    let requests = fields.fixed::<256, _>(&mut call).untyped();
    fields.finish(call.b);
    buf.close(&mut call);
    call.reply([
        hash,
        bytes,
        parent,
        miner,
        state,
        transactions,
        receipts,
        bloom,
        number,
        limit,
        used,
        time,
        random,
        base_fee,
        withdrawals,
        blob_used,
        excess,
        beacon,
        requests,
    ]);
}
