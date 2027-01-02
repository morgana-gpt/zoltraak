//! The full canonical header is hashed from its input buffer. Return only
//! authenticated fields needed by execution or its final commitments.
use super::*;
use crate::{
    keccak::{Chunk, Keccak256},
    transaction::Executed,
};

component_registry!(pub HEADERS:[decode,...fees::FEES]);

#[derive(Clone, Copy, Lanes)]
pub struct Header {
    pub hash: Bits<256>,
    pub bytes: Bits<32>,
    pub parent: Bits<256>,
    pub miner: Bits<160>,
    pub state: Bits<256>,
    pub transactions: Bits<256>,
    pub receipts: Bits<256>,
    pub bloom: Bits<2048>,
    pub number: Bits<64>,
    pub limit: Bits<64>,
    pub used: Bits<64>,
    pub time: Bits<64>,
    pub random: Bits<256>,
    pub base_fee: Bits<256>,
    pub withdrawals: Bits<256>,
    pub blob_used: Bits<64>,
    pub excess: Bits<64>,
    pub beacon: Bits<256>,
    pub requests: Bits<256>,
}

impl Header {
    /// Supply a full parent or proposed child header RLP in the ROM catalogue.
    pub fn read<'cfg, C: CallConvention + 'cfg>(
        call: &mut impl Clock<'cfg, C>,
        image: Wire,
    ) -> Self {
        let image = call.clock().b.typed::<32>(image);
        call.call_record(id!(decode), image)
    }

    /// The caller binds the parent hash and resulting block hash to its
    /// public statement. The parent is an already accepted execution block.
    pub fn validate<'cfg, C: CallConvention + 'cfg>(
        &self,
        call: &mut impl Clock<'cfg, C>,
        parent: &Self,
    ) -> (BlockEnvironment, Wire) {
        let b = call.clock().b;
        self.parent.assert_equal(b, parent.hash);
        parent.time.assert_lt(b, self.time);
        let number = parent.number.checked_increment(b);
        self.number.assert_equal(b, number);
        self.used.assert_le(b, self.limit);
        let fee = b.call_sync_record(
            id!(fees::base),
            fees::BaseFee {
                limit: parent.limit,
                used: parent.used,
                price: parent.base_fee,
                child: self.limit,
            },
        );
        self.base_fee.assert_equal(b, fee);
        let schedule = fees::Schedule::mainnet(b, self.time);
        self.blob_used.assert_le(b, schedule.max_gas);
        let remainder = self.blob_used.low::<17>(b);
        let blank = b.literal(0);
        remainder.assert_equal(b, blank);
        let excess = schedule.excess(call, parent);
        self.excess.assert_equal(call.clock().b, excess);
        let blob_base_fee = schedule.blob_price(call, excess);
        let b = call.clock().b;
        let max = schedule.max_gas.checked_narrow::<32>(b);
        let env = BlockEnvironment {
            coinbase: self.miner.untyped(),
            timestamp: self.time.zero_extend::<256>(b).untyped(),
            number: number.zero_extend::<256>(b).untyped(),
            gas_limit: self.limit.zero_extend::<256>(b).untyped(),
            chain_id: b.constant(256, &[1, 0, 0, 0]),
            prev_randao: self.random.untyped(),
            base_fee: fee.untyped(),
            blob_base_fee: blob_base_fee.untyped(),
        };
        (env, max.untyped())
    }

    /// Calculate the EIP-7934 size from the canonical block body fields.
    /// Withdrawals include their outer list and the empty ommers list is 0xc0.
    pub fn check_size(
        &self,
        b: &mut Builder<impl CallConvention>,
        transactions: Wire,
        withdrawals: Wire,
    ) -> Wire {
        check_size(b, self.bytes.untyped(), transactions, withdrawals)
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

#[component(wtns_inputs=clocked::<Bits<32>>())]
pub fn decode(b: &mut Builder) {
    let (mut call, image) = Clocked::receive_record::<Bits<32>>(b);
    let buf = Buffer::open(&mut call, image.untyped());
    let mut whole = buf.bytes(call.b);
    let digest = whole.digest(&mut call);
    let hash = call.b.typed(digest);
    let bytes = whole.end.checked_sub(call.b, whole.start);
    let mut fields = whole.list(&mut call);
    whole.finish(call.b);
    let parent = fields.fixed(&mut call);
    let ommers: Bits<256> = fields.fixed(&mut call);
    let mut empty = Keccak256::new(call.b);
    let empty_list = Chunk::literal(call.b, 0xc0, 1);
    empty.update(call.b, empty_list);
    let digest = empty.finish_stack(call.b);
    ommers.assert_equal(call.b, call.b.typed(digest));
    let miner = fields.fixed(&mut call);
    let state = fields.fixed(&mut call);
    let transactions = fields.fixed(&mut call);
    let receipts = fields.fixed(&mut call);
    let mut raw = fields.bytes(&mut call);
    let n = raw.len(call.b);
    let size = call.b.constant(32, &[256]);
    assert_equal(call.b, n, size);
    let step = call.b.literal(32);
    let words: [Bits<256>; 8] = std::array::from_fn(|_| {
        let chunk = raw.window(&mut call);
        raw.start = raw.start.checked_add(call.b, step);
        chunk.low(call.b)
    });
    let bloom = call.b.pack_lanes(words);
    let difficulty: Bits<64> = fields.uint(&mut call);
    let blank = call.b.literal(0);
    difficulty.assert_equal(call.b, blank);
    let number = fields.uint(&mut call);
    let limit = fields.uint(&mut call);
    let used = fields.uint(&mut call);
    let time = fields.uint(&mut call);
    let extra = fields.bytes(&mut call);
    let len = extra.len(call.b);
    assert_le(call.b, len, step.untyped());
    let random = fields.fixed(&mut call);
    let nonce: Bits<64> = fields.fixed(&mut call);
    nonce.assert_equal(call.b, blank);
    let base_fee = fields.uint(&mut call);
    let withdrawals = fields.fixed(&mut call);
    let blob_used = fields.uint(&mut call);
    let excess = fields.uint(&mut call);
    let beacon = fields.fixed(&mut call);
    let requests = fields.fixed(&mut call);
    fields.finish(call.b);
    buf.close(&mut call);
    call.reply_record(Header {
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
    });
}
