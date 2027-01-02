//! Immutable execution inputs. The surrounding runner authenticates the header,
//! its parent history, the transaction fields and the versioned hash vector.
//! A separate history binds each owner and index to its published word.
use crate::{Bits, Context, Wire, channels::Channel, hints, storage::DOMAIN_BITS};
use rcs::dsl::build::{
    Builder, Config, Dag, Lanes,
    helpers::{assert_lt, broadcast, is_zero, join_words},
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
    /// BLOBHASH stores the count at its opcode and the values at vector keys.
    BlobCount = 0x49,
}

/// Addresses are 160 bits. All other scalar fields are 256-bit stack words.
pub struct BlockEnvironment {
    pub coinbase: Bits<160>,
    pub timestamp: Bits<256>,
    pub number: Bits<256>,
    pub prev_randao: Bits<256>,
    pub gas_limit: Bits<256>,
    pub chain_id: Bits<256>,
    pub base_fee: Bits<256>,
    pub blob_base_fee: Bits<256>,
}

#[derive(Lanes)]
pub struct TxEnvironment {
    pub origin: Bits<160>,
    /// Effective gas price after applying the base fee and priority fee.
    pub gas_price: Bits<256>,
}

// Persistent slot space 3 has no public Kv write operation. Owner zero is
// the block and nonzero owners are transaction ordinals. A vector key
// has bit 32 set, so even a full u32 index cannot alias a scalar.
#[derive(Clone, Copy)]
struct Key {
    owner: Bits<24>,
    index: Bits<33>,
}

impl Key {
    fn scalar(b: &mut Builder<impl Config>, owner: Bits<24>, field: u8) -> Self {
        Self {
            owner,
            index: b.literal(field as u64),
        }
    }

    fn vector(b: &mut Builder<impl Config>, owner: Bits<24>, offset: Bits<32>) -> Self {
        let tag = b.literal::<1>(1);
        Self {
            owner,
            index: offset.join(b, tag),
        }
    }

    // Runner words use scalar keys below the first environmental opcode.
    fn aux(b: &mut Builder<impl Config>, tx: Bits<24>, index: u8) -> Self {
        assert!(index < 0x30);
        Self::scalar(b, tx, index)
    }

    // The coordinator addresses a full storage slot. The channel only needs
    // the unpadded owner, index, access time and value.
    fn slot(self, b: &mut Builder<impl Config>) -> [Wire; 3] {
        let domain = b.constant(DOMAIN_BITS, &[3 << 24]);
        let owner = self.owner.zero_extend::<160>(b);
        let index = self.index.zero_extend::<256>(b);
        [domain, owner.untyped(), index.untyped()]
    }

    fn entry(self, time: Wire, word: Bits<256>) -> [Wire; 4] {
        [
            self.owner.untyped(),
            self.index.untyped(),
            time.expect_width(64),
            word.untyped(),
        ]
    }

    fn publish(self, b: &mut Builder<impl Config>, value: Bits<256>) {
        let [domain, account, key] = self.slot(b);
        hints::open_slot::apply(b, [domain, account, key, value.untyped()]);
        let start = b.constant(64, &[0]);
        Channel::Environment.send(b, &self.entry(start, value));
    }

    fn close(self, b: &mut Builder<impl Config>) -> Bits<256> {
        let key = self.slot(b);
        let [time, value] = hints::close_slot::apply(b, key).map(|v| b.to_wtns(v));
        let word = b.typed(value);
        Channel::Environment.receive(b, &self.entry(time, word));
        word
    }
}

impl BlockField {
    const ALL: [Self; 8] = [
        Self::Coinbase,
        Self::Timestamp,
        Self::Number,
        Self::PrevRandao,
        Self::GasLimit,
        Self::ChainId,
        Self::BaseFee,
        Self::BlobBaseFee,
    ];
}

impl BlockEnvironment {
    /// Publish once per block. Supply the authenticated ancestors used by the
    /// program, in strictly increasing distance order. Zero is the parent and
    /// 255 is the oldest possible lookup. An omitted in-range read cannot prove.
    pub fn open(self, b: &mut Builder<impl Config>, ancestors: &[(u8, Bits<256>)]) {
        let owner = b.literal(0);
        for field in BlockField::ALL {
            let word = match field {
                BlockField::Coinbase => self.coinbase.zero_extend(b),
                BlockField::Timestamp => self.timestamp,
                BlockField::Number => self.number,
                BlockField::PrevRandao => self.prev_randao,
                BlockField::GasLimit => self.gas_limit,
                BlockField::ChainId => self.chain_id,
                BlockField::BaseFee => self.base_fee,
                BlockField::BlobBaseFee => self.blob_base_fee,
            };
            Key::scalar(b, owner, field as u8).publish(b, word);
        }
        assert!(ancestors.windows(2).all(|p| p[0].0 < p[1].0));
        for &(i, hash) in ancestors {
            let offset = b.literal(i as u64);
            Key::vector(b, owner, offset).publish(b, hash);
        }
    }

    pub fn close(b: &mut Builder<impl Config>, ancestors: &[u8]) {
        let owner = b.literal(0);
        for field in BlockField::ALL {
            Key::scalar(b, owner, field as u8).close(b);
        }
        for &i in ancestors {
            let offset = b.literal(i as u64);
            Key::vector(b, owner, offset).close(b);
        }
    }

    pub(crate) fn ancestor(
        b: &mut Builder<impl Config>,
        offset: Bits<32>,
        hash: Option<Bits<256>>,
    ) {
        let owner = b.literal(0);
        let key = Key::vector(b, owner, offset);
        if let Some(hash) = hash {
            key.publish(b, hash);
        } else {
            key.close(b);
        }
    }
}

