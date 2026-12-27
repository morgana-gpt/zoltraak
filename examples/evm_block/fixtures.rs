//! Independent synthetic Osaka block fixtures for integration tests and benchmarks.
#[path = "../common/envelope.rs"]
mod envelope;

use alloy_primitives::{Address, B256, U256, address, keccak256};
use alloy_rlp::encode;
use alloy_trie::{EMPTY_ROOT_HASH, TrieAccount, root::ordered_trie_root_encoded};
pub use envelope::{list, number, typed};
use envelope::{scalar, word};
use k256::ecdsa::SigningKey;
use sha2::{Digest, Sha256};

pub type World = std::collections::BTreeMap<Address, TrieAccount>;

pub fn root(world: &World) -> [u64; 4] {
    number(alloy_trie::root::state_root_ref_unhashed(world).as_slice())
}

pub fn nodes(world: &World) -> Vec<Vec<u8>> {
    let leaves = world
        .iter()
        .map(|(address, account)| (keccak256(address), encode(account)))
        .collect();
    openings(leaves, root(world))
}

pub fn openings(items: Vec<(B256, Vec<u8>)>, expected: [u64; 4]) -> Vec<Vec<u8>> {
    use alloy_trie::{HashBuilder, Nibbles, proof::ProofRetainer};
    let mut leaves: Vec<_> = items
        .into_iter()
        .map(|(path, value)| (Nibbles::unpack(path), value))
        .collect();
    leaves.sort_unstable_by_key(|(k, _)| *k);
    let retainer = ProofRetainer::new(leaves.iter().map(|(k, _)| *k).collect());
    let mut builder = HashBuilder::default().with_proof_retainer(retainer);
    for (key, value) in leaves {
        builder.add_leaf(key, &value)
    }
    assert_eq!(number(builder.root().as_slice()), expected);
    builder
        .take_proof_nodes()
        .into_nodes_sorted()
        .into_iter()
        .map(|(_, n)| n.to_vec())
        .collect()
}

pub const MINER: Address = Address::repeat_byte(0xaa);
pub const LOGGER: Address = Address::repeat_byte(0x13);
pub const WITHDRAW: Address = address!("00000961Ef480Eb55e80D19ad83579A64c007002");
pub const CONSOLIDATE: Address = address!("0000BBdDc7CE488642fb579F8B00f3a590007251");
pub const BEACON_ROOT: [u8; 32] = [0x97; 32];
pub const TIME: u64 = 1_767_747_700;
pub const BLOCK_NUMBER: u32 = 23_000_001;
pub const VERSIONED_HASH: [u8; 32] = [1; 32];

pub fn fixture_sender() -> (SigningKey, Address) {
    let key = SigningKey::from_slice(&[0x37; 32]).unwrap();
    let pubkey = key.verifying_key().to_encoded_point(false);
    let sender = Address::from_word(keccak256(&pubkey.as_bytes()[1..]));
    (key, sender)
}

#[derive(Default)]
pub struct Prestate {
    pub world: World,
    pub codes: std::collections::HashMap<[u64; 4], Vec<u8>>,
}

impl Prestate {
    pub fn new() -> Self {
        let mut state = Self::default();
        // The two post-block calls must have code. Only the first returns data.
        state.install(CONSOLIDATE, &[0x5b, 0]);
        state.install(WITHDRAW, &[0x60, 42, 0x5f, 0x53, 0x60, 1, 0x5f, 0xf3]);
        state
    }

    pub fn install(&mut self, address: Address, code: &[u8]) {
        let code_hash = keccak256(code);
        self.codes
            .insert(number(code_hash.as_slice()), code.to_vec());
        self.world.insert(
            address,
            TrieAccount {
                nonce: 1,
                code_hash,
                ..Default::default()
            },
        );
    }

    pub fn fund(&mut self, sender: Address) {
        self.world.insert(
            sender,
            TrieAccount {
                nonce: 5,
                balance: U256::from_limbs(word(10_000_000)),
                ..Default::default()
            },
        );
    }
}

fn signature(key: &SigningKey, domain: u8, mut fields: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let hash = keccak256(typed(domain, &fields));
    let (sig, parity) = key.sign_prehash_recoverable(hash.as_slice()).unwrap();
    fields.extend([
        encode(parity.to_byte()),
        scalar(&sig.r().to_bytes()),
        scalar(&sig.s().to_bytes()),
    ]);
    fields
}

