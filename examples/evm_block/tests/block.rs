//! Assemble the expected headers with Alloy and ordinary Rust hashes.
//! The guest receives no intermediate state root, gas total or receipt.
#[path = "../../common/evm.rs"]
mod checks;
#[path = "../../common/envelope.rs"]
mod envelope;

use alloy_primitives::{Address, B256, U256, address, keccak256};
use alloy_rlp::encode;
use alloy_trie::{
    EMPTY_ROOT_HASH, TrieAccount,
    root::{ordered_trie_root_encoded, storage_root_unhashed},
};
use envelope::{list, number, scalar, typed, word};
use evm::block::{self, ExecutionWitness, Input};
use k256::ecdsa::SigningKey;
use rcs::dsl::build::BuiltProgram;
use sha2::{Digest, Sha256};
type World = std::collections::BTreeMap<Address, TrieAccount>;
fn root(world: &World) -> evm::Word {
    number(alloy_trie::root::state_root_ref_unhashed(world).as_slice())
}
fn nodes(world: &World) -> Vec<Vec<u8>> {
    let leaves = world
        .iter()
        .map(|(address, account)| (keccak256(address), encode(account)))
        .collect();
    openings(leaves, root(world))
}
fn openings(items: Vec<(B256, Vec<u8>)>, expected: evm::Word) -> Vec<Vec<u8>> {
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

const MINER: Address = Address::repeat_byte(0xaa);
const LOGGER: Address = Address::repeat_byte(0x13);
const REVERTER: Address = Address::repeat_byte(0x14);
const BEACON: Address = address!("000F3df6D732807Ef1319fB7B8bB8522d0Beac02");
const HISTORY: Address = address!("0000F90827F1C53a10cb7A02335B175320002935");
const WITHDRAW: Address = address!("00000961Ef480Eb55e80D19ad83579A64c007002");
const CONSOLIDATE: Address = address!("0000BBdDc7CE488642fb579F8B00f3a590007251");
const BEACON_ROOT: [u8; 32] = [0x97; 32];
const TIME: u64 = 1_767_747_700;
const BLOCK_NUMBER: u32 = 23_000_001;
const VERSIONED_HASH: [u8; 32] = [1; 32];
const STORE: Address = Address::repeat_byte(0x15);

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

fn signed(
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

struct Header {
    parent: B256,
    state: evm::Word,
    number: u64,
    time: u64,
    used: u64,
    blob_gas: u64,
    transactions: B256,
    receipts: B256,
    bloom: [u8; 256],
    withdrawals: B256,
    requests: [u8; 32],
}
impl Header {
    fn parent(world: &World) -> Self {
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
    fn encode(&self) -> Vec<u8> {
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

#[derive(Debug, Clone, Copy, PartialEq)]
enum Case {
    Empty,
    System,
    Requests,
    Mainnet,
    BlobLimit,
    Authorization,
    Environment(u32),
    Messages,
    Deployment,
    PushStackLimit,
    StorageReset,
    FaultThenCall,
    NestedRevert,
    InstructionFetch,
    InstructionGas,
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Alter {
    None,
    History,
    Transactions,
    Receipts,
    Gas,
    BlobGas,
    State,
    Bloom,
    Requests,
    Withdrawals,
}

// All PCs are byte offsets into the original image. PUSH32 reads bytes 17..49,
// while CODECOPY reads 0..32, including opcodes and part of the same payload.
#[rustfmt::skip]
const FETCH_CODE: &[u8; 64] = &[
    0x60, 4, 0x56, 0xfe, 0x5b, // jump over INVALID to JUMPDEST at PC 4
    0x58, 0x60, 5, 0x18,       // PC XOR 5 must be zero
    0x64, 1, 0, 0, 0, 3, 0x57, // untaken JUMPI ignores a garbage destination
    0x7f, // PUSH32
    0x5b, 0xfe, 0x7f, 0x03, 0x04, 0x05, 0x06, 0x07,
    0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x5b,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17,
    0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0xff,
    0x5f, 0x55,                     // SSTORE(0, immediate)
    0x60, 32, 0x60, 0, 0x5f, 0x39, // CODECOPY(0, 0, 32)
    0x5f, 0x51, 0x60, 1, 0x55,     // SSTORE(1, MLOAD(0))
    0x61, 0x5b,                     // truncated PUSH2, then implicit STOP
];
const HIGH_JUMP: Address = Address::repeat_byte(0x16);
const PAST_END: Address = Address::repeat_byte(0x17);

const JUMPER: Address = Address::repeat_byte(0x18);
// Each pair calls the same image at the exact fee and one gas short.
// PUSH2 first succeeds, then faults. JUMPDEST first faults, then succeeds.
const INSTRUCTION_GAS: [(Address, u64, bool); 4] = [
    (STORE, 3, true),
    (STORE, 2, false),
    (JUMPER, 3 + 8, false),
    (JUMPER, 3 + 8 + 1, true),
];

fn fixture(case: Case, alter: Alter) -> Input {
    match alter {
        Alter::None => {}
        Alter::History => assert_eq!(case, Case::Environment(256)),
        _ => assert_eq!(case, Case::Messages),
    }
    match case {
        Case::System => return system_fixture(),
        Case::Requests => return request_fixture(),
        Case::Mainnet => return mainnet_fixture(),
        Case::BlobLimit => return blob_limit_fixture(),
        _ => {}
    }
    let key = SigningKey::from_slice(&[0x37; 32]).unwrap();
    let pubkey = key.verifying_key().to_encoded_point(false);
    let sender = Address::from_word(keccak256(&pubkey.as_bytes()[1..]));
    let mut before = World::new();
    let mut codes = std::collections::HashMap::new();
    let mut install = |address, code: &[u8]| {
        let code_hash = keccak256(code);
        codes.insert(number(code_hash.as_slice()), code.to_vec());
        before.insert(
            address,
            TrieAccount {
                nonce: 1,
                code_hash,
                ..Default::default()
            },
        );
    };
    // The two post-block calls must have code. Only the first returns data.
    install(CONSOLIDATE, &[0x5b, 0]);
    install(WITHDRAW, &[0x60, 42, 0x5f, 0x53, 0x60, 1, 0x5f, 0xf3]);
    if case != Case::Empty {
        if case == Case::FaultThenCall {
            // No prelude contracts. RUN reaches the first signed envelope
            // synchronously. Dirty storage and memory, then hit INVALID.
            install(REVERTER, &[0x60, 1, 0x5f, 0x55, 0x60, 2, 0x5f, 0x52, 0xfe]);
            install(LOGGER, &[0x5f, 0x5f, 0xa0, 0]);
        } else {
            install(BEACON, &[0x5f, 0x35, 0x5f, 0x55, 0]);
            install(HISTORY, &[0x5f, 0x5f, 0xfd]);
        }
        if case == Case::InstructionGas {
            // STOP after each target makes success depend on the final charge.
            install(STORE, &[0x61, 0x12, 0x34, 0]);
            install(JUMPER, &[0x60, 3, 0x56, 0x5b, 0]);
        }
        if case == Case::InstructionFetch {
            install(STORE, FETCH_CODE);
            // The same JUMP and byte 0x5b at PC 4, this time inside PUSH1.
            install(REVERTER, &[0x60, 4, 0x56, 0x60, 0x5b, 0]);
            // Taken JUMPI to 2^32 + 9. Its low 32 bits point to a real JUMPDEST.
            install(HIGH_JUMP, &[0x60, 1, 0x64, 1, 0, 0, 0, 9, 0x57, 0x5b, 0]);
            // A jump to the first byte past the end must fault, even though
            // reaching the same offset by fallthrough would execute STOP.
            install(PAST_END, &[0x60, 3, 0x56]);
        }
        if case == Case::NestedRevert {
            // The signed call sends 7 wei. The zero-value self-CALL enters the
            // child with the same storage and a separate memory.
            #[rustfmt::skip]
            const CODE: &[u8] = &[
                0x34, 0x15, 0x60, 0x34, 0x57, // if CALLVALUE == 0, jump to child
                0x60, 1, 0x5f, 0x55,          // SSTORE(0, 1)
                0x60, 42, 0x5f, 0x52,         // MSTORE(0, 42)
                0x60, 32, 0x60, 32, 0x5f, 0x5f, 0x5f, 0x30, 0x61, 0x80, 0, 0xf1,
                // CALL must return 0. OR in each mismatch and revert on any error.
                0x5f, 0x54, 0x60, 1, 0x18, 0x17,  // SLOAD(0) == 1
                0x5f, 0x51, 0x60, 42, 0x18, 0x17, // MLOAD(0) == 42
                0x60, 32, 0x51, 0x60, 2, 0x18, 0x17, // MLOAD(32) == 2
                0x60, 0x30, 0x57, 0,          // JUMPI to failure, otherwise STOP
                0x5b, 0x5f, 0x5f, 0xfd,       // 0x30: revert
                0x5b, 0x60, 2, 0x5f, 0x55,    // 0x34: child SSTORE(0, 2)
                0x5f, 0x54, 0x5f, 0x52,       // MSTORE(0, SLOAD(0))
                0x60, 32, 0x5f, 0xfd,         // REVERT with the child's word
            ];
            install(STORE, CODE);
            install(LOGGER, &[0x5f, 0x5f, 0xa0, 0]);
        }
        if case == Case::PushStackLimit {
            // Net growth of 32 words per lap. On lap 32 PUSH1 42 fills
            // slot 1023 and the previously successful PUSH1 0 must fault.
            let mut code = vec![0x5b]; // JUMPDEST at PC 0
            code.extend([0x5f; 31]);
            code.extend([0x60, 42, 0x60, 0, 0x56]);
            install(REVERTER, &code);
        }
        if let Case::Environment(distance) = case {
            // Store BLOCKHASH(number - distance) and BLOBHASH(0) separately.
            let mut code = vec![0x63];
            code.extend((BLOCK_NUMBER - distance).to_be_bytes());
            code.extend([0x40, 0x5f, 0x55, 0x5f, 0x49, 0x60, 1, 0x55, 0]);
            install(STORE, &code);
        }
        if matches!(case, Case::Messages | Case::Authorization) {
            install(LOGGER, &[0x5f, 0x5f, 0xa0, 0]);
            install(REVERTER, &[0x5f, 0x5f, 0xa0, 0x5f, 0x5f, 0xfd]);
        }
        before.insert(
            sender,
            TrieAccount {
                nonce: 5,
                balance: U256::from_limbs(word(10_000_000)),
                ..Default::default()
            },
        );
    }
    if case == Case::StorageReset {
        // Both destinations have no code and zero nonce. Supply only the old
        // storage root. Init must not need the preimages for either slot.
        let storage_root = storage_root_unhashed([
            (B256::ZERO, U256::from(340)),
            (B256::from(U256::from(1)), U256::from(19)),
        ]);
        for nonce in [5, 6] {
            before.insert(
                sender.create(nonce),
                TrieAccount {
                    balance: U256::from(37),
                    storage_root,
                    ..Default::default()
                },
            );
        }
    }
    let mut after = before.clone();
    let mut transactions = vec![];
    let mut receipts = vec![];
    let mut bloom = [0; 256];
    let mut used = 0u64;
    let mut blob_gas = 0u64;
    let mut withdrawals = vec![];
    if case != Case::Empty {
        if case != Case::FaultThenCall {
            after.get_mut(&BEACON).unwrap().storage_root =
                storage_root_unhashed([(B256::ZERO, U256::from_be_bytes(BEACON_ROOT))]);
        }
        let calls = if case == Case::FaultThenCall {
            vec![(Some(REVERTER), 100_000), (Some(LOGGER), 21_379)]
        } else if case == Case::InstructionGas {
            INSTRUCTION_GAS
                .map(|(to, gas, _)| (Some(to), 21_000 + gas))
                .to_vec()
        } else if case == Case::InstructionFetch {
            after.get_mut(&STORE).unwrap().storage_root = storage_root_unhashed([
                (B256::ZERO, U256::from_limbs(number(&FETCH_CODE[17..49]))),
                (
                    B256::from(U256::from(1)),
                    U256::from_limbs(number(&FETCH_CODE[..32])),
                ),
            ]);
            let branches = (3 + 8 + 1) + (2 + 3 + 3 + 3 + 10);
            let push_store = 3 + 2 + 22_100;
            let copy = 3 + 3 + 2 + 3 + 3 + 3; // includes one word of memory growth
            let load_store = 2 + 3 + 3 + 22_100;
            let gas = 21_000 + branches + push_store + copy + load_store + 3;
            vec![
                (Some(STORE), gas),
                (Some(REVERTER), 100_000),
                (Some(HIGH_JUMP), 100_000),
                (Some(PAST_END), 100_000),
            ]
        } else if case == Case::NestedRevert {
            after.get_mut(&STORE).unwrap().storage_root =
                storage_root_unhashed([(B256::ZERO, U256::from(1))]);
            // Cold set, one memory word, then warm self-CALL expanding to two.
            let parent = 18 + (5 + 22_100) + 11 + (17 + 100 + 3);
            // Warm dirty write and warm read. The child returns unused gas.
            let child = 18 + 1 + (5 + 100) + (2 + 100 + 8) + 5;
            let checks = (2 + 100 + 9) + 14 + 15 + 13;
            vec![
                (Some(STORE), 21_000 + parent + child + checks),
                (Some(LOGGER), 21_379),
            ]
        } else if case == Case::PushStackLimit {
            vec![(Some(REVERTER), 100_000)]
        } else if case == Case::Deployment {
            // The only STOP preimage is created by the first transaction.
            vec![(None, 53_274), (Some(sender.create(5)), 21_000)]
        } else if case == Case::StorageReset {
            // Two ten-byte init programs with a cold load, warm set and
            // empty RETURN or REVERT. Both use the fresh zero original.
            let gas = 53_000 + 160 + 2 + 2_100 + 20_000 + 14;
            vec![(None, gas), (None, gas)]
        } else if let Case::Environment(distance) = case {
            // An out-of-range lookup stores zero into an already zero slot.
            let store = if (1..=256).contains(&distance) {
                22_100
            } else {
                2_200
            };
            let used = 21_000 + 3 + 20 + 2 + store + 2 + 3 + 3 + 22_100;
            vec![
                (Some(STORE), used),
                (Some(Address::repeat_byte(0x99)), 21_000),
            ]
        } else if case == Case::Authorization {
            // Authorize the sender itself. Its designation must be readable
            // at admission of the very next envelope, despite the revert.
            let before_refund = 21_383 + 25_000;
            vec![
                (Some(REVERTER), before_refund - before_refund / 5),
                (Some(LOGGER), 21_379),
            ]
        } else {
            vec![
                (Some(LOGGER), 21_379),
                (Some(REVERTER), 21_383),
                (Some(LOGGER), 21_379),
            ]
        };
        for (i, (to, gas)) in calls.into_iter().enumerate() {
            let nonce = after[&sender].nonce;
            let success = if case == Case::InstructionGas {
                INSTRUCTION_GAS[i].2
            } else if case == Case::InstructionFetch {
                to == Some(STORE)
            } else {
                to != Some(REVERTER) && !(case == Case::StorageReset && i == 1)
            };
            let data: &[u8] = if case == Case::StorageReset {
                // SSTORE(0, SLOAD(0) + 1), then commit the first and revert the second.
                let exit = if success { 0xf3 } else { 0xfd };
                &[0x5f, 0x54, 0x60, 1, 1, 0x5f, 0x55, 0x5f, 0x5f, exit]
            } else if to.is_some() {
                &[]
            } else {
                &[0x60, 1, 0x5f, 0xf3]
            };
            let kind = if matches!(case, Case::Environment(_)) {
                [3, 0][i]
            } else if i == 0 && case == Case::Authorization {
                4
            } else {
                2
            };
            let limit = if case == Case::InstructionGas {
                gas
            } else {
                100_000
            };
            transactions.push(signed(&key, nonce, to, data, kind, limit));
            used += gas;
            let from = after.get_mut(&sender).unwrap();
            from.nonce += 1;
            if kind == 3 {
                blob_gas += 1 << 17;
                from.balance -= U256::from(1u64 << 17);
            }
            if kind == 4 {
                from.nonce += 1;
                from.code_hash = keccak256([&[0xef, 1, 0][..], LOGGER.as_slice()].concat());
            }
            from.balance -= U256::from(5 * gas + 7 * u64::from(success));
            after.entry(MINER).or_default().balance += U256::from(3 * gas);
            if success {
                let address = to.unwrap_or_else(|| sender.create(nonce));
                let dest = after.entry(address).or_default();
                dest.balance += U256::from(7u64);
                if to.is_none() {
                    dest.nonce = 1;
                    if case == Case::StorageReset {
                        dest.storage_root = storage_root_unhashed([(B256::ZERO, U256::from(1))]);
                    } else {
                        dest.code_hash = keccak256([0]);
                    }
                }
            }
            let mut bits = [0u8; 256];
            let mut logs = vec![];
            if to == Some(LOGGER) {
                for &pair in keccak256(LOGGER)[..6].as_chunks::<2>().0 {
                    let bit = u16::from_be_bytes(pair) as usize & 2047;
                    bits[255 - bit / 8] |= 1 << (bit % 8);
                }
                bloom = bits;
                logs.push(list(&[
                    encode(LOGGER.as_slice()),
                    list(&[]),
                    encode(&[][..]),
                ]));
            }
            receipts.push(typed(
                kind,
                &[
                    encode(success as u64),
                    encode(used),
                    encode(bits.as_slice()),
                    list(&logs),
                ],
            ));
        }
        for (i, amount) in [7u64, 17].into_iter().enumerate() {
            withdrawals.push(list(&[
                encode(10 + i),
                encode(356 + i),
                encode(sender.as_slice()),
                encode(amount),
            ]));
            after.get_mut(&sender).unwrap().balance += U256::from(amount * 1_000_000_000);
        }
    }
    let mut parent = Header::parent(&before);
    let mut headers = Vec::new();
    if let Case::Environment(distance @ 2..=256) = case {
        let mut ancestor = Header::parent(&before);
        for i in (2..=distance).rev() {
            ancestor.number = u64::from(BLOCK_NUMBER - i);
            ancestor.time = TIME - 12 * u64::from(i);
            let raw = ancestor.encode();
            ancestor.parent = keccak256(&raw);
            headers.push(raw);
        }
        parent.parent = ancestor.parent;
    }
    headers.push(parent.encode());
    if let Case::Environment(distance) = case {
        let mut slots = vec![(
            B256::from(U256::from(1)),
            U256::from_be_bytes(VERSIONED_HASH),
        )];
        if (1..=256).contains(&distance) {
            let oldest = keccak256(&headers[0]);
            slots.push((B256::ZERO, U256::from_be_bytes(oldest.0)));
        }
        after.get_mut(&STORE).unwrap().storage_root = storage_root_unhashed(slots);
    }
    let mut child = Header {
        parent: keccak256(headers.last().unwrap()),
        state: root(&after),
        number: parent.number + 1,
        time: TIME,
        transactions: ordered_trie_root_encoded(&transactions),
        receipts: ordered_trie_root_encoded(&receipts),
        used,
        blob_gas,
        bloom,
        withdrawals: ordered_trie_root_encoded(&withdrawals),
        requests: Sha256::digest(Sha256::digest([1, 42])).into(),
    };
    match alter {
        Alter::None => {}
        // Leave the queried hash and both public headers unchanged.
        Alter::History => headers.swap(127, 128),
        Alter::Transactions => child.transactions[0] ^= 1,
        Alter::Receipts => child.receipts[0] ^= 1,
        Alter::Gas => child.used += 1,
        Alter::BlobGas => child.blob_gas += 1 << 17,
        Alter::State => child.state[0] ^= 1,
        Alter::Bloom => child.bloom[0] ^= 1,
        Alter::Requests => child.requests[0] ^= 1,
        Alter::Withdrawals => child.withdrawals[0] ^= 1,
    }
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
    let raw = list(&[
        child.encode(),
        list(&encoded),
        list(&[]),
        list(&withdrawals),
    ]);
    let witness = ExecutionWitness {
        headers,
        state: nodes(&before),
        codes: codes.into_values().collect(),
    };
    Input::from_rlp(&raw, witness).unwrap()
}

fn execute(p: &BuiltProgram, case: Case, alter: Alter) {
    let input = fixture(case, alter);
    let public = block::statement(
        keccak256(input.witness.headers.last().unwrap()).0,
        keccak256(&input.header).0,
    );
    let (mut state, args) = input.seed().unwrap();
    let (rows, []) = witness::wg1(&mut state, &args);
    if case == Case::InstructionFetch {
        // No later opcode can consume the truncated immediate. Check the
        // final depth-zero stack word when the transaction closes instead.
        let close = witness::component_index(witness::id!(evm::workers::close_scratch));
        assert!(rows.iter().any(|r| {
            r.component == close && matches!(r.inputs(), [_, _, 0, _, 0x5b00, 0, 0, 0])
        }));
    }
    if case == Case::PushStackLimit {
        // A premature fault would give the same receipt. Require the last
        // legal PUSH to have written its marker at the top of the stack.
        let close = witness::component_index(witness::id!(evm::workers::close_scratch));
        assert!(rows.iter().any(|r| {
            r.component == close && matches!(r.inputs(), [_, _, 1023, _, 42, 0, 0, 0])
        }));
    }
    let w = checks::write(&rows, 2);
    assert_eq!(
        checks::balanced(p, &w, vec![public], vec![]),
        alter == Alter::None,
        "{case:?} {alter:?}"
    );
}

#[test]
fn signer_memo_matches_only_the_complete_recovery_call() {
    use evm::{
        Coordinator,
        transaction::{buffer, envelope},
    };
    use witness::CallMemo;

    fn decode(
        bytes: &[u8],
        tx: u64,
        step: u64,
        memo: Option<&mut CallMemo>,
    ) -> (Vec<witness::Instance>, [u64; 39]) {
        let mut state = Coordinator::default();
        let image = u64::from(state.supply_input(bytes.to_vec()));
        let len = bytes.len() as u64;
        let time = tx << 40;
        let open = [image, 0, len, 0, time | 2];
        let (_, []) = witness::wg1_at(&mut state, witness::id!(buffer::word), &open);
        let args = [image, len, 1, time | step, step];
        let target = witness::id!(envelope::decode);
        let mut rows = Vec::new();
        let out = match memo {
            Some(memo) => witness::wg0_at_into(&mut state, target, &args, &mut rows, memo),
            None => witness::wg1_at_into(&mut state, target, &args, &mut rows),
        };
        (rows, out)
    }

    checks::generated(|| {
        let input = fixture(Case::Messages, Alter::None);
        let raw = &input.transactions[0];
        let expected = decode(raw, 4, 3, None);
        let mut memo = CallMemo::new(witness::id!(evm::precompile::signature::recover));
        assert_eq!(decode(raw, 4, 3, Some(&mut memo)), expected);
        let key: [u64; 15] = memo.inputs().unwrap().try_into().unwrap();
        assert_eq!(memo.lookup(&key).unwrap().len(), 5);
        for i in 0..key.len() {
            let mut other = key;
            other[i] ^= 1;
            assert!(memo.lookup(&other).is_none(), "argument word {i}");
        }
        assert!(memo.lookup(&key[..14]).is_none());

        // Actual hits omit the recovery subtree and preserve every return
        // word, including the variable end step. Misses run the full subtree.
        let (rows, answer) = decode(raw, 4, 3, Some(&mut memo));
        assert!(rows.len() < expected.0.len());
        assert_eq!(answer, expected.1);
        for (bytes, tx, step) in [(raw, 5, 3), (raw, 4, 4), (&input.transactions[1], 4, 3)] {
            assert_eq!(
                decode(bytes, tx, step, Some(&mut memo)),
                decode(bytes, tx, step, None)
            );
        }
        assert_eq!(memo.inputs(), Some(key.as_slice()));
        assert_eq!(decode(raw, 4, 3, None), expected);
    });
}

#[test]
fn repeated_push_faults_only_after_filling_the_stack() {
    checks::generated(|| execute(&checks::build(), Case::PushStackLimit, Alter::None));
}

#[test]
fn instruction_fetch_uses_original_byte_offsets() {
    checks::generated(|| execute(&checks::build(), Case::InstructionFetch, Alter::None));
}

#[test]
fn repeated_push_and_taken_jump_charge_exact_gas() {
    checks::generated(|| execute(&checks::build(), Case::InstructionGas, Alter::None));
}

#[test]
fn transaction_workers_match_serial_discovery() {
    assert!(evm_block::execute(fixture(Case::Messages, Alter::None), 0).is_err());
    checks::generated(|| {
        for case in [
            Case::Empty,
            Case::FaultThenCall,
            Case::NestedRevert,
            Case::InstructionFetch,
            Case::InstructionGas,
            Case::Messages,
            Case::StorageReset,
            Case::Deployment,
            Case::Authorization,
            Case::Environment(256),
            Case::Requests,
            Case::BlobLimit,
            Case::Mainnet,
        ] {
            let input = fixture(case, Alter::None);
            if !matches!(case, Case::Empty | Case::Mainnet) {
                assert!(input.transactions.len() >= 2);
            }
            let (mut state, args) = input.seed().unwrap();
            let (rows, []) = witness::wg1(&mut state, &args);
            let serial = checks::write(&rows, 1);
            for workers in [2, 4] {
                let input = fixture(case, Alter::None);
                let parallel = evm_block::execute(input, workers).unwrap();
                assert!(
                    serial.components == parallel.components,
                    "{case:?} component layout"
                );
                assert!(
                    serial.images == parallel.images,
                    "{case:?} WG2 images with {workers} workers"
                );
            }
        }
    });
}

#[test]
fn stateless_execution() {
    checks::generated(|| {
        let p = checks::build();
        for case in [
            Case::Empty,
            Case::FaultThenCall,
            Case::NestedRevert,
            Case::Messages,
            Case::Deployment,
            Case::StorageReset,
            Case::System,
            Case::Requests,
            Case::Mainnet,
            Case::BlobLimit,
            Case::Authorization,
            Case::Environment(1),
            Case::Environment(2),
            Case::Environment(256),
            Case::Environment(257),
        ] {
            execute(&p, case, Alter::None);
        }
    });
}

#[test]
fn header_must_commit_to_execution() {
    checks::generated(|| {
        let p = checks::build();
        execute(&p, Case::Environment(256), Alter::History);
        for alter in [
            Alter::Transactions,
            Alter::Receipts,
            Alter::Gas,
            Alter::BlobGas,
            Alter::State,
            Alter::Bloom,
            Alter::Requests,
            Alter::Withdrawals,
        ] {
            execute(&p, Case::Messages, alter);
        }
    });
}

#[cfg(feature = "proof")]
#[test]
fn proof_binds_both_headers() {
    checks::generated(|| {
        let key = evm_block::Key::build().unwrap();
        let mut workspace = rcs::ProverWorkspace::default();
        let mut cache = evm_block::ImageCache::new(0);
        #[cfg(feature = "timings")]
        {
            let stats = serde_json::to_value(key.program_stats().unwrap()).unwrap();
            let components = stats["components"].as_array().unwrap();
            let sum = |field: &str| {
                components
                    .iter()
                    .map(|c| c[field].as_u64().unwrap())
                    .sum::<u64>()
            };
            for field in [
                "witness_bits",
                "io_bits",
                "boolean_targets",
                "field_targets",
            ] {
                assert_eq!(stats["total"][field], sum(field));
            }
            let unique = stats["total"]["vspark_ops"].as_u64().unwrap();
            assert!(unique > 0 && unique <= sum("vspark_ops"));
            let description = witness::vspark::PROGRAM.stats();
            assert!(description.total_bytes > description.dictionary_bytes);
            assert_eq!(stats["vspark_bytes"], description.total_bytes);
            assert_eq!(
                stats["vspark_dictionary_bytes"],
                description.dictionary_bytes
            );
            assert_eq!(stats["vspark_depth"], description.depth);
            let linear = &stats["linear_layer"];
            assert_eq!(
                linear["component_bits"],
                components.len().next_power_of_two().ilog2()
            );
            for field in ["support_rows", "support_columns", "nonzeros"] {
                assert!(linear[field].as_u64().unwrap() > 0);
            }
            for opening in ["point", "fresh"] {
                assert!(linear[opening]["products"].as_u64().unwrap() > 0);
                assert!(linear[opening]["sum_terms"].as_u64().unwrap() > 0);
            }
            let widths = stats["tuple_bits"].as_array().unwrap();
            assert_eq!(widths.len(), components.len());
            for (i, entry) in widths.iter().enumerate() {
                let [send, receive]: [Vec<usize>; 2] =
                    serde_json::from_value(entry.clone()).unwrap();
                let layout = &stats["layout"][i];
                assert_eq!(layout["slots"][0], send.len());
                assert_eq!(layout["slots"][1], receive.len());
                if layout["keccak"] == true {
                    assert_eq!(receive, [3328]);
                } else if layout["mul256"] == true {
                    assert_eq!(receive, [1152]);
                } else {
                    assert_eq!([send.as_slice(), receive.as_slice()], writer::TUPLE_BITS[i]);
                }
            }
        }
        for case in [
            Case::Messages,
            Case::FaultThenCall,
            Case::NestedRevert,
            Case::Mainnet,
            Case::BlobLimit,
            Case::Environment(256),
            Case::StorageReset,
        ] {
            let input = fixture(case, Alter::None);
            let mut parent = keccak256(input.witness.headers.last().unwrap()).0;
            let mut child = keccak256(&input.header).0;
            // Require the same complete proof across serial discovery, transaction
            // replay, and reuse of the prover workspace.
            let block = key.prove(parent, child, input, 1).unwrap();
            let wire = serde_json::to_vec(&block).unwrap();
            let reused = key
                .prove_with_buffers(
                    parent,
                    child,
                    fixture(case, Alter::None),
                    2,
                    Some(&mut workspace),
                    Some(&mut cache),
                )
                .unwrap();
            if case == Case::Messages {
                assert_eq!(cache.retained_bytes(), 0);
                cache = evm_block::ImageCache::new(usize::MAX);
            } else {
                assert!(cache.retained_bytes() > size_of::<writer::Witness>());
            }
            assert!(wire == serde_json::to_vec(&reused).unwrap());
            let mut proof: evm_block::BlockProof = serde_json::from_slice(&wire).unwrap();
            key.verify(parent, child, &proof).unwrap();
            parent[0] ^= 1;
            assert!(key.verify(parent, child, &proof).is_err());
            parent[0] ^= 1;
            child[31] ^= 1;
            assert!(key.verify(parent, child, &proof).is_err());
            child[31] ^= 1;
            proof.proof[0] ^= 1;
            assert!(key.verify(parent, child, &proof).is_err());
            proof.proof[0] ^= 1;
            proof.counts.fill(0);
            assert!(key.verify(parent, child, &proof).is_err());
        }
        assert!(workspace.scratch_bytes() > 0);

        // Invalid inputs before seeding preserve the last verified witness.
        let held = cache.retained_bytes();
        let mut invalid = fixture(Case::Messages, Alter::None);
        invalid.witness.headers.clear();
        assert!(
            key.prove_with_buffers([0; 32], [0; 32], invalid, 2, None, Some(&mut cache))
                .is_err()
        );
        assert_eq!(cache.retained_bytes(), held);

        // A malformed header passes the seed check, then fails discovery.
        let mut malformed = fixture(Case::Messages, Alter::None);
        malformed.header.clear();
        assert!(
            key.prove_with_buffers([0; 32], [0; 32], malformed, 2, None, Some(&mut cache))
                .is_err()
        );
        assert_eq!(cache.retained_bytes(), 0);
    });
}

fn recorded(raw: &[u8], json: &[u8], parent: B256, child: B256) -> Input {
    let mut witness = evm_block::decode_witness(json).unwrap();
    witness.codes.reverse();
    witness.state.reverse();
    let input = Input::from_rlp(raw, witness).unwrap();
    assert_eq!(keccak256(input.witness.headers.last().unwrap()), parent);
    assert_eq!(keccak256(&input.header), child);
    input
}

// Ethereum mainnet 26,709,514. One legacy transfer and 16 withdrawals.
// The opening includes just the parent, four system contracts and the
// union of the pre-state paths for seven accounts and eleven storage keys.
fn mainnet_fixture() -> Input {
    recorded(
        include_bytes!("data/26709514.rlp"),
        include_bytes!("data/26709514.json"),
        alloy_primitives::b256!("14b2a08dbe0bb58a485df8214987f17509aa41d5ac1bfa26bbb1e2ca565587ca"),
        alloy_primitives::b256!("86adbd05a6b25c34f47d07b0c7712b4c7d89a01da0f019fd02505ae700a9fc4f"),
    )
}

// Constructed with execution-specs BPO2 at a7c0f8f66608c9c4d0f0a77a03abfdb3754adb58.
// At the activation timestamp, four signed type 3 envelopes use 6+6+6+3
// blobs. The reserve rule raises excess from 24,000,000 to 24,305,834.
fn blob_limit_fixture() -> Input {
    recorded(
        include_bytes!("data/blob-limit.rlp"),
        include_bytes!("data/blob-limit.json"),
        alloy_primitives::b256!("d56006843b38dbd93a531678caf388e7cfc3ac781fb97e17ff6ac79c3ec26ac3"),
        alloy_primitives::b256!("c77ab212cf7fd454ef84a6d5db351fec0d745f4037becd04585f29285838b907"),
    )
}

// Ethereum execution-specs Osaka at a7c0f8f66608c9c4d0f0a77a03abfdb3754adb58
// computed the commitments. Three signed type 1 calls enqueue a withdrawal,
// enqueue a consolidation, and emit a synthetic deposit event. The withdrawal
// call also includes a storage access list. No post-state nodes are supplied.
fn request_fixture() -> Input {
    recorded(
        include_bytes!("data/requests.rlp"),
        include_bytes!("data/requests.json"),
        alloy_primitives::b256!("66addafd2a96c824dee60b8077b57846097c8a308097527ce06981e8366b0209"),
        alloy_primitives::b256!("3695648739c4d3b10d37c5237cafcae2383758ece566939c85800f60814d8295"),
    )
}

#[test]
fn reject_malformed_block_inputs() {
    let load = || evm_block::decode_witness(include_bytes!("data/requests.json")).unwrap();
    let raw = include_bytes!("data/requests.rlp");
    let mut extra = raw.to_vec();
    extra.push(0x80);
    assert!(Input::from_rlp(&extra, load()).is_err());
    let mut input = Input::from_rlp(raw, load()).unwrap();
    input.witness.headers.clear();
    assert!(input.seed().is_err());
    let mut input = request_fixture();
    input.witness.headers = vec![input.witness.headers.pop().unwrap(); 257];
    assert!(input.seed().is_err());
    let input = request_fixture();
    let empty = list(&[]);
    let uncles = list(&[
        input.header.clone(),
        empty.clone(),
        list(&[input.header]),
        empty,
    ]);
    assert!(Input::from_rlp(&uncles, load()).is_err());
    assert!(evm_block::decode_witness(br#"{"codes":["0xgg"],"headers":[],"state":[]}"#).is_err());
}

/// Run the standard predeploys, with a nonempty history ring and withdrawal
/// excess. The parent hash overwrites one slot, and the excess is cleared.
fn system_fixture() -> Input {
    use alloy_eips::{
        eip2935::HISTORY_STORAGE_CODE, eip4788::BEACON_ROOTS_CODE,
        eip7002::WITHDRAWAL_REQUEST_PREDEPLOY_CODE, eip7251::CONSOLIDATION_REQUEST_PREDEPLOY_CODE,
    };
    let mut before = World::new();
    let mut codes = vec![];
    for (address, code) in [
        (BEACON, &BEACON_ROOTS_CODE),
        (HISTORY, &HISTORY_STORAGE_CODE),
        (WITHDRAW, &WITHDRAWAL_REQUEST_PREDEPLOY_CODE),
        (CONSOLIDATE, &CONSOLIDATION_REQUEST_PREDEPLOY_CODE),
    ] {
        codes.push(code.to_vec());
        before.insert(
            address,
            TrieAccount {
                nonce: 1,
                code_hash: keccak256(code),
                ..Default::default()
            },
        );
    }
    let slot = |index: u64| B256::from(U256::from(index));
    let index = 23_000_000 % 8191;
    let mut state = Vec::new();
    for (address, key, value) in [(HISTORY, index, 1337u64), (WITHDRAW, 0, 2)] {
        let hash = storage_root_unhashed([(slot(key), U256::from(value))]);
        before.get_mut(&address).unwrap().storage_root = hash;
        state.extend(openings(
            vec![(keccak256(slot(key)), encode(value))],
            number(hash.as_slice()),
        ));
    }
    state.extend(nodes(&before));
    let parent = Header::parent(&before);
    let hash = keccak256(parent.encode());
    let mut after = before;
    let timestamp = TIME % 8191;
    after.get_mut(&BEACON).unwrap().storage_root = storage_root_unhashed([
        (slot(timestamp), U256::from(TIME)),
        (slot(timestamp + 8191), U256::from_be_bytes(BEACON_ROOT)),
    ]);
    after.get_mut(&HISTORY).unwrap().storage_root =
        storage_root_unhashed([(slot(index), U256::from_be_bytes(hash.0))]);
    after.get_mut(&WITHDRAW).unwrap().storage_root = EMPTY_ROOT_HASH;
    let child = Header {
        parent: hash,
        number: parent.number + 1,
        time: TIME,
        used: 0,
        ..Header::parent(&after)
    };
    let raw = list(&[child.encode(), list(&[]), list(&[]), list(&[])]);
    Input::from_rlp(
        &raw,
        ExecutionWitness {
            headers: vec![parent.encode()],
            codes,
            state,
        },
    )
    .unwrap()
}