fn tx_owner(b: &mut Builder<impl Config>, tx: Bits<24>) -> Bits<24> {
    let reserved = b.literal(0);
    reserved.assert_lt(b, tx);
    tx
}

impl TxField {
    const ALL: [Self; 3] = [Self::Origin, Self::GasPrice, Self::BlobCount];
}

impl TxEnvironment {
    /// Supply the complete authenticated list, including its length.
    pub fn open(self, b: &mut Builder<impl Config>, tx: Bits<24>, blobs: &[Bits<256>]) {
        let owner = tx_owner(b, tx);
        let origin = self.origin.zero_extend(b);
        let count = b.literal(u32::try_from(blobs.len()).unwrap() as u64);
        for field in TxField::ALL {
            let word = match field {
                TxField::Origin => origin,
                TxField::GasPrice => self.gas_price,
                TxField::BlobCount => count,
            };
            Key::scalar(b, owner, field as u8).publish(b, word);
        }
        for (i, &hash) in blobs.iter().enumerate() {
            let offset = b.literal(i as u64);
            Key::vector(b, owner, offset).publish(b, hash);
        }
    }

    pub fn close(b: &mut Builder<impl Config>, tx: Bits<24>, blobs: usize) {
        let owner = tx_owner(b, tx);
        for field in TxField::ALL {
            Key::scalar(b, owner, field as u8).close(b);
        }
        for i in 0..blobs {
            let offset = b.literal(i as u64);
            Key::vector(b, owner, offset).close(b);
        }
    }
}

pub(crate) fn publish_aux(b: &mut Builder<impl Config>, tx: Bits<24>, index: u8, word: Bits<256>) {
    let owner = tx_owner(b, tx);
    Key::aux(b, owner, index).publish(b, word);
}

impl<C: Config> Context<'_, '_, C> {
    pub(crate) fn publish_meta(&mut self, word: Bits<256>) {
        publish_aux(self.b, self.hot.clock.tx, 0, word);
    }

    pub(crate) fn read_meta(&mut self) -> Bits<256> {
        self.read_aux(0)
    }

    pub(crate) fn read_aux(&mut self, index: u8) -> Bits<256> {
        let key = Key::aux(self.b, self.hot.clock.tx, index);
        self.env_word(key)
    }

    pub(crate) fn close_meta(&mut self) -> Bits<256> {
        self.close_aux(0)
    }

    pub(crate) fn close_aux(&mut self, index: u8) -> Bits<256> {
        let owner = tx_owner(self.b, self.hot.clock.tx);
        Key::aux(self.b, owner, index).close(self.b)
    }

    fn env_word(&mut self, key: Key) -> Bits<256> {
        self.tick();
        self.env_at_current_step(key)
    }

    pub(crate) fn meta_at_dispatch(&mut self) -> Bits<256> {
        let key = Key::aux(self.b, self.hot.clock.tx, 0);
        self.env_at_current_step(key)
    }

    fn env_at_current_step(&mut self, key: Key) -> Bits<256> {
        let b = &mut *self.b;
        let time = self.hot.clock.full(b);
        let [domain, account, slot] = key.slot(b);
        let [prev, value] =
            hints::read_slot::apply(b, [domain, account, slot, time]).map(|v| b.to_wtns(v));
        let word = b.typed(value);
        assert_lt(b, prev, time);
        Channel::Environment.receive(b, &key.entry(prev, word));
        Channel::Environment.send(b, &key.entry(time, word));
        word
    }

    pub fn block_field(&mut self, field: BlockField) -> Bits<256> {
        let owner = self.b.literal(0);
        let key = Key::scalar(self.b, owner, field as u8);
        self.env_word(key)
    }

    pub fn tx_field(&mut self, field: TxField) -> Bits<256> {
        let key = Key::scalar(self.b, self.hot.clock.tx, field as u8);
        self.env_word(key)
    }

    // Multi-ID acceptance proves membership in the ten scalar opcodes.
    // Within that set bit 6 selects the block rather than the transaction.
    pub(crate) fn environment_word(&mut self) -> Wire {
        let opcode = self.hot.opcode();
        let is_block = self.b.apply(broadcast, (opcode, 6, 1));
        let owner = if self.b.branch(is_block) {
            self.b.literal(0)
        } else {
            self.hot.clock.tx
        };
        let index = self.hot.opcode.zero_extend(self.b);
        self.env_at_current_step(Key { owner, index }).untyped()
    }

    pub fn block_hash(&mut self, number: Bits<256>) -> Bits<256> {
        let current = self.block_field(BlockField::Number);
        let (distance, future) = current.overflowing_sub(self.b, number);
        let one = self.b.literal(1);
        let (offset, present) = distance.overflowing_sub(self.b, one);
        let (low, high) = offset.split::<8, 248>(self.b);
        let bad = join_words(
            self.b,
            &[high.untyped(), future.untyped(), present.untyped()],
        );
        let in_range = is_zero(self.b, bad);
        if !self.b.branch(in_range) {
            return self.b.literal(0);
        }
        let offset = low.zero_extend(self.b);
        let block = self.b.literal(0);
        let key = Key::vector(self.b, block, offset);
        self.env_word(key)
    }

    pub fn blob_hash(&mut self, i: Bits<256>) -> Bits<256> {
        let length = self.tx_field(TxField::BlobCount);
        let (_, inside) = i.overflowing_sub(self.b, length);
        if !inside.branch(self.b) {
            return self.b.literal(0);
        }
        let offset = i.low(self.b);
        let key = Key::vector(self.b, self.hot.clock.tx, offset);
        self.env_word(key)
    }
}
