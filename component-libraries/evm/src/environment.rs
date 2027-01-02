//! Immutable execution inputs. The surrounding runner authenticates the header,
//! its parent history, the transaction fields and the versioned hash vector.
//! A separate history binds each owner and index to its published word.
use crate::{Context, Wire, channels::Channel, hints, storage::DOMAIN_BITS};
use rcs::dsl::build::{
    Builder, Config, Dag,
    helpers::{assert_lt, broadcast, is_zero, join_words, overflowing_sub, zero},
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
// the block and nonzero owners are transaction ordinals. A vector key
// has bit 32 set, so even a full u32 index cannot alias a scalar.
fn scalar(b: &mut Builder<impl Config>, field: u8) -> Wire {
    b.constant(33, &[field as u64])
}

fn vector(b: &mut Builder<impl Config>, i: Wire) -> Wire {
    let tag = b.constant(1, &[1]);
    b.apply(join, (i.expect_width(32), tag))
}

// Keep the coordinator's slot key unchanged. The dedicated permutation
// channel needs only the owner and index, with no domain or high zeroes.
fn slot(b: &mut Builder<impl Config>, owner: Wire, index: Wire) -> [Wire; 3] {
    let domain = b.constant(DOMAIN_BITS, &[3 << 24]);
    let owner = b.apply(zero_ext_high, (owner.expect_width(24), 160));
    let index = b.apply(zero_ext_high, (index.expect_width(33), 256));
    [domain, owner, index]
}

fn publish(b: &mut Builder<impl Config>, owner: Wire, index: Wire, value: Wire) {
    let [domain, account, key] = slot(b, owner, index);
    let value = value.expect_width(256);
    hints::open_slot::apply(b, [domain, account, key, value]);
    let start = zero(b, 64);
    Channel::Environment.send(b, &[owner, index, start, value]);
}

fn close(b: &mut Builder<impl Config>, owner: Wire, index: Wire) -> Wire {
    let key = slot(b, owner, index);
    let [time, value] = hints::close_slot::apply(b, key).map(|v| b.to_wtns(v));
    Channel::Environment.receive(b, &[owner, index, time, value]);
    value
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
        let owner = zero(b, 24);
        let miner = b.apply(zero_ext_high, (self.coinbase.expect_width(160), 256));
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
        let owner = zero(b, 24);
        for field in BLOCK {
            let index = scalar(b, field as u8);
            close(b, owner, index);
        }
        for &i in ancestors {
            let offset = b.constant(32, &[i as u64]);
            let index = vector(b, offset);
            close(b, owner, index);
        }
    }

    pub(crate) fn ancestor(b: &mut Builder<impl Config>, offset: Wire, hash: Option<Wire>) {
        let owner = zero(b, 24);
        let index = vector(b, offset);
        if let Some(hash) = hash {
            publish(b, owner, index, hash);
        } else {
            close(b, owner, index);
        }
    }
}

fn tx_owner(b: &mut Builder<impl Config>, tx: Wire) -> Wire {
    let reserved = zero(b, 24);
    assert_lt(b, reserved, tx.expect_width(24));
    tx
}

impl TxEnvironment {
    /// Supply the complete authenticated list, including its length.
    pub fn open(self, b: &mut Builder<impl Config>, tx: Wire, blobs: &[Wire]) {
        let owner = tx_owner(b, tx);
        let origin = b.apply(zero_ext_high, (self.origin.expect_width(160), 256));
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
        for field in TX {
            let index = scalar(b, field);
            close(b, owner, index);
        }
        for i in 0..blobs {
            let offset = b.constant(32, &[i as u64]);
            let index = vector(b, offset);
            close(b, owner, index);
        }
    }
}

// Immutable runner words use scalar keys below the first environmental
// opcode. They share the environment history and transaction owner.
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
        close(self.b, owner, key)
    }

    fn env_word(&mut self, tx: Wire, index: Wire) -> Wire {
        self.tick();
        self.env_at_current_step(tx, index)
    }

    pub(crate) fn meta_at_dispatch(&mut self) -> Wire {
        let key = scalar(self.b, 0);
        self.env_at_current_step(self.hot.transaction(), key)
    }

    fn env_at_current_step(&mut self, tx: Wire, index: Wire) -> Wire {
        let b = &mut *self.b;
        let time = self.hot.clock.full(b);
        let [domain, account, key] = slot(b, tx, index);
        let [prev, word] =
            hints::read_slot::apply(b, [domain, account, key, time]).map(|v| b.to_wtns(v));
        assert_lt(b, prev, time);
        Channel::Environment.receive(b, &[tx, index, prev, word]);
        Channel::Environment.send(b, &[tx, index, time, word]);
        word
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
        let owner = if self.b.branch(is_block) {
            zero(self.b, 24)
        } else {
            self.hot.transaction()
        };
        let index = self.b.apply(zero_ext_high, (opcode, 33));
        self.env_at_current_step(owner, index)
    }

    pub fn block_hash(&mut self, number: Wire) -> Wire {
        let current = self.block_field(BlockField::Number);
        let (distance, future) = overflowing_sub(self.b, current, number.expect_width(256));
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
        let (_, inside) = overflowing_sub(self.b, i.expect_width(256), length);
        if !self.b.branch(inside) {
            return zero(self.b, 256);
        }
        let offset = self.b.apply(split, (i, 32)).0;
        let index = vector(self.b, offset);
        self.env_word(tx, index)
    }
}
