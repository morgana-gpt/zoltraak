//! Immutable execution inputs. The surrounding runner authenticates the header,
//! its parent history, the transaction fields and the versioned hash vector.
//! Slot histories prove that every frame reads the published words unchanged.
use crate::{
    Context, Wire, boundary::close_history, bytes::is_zero, channels::*, hints,
    storage::DOMAIN_BITS,
};
use rcs::dsl::build::{
    Builder, Config, Dag,
    helpers::{broadcast, overflowing_sub, select},
    primitives::{join, split, zero_ext_high},
};

#[repr(u8)]
#[derive(Clone, Copy)]
pub enum BlockField {
    Coinbase = 0x41,
    Timestamp = 0x42,
    Number = 0x43,
    PrevRandao = 0x44,
    GasLimit = 0x45,
    ChainId = 0x46,
    BaseFee = 0x48,
    BlobBaseFee = 0x4a,
}

#[repr(u8)]
#[derive(Clone, Copy)]
pub enum TxField {
    Origin = 0x32,
    GasPrice = 0x3a,
}

/// Addresses are 160 bits. All other scalar fields are 256-bit stack words.
pub struct BlockEnvironment {
    pub coinbase: Wire,
    pub timestamp: Wire,
    pub number: Wire,
    pub prev_randao: Wire,
    pub gas_limit: Wire,
    pub chain_id: Wire,
    pub base_fee: Wire,
    pub blob_base_fee: Wire,
}

pub struct TxEnvironment {
    pub origin: Wire,
    /// Effective gas price after applying the base fee and priority fee.
    pub gas_price: Wire,
}

// Persistent slot space 3 has no public Kv write operation. Owner zero is
// the block and nonzero owners are transaction ordinals. Scalar indices
// are opcode bytes. Vector indices have a separate high bit.
fn domain(b: &mut Builder<impl Config>) -> Wire {
    b.constant(DOMAIN_BITS, &[3 << 24])
}

fn scalar(b: &mut Builder<impl Config>, field: u8) -> Wire {
    b.constant(256, &[field as u64, 0, 0, 0])
}

fn vector(b: &mut Builder<impl Config>, i: Wire) -> Wire {
    let tag = b.constant(1, &[1]);
    let key = b.apply(join, (width(i, 32), tag));
    b.apply(zero_ext_high, (key, 256))
}

fn publish(b: &mut Builder<impl Config>, owner: Wire, index: Wire, value: Wire) {
    let domain = domain(b);
    let value = width(value, 256);
    hints::open_slot::apply(b, [domain, owner, index, value]);
    let start = zero(b, 64);
    Channel::Slot.send(b, &[domain, owner, index, start, value]);
}

const BLOCK: [BlockField; 8] = [
    BlockField::Coinbase,
    BlockField::Timestamp,
    BlockField::Number,
    BlockField::PrevRandao,
    BlockField::GasLimit,
    BlockField::ChainId,
    BlockField::BaseFee,
    BlockField::BlobBaseFee,
];
const TX: [u8; 3] = [TxField::Origin as u8, TxField::GasPrice as u8, 0x49];

impl BlockEnvironment {
    /// Publish once per block. Supply the authenticated ancestors used by the
    /// program, in strictly increasing distance order. Zero is the parent and
    /// 255 is the oldest possible lookup. An omitted in-range read cannot prove.
    pub fn open(self, b: &mut Builder<impl Config>, ancestors: &[(u8, Wire)]) {
        let owner = zero(b, 160);
        let miner = b.apply(zero_ext_high, (width(self.coinbase, 160), 256));
        let fields = [
            miner,
            self.timestamp,
            self.number,
            self.prev_randao,
            self.gas_limit,
            self.chain_id,
            self.base_fee,
            self.blob_base_fee,
        ];
        for (field, word) in BLOCK.into_iter().zip(fields) {
            let index = scalar(b, field as u8);
            publish(b, owner, index, word);
        }
        assert!(ancestors.windows(2).all(|p| p[0].0 < p[1].0));
        for &(i, hash) in ancestors {
            let offset = b.constant(32, &[i as u64]);
            let index = vector(b, offset);
            publish(b, owner, index, hash);
        }
    }

    pub fn close(b: &mut Builder<impl Config>, ancestors: &[u8]) {
        let owner = zero(b, 160);
        let domain = domain(b);
        for field in BLOCK {
            let index = scalar(b, field as u8);
            close_history(b, domain, owner, index);
        }
        for &i in ancestors {
            let offset = b.constant(32, &[i as u64]);
            let index = vector(b, offset);
            close_history(b, domain, owner, index);
        }
    }

    pub(crate) fn ancestor(b: &mut Builder<impl Config>, offset: Wire, hash: Option<Wire>) {
        let owner = zero(b, 160);
        let index = vector(b, offset);
        if let Some(hash) = hash {
            publish(b, owner, index, hash);
        } else {
            let table = domain(b);
            close_history(b, table, owner, index);
        }
    }
}