pub fn signed(
    key: &SigningKey,
    nonce: u64,
    to: Option<Address>,
    data: &[u8],
    kind: u8,
    limit: u64,
) -> Vec<u8> {
    if kind == 0 {
        let mut legacy = vec![
            encode(nonce),
            encode(5u64),
            encode(limit),
            encode(to.unwrap().as_slice()),
            encode(7u64),
            encode(data),
        ];
        let mut signing = legacy.clone();
        signing.extend([encode(1u64), encode(0u64), encode(0u64)]);
        let hash = keccak256(list(&signing));
        let (sig, parity) = key.sign_prehash_recoverable(hash.as_slice()).unwrap();
        legacy.extend([
            encode(37 + parity.to_byte()),
            scalar(&sig.r().to_bytes()),
            scalar(&sig.s().to_bytes()),
        ]);
        return list(&legacy);
    }
    let mut fields = vec![
        encode(1u64),
        encode(nonce),
        encode(3u64),
        encode(25u64),
        encode(limit),
        encode(to.as_ref().map_or(&[][..], |a| a.as_slice())),
        encode(7u64),
        encode(data),
        list(&[]),
    ];
    if kind == 3 {
        fields.extend([encode(10u64), list(&[encode(VERSIONED_HASH)])]);
    } else if kind == 4 {
        let authorization = signature(
            key,
            5,
            vec![encode(1u64), encode(LOGGER.as_slice()), encode(nonce + 1)],
        );
        fields.push(list(&[list(&authorization)]));
    }
    typed(kind, &signature(key, kind, fields))
}

pub struct Header {
    pub parent: B256,
    pub state: [u64; 4],
    pub number: u64,
    pub time: u64,
    pub used: u64,
    pub blob_gas: u64,
    pub transactions: B256,
    pub receipts: B256,
    pub bloom: [u8; 256],
    pub withdrawals: B256,
    pub requests: [u8; 32],
}
impl Header {
    pub fn parent(world: &World) -> Self {
        Self {
            parent: B256::repeat_byte(0x55),
            state: root(world),
            number: u64::from(BLOCK_NUMBER - 1),
            time: TIME - 12,
            used: 30_000_000,
            blob_gas: 0,
            transactions: EMPTY_ROOT_HASH,
            receipts: EMPTY_ROOT_HASH,
            bloom: [0; 256],
            withdrawals: EMPTY_ROOT_HASH,
            requests: Sha256::digest([]).into(),
        }
    }
    /// The withdrawal request contract returns a single byte, 42.
    pub fn child(
        &self,
        world: &World,
        transactions: &[Vec<u8>],
        receipts: &[Vec<u8>],
        used: u64,
    ) -> Self {
        Self {
            parent: keccak256(self.encode()),
            state: root(world),
            number: self.number + 1,
            time: TIME,
            transactions: ordered_trie_root_encoded(transactions),
            receipts: ordered_trie_root_encoded(receipts),
            used,
            blob_gas: 0,
            bloom: [0; 256],
            withdrawals: EMPTY_ROOT_HASH,
            requests: Sha256::digest(Sha256::digest([1, 42])).into(),
        }
    }

    pub fn block(&self, transactions: &[Vec<u8>], withdrawals: &[Vec<u8>]) -> Vec<u8> {
        let encoded: Vec<_> = transactions
            .iter()
            .map(|tx| {
                if tx[0] < 128 {
                    encode(tx.as_slice())
                } else {
                    tx.clone()
                }
            })
            .collect();
        list(&[self.encode(), list(&encoded), list(&[]), list(withdrawals)])
    }

    pub fn encode(&self) -> Vec<u8> {
        list(&[
            encode(self.parent.as_slice()),
            encode(keccak256([0xc0]).as_slice()),
            encode(MINER.as_slice()),
            encode(U256::from_limbs(self.state).to_be_bytes::<32>()),
            encode(self.transactions.as_slice()),
            encode(self.receipts.as_slice()),
            encode(self.bloom.as_slice()),
            encode(0u64),
            encode(self.number),
            encode(60_000_000u64),
            encode(self.used),
            encode(self.time),
            encode(&[][..]),
            encode([7u8; 32]),
            encode([0u8; 8]),
            encode(2u64),
            encode(self.withdrawals.as_slice()),
            encode(self.blob_gas),
            encode(0u64),
            encode(BEACON_ROOT),
            encode(self.requests),
        ])
    }
}