fn tx_owner(b: &mut Builder<impl Config>, tx: Wire) -> Wire {
    let reserved = zero(b, 24);
    before(b, reserved, width(tx, 24));
    b.apply(zero_ext_high, (tx, 160))
}

impl TxEnvironment {
    /// Supply the complete authenticated list, including its length.
    pub fn open(self, b: &mut Builder<impl Config>, tx: Wire, blobs: &[Wire]) {
        let owner = tx_owner(b, tx);
        let origin = b.apply(zero_ext_high, (width(self.origin, 160), 256));
        let count = b.constant(256, &[u32::try_from(blobs.len()).unwrap() as u64, 0, 0, 0]);
        for (field, word) in TX.into_iter().zip([origin, self.gas_price, count]) {
            let index = scalar(b, field);
            publish(b, owner, index, word);
        }
        for (i, &hash) in blobs.iter().enumerate() {
            let offset = b.constant(32, &[i as u64]);
            let index = vector(b, offset);
            publish(b, owner, index, hash);
        }
    }

    pub fn close(b: &mut Builder<impl Config>, tx: Wire, blobs: usize) {
        let owner = tx_owner(b, tx);
        let domain = domain(b);
        for field in TX {
            let index = scalar(b, field);
            close_history(b, domain, owner, index);
        }
        for i in 0..blobs {
            let offset = b.constant(32, &[i as u64]);
            let index = vector(b, offset);
            close_history(b, domain, owner, index);
        }
    }
}

// Immutable runner words use scalar keys below the first environmental
// opcode. They share the normal slot history and transaction owner.
pub(crate) fn publish_aux(b: &mut Builder<impl Config>, tx: Wire, index: u8, word: Wire) {
    assert!(index < 0x30);
    let owner = tx_owner(b, tx);
    let key = scalar(b, index);
    publish(b, owner, key, word);
}

impl<C: Config> Context<'_, '_, C> {
    pub(crate) fn publish_meta(&mut self, word: Wire) {
        publish_aux(self.b, self.hot.transaction(), 0, word);
    }

    pub(crate) fn read_meta(&mut self) -> Wire {
        self.read_aux(0)
    }
    pub(crate) fn read_aux(&mut self, index: u8) -> Wire {
        assert!(index < 0x30);
        let key = scalar(self.b, index);
        self.env_word(self.hot.transaction(), key)
    }

    pub(crate) fn close_meta(&mut self) -> Wire {
        self.close_aux(0)
    }
    pub(crate) fn close_aux(&mut self, index: u8) -> Wire {
        assert!(index < 0x30);
        let owner = tx_owner(self.b, self.hot.transaction());
        let key = scalar(self.b, index);
        let table = domain(self.b);
        close_history(self.b, table, owner, key)
    }

    fn env_word(&mut self, tx: Wire, index: Wire) -> Wire {
        let domain = domain(self.b);
        let owner = self.b.apply(zero_ext_high, (width(tx, 24), 160));
        self.read_key(domain, owner, index)
    }

    pub fn block_field(&mut self, field: BlockField) -> Wire {
        let index = scalar(self.b, field as u8);
        let block = zero(self.b, 24);
        self.env_word(block, index)
    }

    pub fn tx_field(&mut self, field: TxField) -> Wire {
        let index = scalar(self.b, field as u8);
        self.env_word(self.hot.transaction(), index)
    }

    // Multi-ID acceptance proves membership in the ten scalar opcodes.
    // Within that set bit 6 selects the block rather than the transaction.
    pub(crate) fn environment_word(&mut self) -> Wire {
        let opcode = self.hot.opcode();
        let is_block = self.b.apply(broadcast, (opcode, 6, 1));
        let block = zero(self.b, 24);
        let owner = select(self.b, is_block, block, self.hot.transaction());
        let index = self.b.apply(zero_ext_high, (opcode, 256));
        self.env_word(owner, index)
    }

    pub fn block_hash(&mut self, number: Wire) -> Wire {
        let current = self.block_field(BlockField::Number);
        let (distance, future) = overflowing_sub(self.b, current, width(number, 256));
        let one = self.b.constant(256, &[1, 0, 0, 0]);
        let (offset, present) = overflowing_sub(self.b, distance, one);
        let (low, high) = self.b.apply(split, (offset, 8));
        let bad = join_words(self.b, &[high, future, present]);
        let in_range = is_zero(self.b, bad);
        if !self.b.branch(in_range) {
            return zero(self.b, 256);
        }
        let offset = self.b.apply(zero_ext_high, (low, 32));
        let index = vector(self.b, offset);
        let block = zero(self.b, 24);
        self.env_word(block, index)
    }

    pub fn blob_hash(&mut self, i: Wire) -> Wire {
        let tx = self.hot.transaction();
        let count = scalar(self.b, 0x49);
        let length = self.env_word(tx, count);
        let (_, inside) = overflowing_sub(self.b, width(i, 256), length);
        if !self.b.branch(inside) {
            return zero(self.b, 256);
        }
        let offset = self.b.apply(split, (i, 32)).0;
        let index = vector(self.b, offset);
        self.env_word(tx, index)
    }
}
