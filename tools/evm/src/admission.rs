//! Derive ordinary admitted-message inputs from a signed block and saved native
//! phase advice. These values are candidate component inputs: actual component
//! execution, resource closure and proof verification remain mandatory.
//!
//! Raw CREATE callbacks do not define the existing logical nonce-paid CREATE
//! boundary. That case is rejected here without changing a circuit predicate.
use crate::{db::trie_operation, input::LinkedHistory};
use alloy_consensus::{transaction::SignerRecoverable, Block, Transaction, TxEnvelope};
use alloy_eips::Encodable2718;
use alloy_evm::EvmEnv;
use alloy_primitives::{keccak256, Address, Bytes, B256, KECCAK256_EMPTY, U256};
use alloy_rpc_types_debug::ExecutionWitness;
use alloy_trie::nodes::TrieNode;
use anyhow::{bail, ensure, Context, Result};
use rcs::programs::evm::{
    admitted_message::{
        self, AdmittedMessage, BlockHash, ImmutableInput, MessageEnvironment, MessageKind, WarmSlot,
    },
    root_public::{PublicClaims, PublicEvent, PublicSummary},
    witness::{
        provider::{AccountInput, AccountValue, AuxiliaryValue, ProviderInput, SlotValue},
        root::CodeImage,
    },
};
use reth_chainspec::{EthChainSpec, MAINNET};
use revm::primitives::hardfork::SpecId;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use tries::{zeth::SparseState, StatelessTrie};

/// Fresh public identities chosen by the block WG allocator, not by native
/// frame numbers. No message count, block number or selected address is fixed.
pub struct MessageIdentity {
    pub run: u64,
    pub generation: u64,
    pub initial_clock: u64,
    pub input_owner: u64,
    pub input_offset: u64,
}

/// Literal native journal facts. They do not assign RCS lifecycle bits or their
/// timestamps. A missing journal entry is None, never an inferred false flag.
#[derive(Clone, Debug, Serialize)]
pub struct JournalFlags {
    pub touched: bool,
    pub created: bool,
    pub selfdestructed: bool,
    pub loaded_as_not_existing: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct LifecycleFacts {
    pub address: [u64; 3],
    pub before_journal: Option<JournalFlags>,
    pub after_journal: Option<JournalFlags>,
}
#[derive(Clone, Debug, Serialize)]
pub struct NativeCall {
    /// Diagnostic native-advice identity, never a circuit owner or receipt ID.
    pub host_frame: u64,
    pub address: [u64; 3],
    pub gas_in: u64,
    pub gas_out: u64,
    pub input: Vec<u8>,
    pub output: Vec<u8>,
    pub result: String,
}
pub struct ExtractedMessage {
    pub admission: AdmittedMessage,
    pub expected: PublicClaims,
    pub provider_input: ProviderInput,
    pub final_auxiliary: FinalAuxiliary,
    pub lifecycle: Vec<LifecycleFacts>,
    pub code_images: Vec<CodeImage>,
    pub output: Vec<u8>,
    pub log_data: Vec<Vec<u8>>,
    /// Exact saved events for the lifecycle coordinator, not replacement
    /// component visits or authoritative native receipts.
    pub lifecycle_events: Vec<Value>,
    pub native_calls: Vec<NativeCall>,
}

/// One canonical pool shared by the whole block. Preparing a phase clones Bytes
/// references transiently; no per-message node-pool file or scalar fixture is
/// required. A missing trie node/code remains an error.
pub struct AdmissionBlock<'a> {
    block: &'a Block<TxEnvelope>,
    input_sha256: String,
    nodes: BTreeMap<[u64; 4], Vec<u8>>,
    codes: BTreeMap<B256, Bytes>,
    block_hashes: BTreeMap<u64, B256>,
    blob_base_fee: U256,
}

fn word(value: U256) -> [u64; 4] {
    value.into_limbs()
}
fn digest(value: B256) -> [u64; 4] {
    word(U256::from_be_slice(value.as_slice()))
}
fn address(value: Address) -> [u64; 3] {
    let limbs = word(U256::from_be_slice(value.as_slice()));
    [limbs[0], limbs[1], limbs[2]]
}
fn field<T: serde::de::DeserializeOwned>(value: &Value, key: &str) -> Result<T> {
    serde_json::from_value(
        value
            .get(key)
            .with_context(|| format!("missing {key}"))?
            .clone(),
    )
    .with_context(|| format!("invalid {key}"))
}
fn uint(value: &Value) -> Result<U256> {
    if let Some(n) = value.as_u64() {
        return Ok(U256::from(n));
    }
    let text = value.as_str().context("expected unsigned integer")?;
    let (digits, radix) = text.strip_prefix("0x").map_or((text, 10), |s| (s, 16));
    U256::from_str_radix(digits, radix).context("invalid unsigned integer")
}
fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value]> {
    Ok(value
        .get(key)
        .and_then(Value::as_array)
        .with_context(|| format!("missing {key} array"))?)
}
fn object<'a>(value: &'a Value, key: &str) -> Result<&'a serde_json::Map<String, Value>> {
    value
        .get(key)
        .and_then(Value::as_object)
        .with_context(|| format!("missing {key} object"))
}
fn one<'a>(rows: impl Iterator<Item = &'a Value>, what: &str) -> Result<&'a Value> {
    let mut rows = rows;
    let result = rows.next().with_context(|| format!("missing {what}"))?;
    ensure!(rows.next().is_none(), "duplicate {what}");
    Ok(result)
}
fn code(codes: &mut BTreeMap<B256, Bytes>, hash: B256, bytes: Bytes) -> Result<()> {
    ensure!(keccak256(&bytes) == hash, "code bytes/hash differ");
    if let Some(old) = codes.get(&hash) {
        ensure!(*old == bytes, "conflicting same-hash code bytes");
    } else {
        codes.insert(hash, bytes);
    }
    Ok(())
}

impl<'a> AdmissionBlock<'a> {
    pub fn new(
        block: &'a Block<TxEnvelope>,
        witness: &ExecutionWitness,
        history: &LinkedHistory,
        input_sha256: &str,
        pool: &Value,
    ) -> Result<Self> {
        ensure!(
            input_sha256.len() == 64
                && input_sha256
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
            "input SHA256 syntax"
        );
        ensure!(
            pool["schema_version"] == 1 && pool["block_input_sha256"] == input_sha256,
            "phase pool input identity differs"
        );
        ensure!(
            block.header.block_access_list_hash.is_none() && block.header.slot_number.is_none(),
            "later-fork header outside the mainnet Osaka profile"
        );
        let (_, block_hashes) = history.clone().for_header(&block.header)?;
        let original = witness
            .state
            .iter()
            .map(|raw| (keccak256(raw), raw))
            .collect::<BTreeMap<_, _>>();
        let mut nodes = BTreeMap::new();
        let mut seen_original = BTreeSet::new();
        for (hash, node) in object(pool, "nodes")? {
            let hash: B256 = hash.parse().context("node hash syntax")?;
            let raw: Bytes = field(node, "rlp")?;
            ensure!(keccak256(&raw) == hash, "node preimage/hash differ");
            let _: TrieNode =
                trie_operation("ADMISSION_POOL_RLP", || alloy_rlp::decode_exact(&raw))?;
            let is_original = original.get(&hash);
            ensure!(
                field::<bool>(node, "original_input")? == is_original.is_some(),
                "node provenance differs"
            );
            if let Some(old) = is_original {
                ensure!(**old == raw, "original node bytes differ");
                seen_original.insert(hash);
            }
            ensure!(
                nodes.insert(digest(hash), raw.to_vec()).is_none(),
                "duplicate canonical node hash"
            );
        }
        ensure!(
            seen_original.len() == original.len(),
            "shared pool omits an original node"
        );
        let mut codes = BTreeMap::new();
        for bytes in &witness.codes {
            code(&mut codes, keccak256(bytes), bytes.clone())?;
        }
        code(&mut codes, KECCAK256_EMPTY, Bytes::new())?;
        let chain = MAINNET.clone();
        let params = chain
            .blob_params_at_timestamp(block.header.timestamp)
            .context("mainnet blob schedule missing")?;
        let env: EvmEnv = EvmEnv::for_eth_block(&block.header, chain.as_ref(), 1, Some(params));
        ensure!(
            env.cfg_env.spec == SpecId::OSAKA,
            "admission profile is mainnet Osaka only"
        );
        let blob_base_fee = U256::from(
            env.block_env
                .blob_excess_gas_and_price
                .context("Osaka blob price missing")?
                .blob_gasprice,
        );
        Ok(Self {
            block,
            input_sha256: input_sha256.into(),
            nodes,
            codes,
            block_hashes,
            blob_base_fee,
        })
    }

    pub fn node_preimages(&self) -> &BTreeMap<[u64; 4], Vec<u8>> {
        &self.nodes
    }

    /// Extract only an ordinary root CALL. The saved root event supplies exact
    /// execution gas after the native transaction prelude, not gasLimit minus
    /// a locally reconstructed intrinsic/authorization/floor formula.
    pub fn extract(
        &self,
        index: usize,
        transaction: &Value,
        resources: Option<&Value>,
        identity: MessageIdentity,
    ) -> Result<ExtractedMessage> {
        let signed = self
            .block
            .body
            .transactions
            .get(index)
            .context("transaction index outside block")?;
        let raw = signed.encoded_2718();
        let hash = keccak256(&raw);
        ensure!(
            transaction["index"].as_u64() == Some(u64::try_from(index)?)
                && field::<B256>(transaction, "hash")? == hash,
            "transaction advice identity differs"
        );
        ensure!(
            field::<Bytes>(transaction, "raw_signed_transaction")?.as_ref() == raw.as_slice(),
            "signed transaction bytes differ"
        );
        let caller = signed
            .clone()
            .try_into_recovered()
            .context("checked transaction signer recovery")?
            .signer();
        ensure!(
            field::<Address>(transaction, "recovered_sender")? == caller,
            "recorded signer differs"
        );
        let Some(target) = signed.to() else {
            bail!("root CREATE requires an explicit authenticated logical nonce-paid boundary; raw pre-create callback is insufficient");
        };
        let trace = transaction.get("trace").context("missing native trace")?;
        ensure!(
            trace["root_phase_state_complete"] == true && trace["root_creation"] == false,
            "ordinary root phase pair missing"
        );
        let calls = array(trace, "calls")?;
        let start = one(
            calls
                .iter()
                .filter(|e| e["event"] == "call" && e["parent_host_frame_id"].is_null()),
            "root call",
        )?;
        let frame: u64 = field(start, "host_frame_id")?;
        let end = one(
            calls
                .iter()
                .filter(|e| e["event"] == "call_end" && e["host_frame_id"].as_u64() == Some(frame)),
            "root call end",
        )?;
        ensure!(
            field::<Address>(start, "caller")? == caller
                && field::<Address>(start, "storage_address")? == target
                && field::<Address>(start, "code_address")? == target,
            "root caller/target differs from signed transaction"
        );
        ensure!(
            start["scheme"] == "Call" && start["is_static"] == false,
            "root call kind differs"
        );
        ensure!(
            field::<Bytes>(start, "input")?.as_ref() == signed.input().as_ref()
                && uint(&start["apparent_value"])? == signed.value()
                && uint(&start["transfer_value"])? == signed.value(),
            "root input/value differs from signed transaction"
        );
        let gas: u64 = field(start, "gas_limit")?;
        ensure!(
            gas <= signed.gas_limit() && gas < 1 << 32,
            "root execution gas outside admitted profile"
        );
        let stages = array(trace, "root_stages")?;
        let before = one(
            stages
                .iter()
                .filter(|s| s["message_state_role"] == "before_value_transfer"),
            "before-call phase",
        )?;
        let after = one(
            stages
                .iter()
                .filter(|s| s["message_state_role"] == "after_message_before_fees"),
            "after-call phase",
        )?;
        ensure!(before["stage"] == "after_pre_execution_and_initial_target_load_before_root_frame_checkpoint_and_value_transfer" && after["stage"] == "after_root_frame_commit_or_revert_before_last_frame_and_transaction_post_execution", "root callback stage contract differs");
        let old_root = phase_root(before)?;
        let new_root = phase_root(after)?;
        ensure!(
            field::<Address>(before, "preloaded_coinbase")? == self.block.header.beneficiary,
            "native initial coinbase differs from the block"
        );
        ensure!(
            array(before, "transient_storage")?.is_empty()
                && uint(&before["transient_absent_value"])? == U256::ZERO,
            "ordinary message starts with nonzero transient state"
        );

        let mut keys = BTreeMap::<Address, BTreeSet<U256>>::new();
        let mut codes = self.codes.clone();
        for stage in stages {
            for (owner, account) in object(stage, "accounts")? {
                let owner = owner.parse::<Address>().context("phase account address")?;
                let slots = keys.entry(owner).or_default();
                for slot in object(account, "storage")?.keys() {
                    slots.insert(uint(&Value::String(slot.clone()))?);
                }
                if !account["loaded_code_bytes"].is_null() {
                    code(
                        &mut codes,
                        field(account, "code_hash")?,
                        field(account, "loaded_code_bytes")?,
                    )?;
                }
            }
        }
        keys.entry(caller).or_default();
        // An actual native call can intentionally omit account-property reads.
        // Do not demand an otherwise-unused MPT exclusion for that address.
        if start["native"] != true {
            keys.entry(target).or_default();
        }
        for event in calls {
            if event["event"] == "call" {
                if event["native"] != true {
                    for name in ["caller", "storage_address", "code_address"] {
                        keys.entry(field(event, name)?).or_default();
                    }
                }
                let hash: B256 = field(event, "known_executed_code_hash")?;
                code(&mut codes, hash, field(event, "known_executed_code_bytes")?)?;
                if !event["designation_target_at_code_address"].is_null() {
                    keys.entry(field(event, "designation_target_at_code_address")?)
                        .or_default();
                }
            } else if event["event"] == "create_end" && !event["address"].is_null() {
                keys.entry(field(event, "address")?).or_default();
            }
        }
        if let Some(resources) = resources {
            ensure!(
                resources["schema_version"] == 1
                    && resources["block_input_sha256"] == self.input_sha256
                    && resources["transaction_index"].as_u64() == Some(u64::try_from(index)?)
                    && field::<B256>(resources, "transaction_hash")? == hash,
                "resource advice identity differs"
            );
            // Partial resource capture is permitted: this supplements the full
            // phase journal inventory and never licenses an absent scalar.
            for event in array(resources, "records")? {
                if event["event"] != "resource_step" {
                    continue;
                }
                if event["storage"]["access_observed"] == true {
                    let storage = &event["storage"];
                    keys.entry(field(storage, "address")?)
                        .or_default()
                        .insert(uint(&storage["key"])?);
                }
                for account in array(event, "accounts")? {
                    if !account["before"].is_null() || !account["after"].is_null() {
                        keys.entry(field(account, "address")?).or_default();
                    }
                }
            }
        }
        let before_trie = self.phase(old_root)?;
        let after_trie = self.phase(new_root)?;
        let mut accounts = Vec::with_capacity(keys.len());
        let mut lifecycle = Vec::with_capacity(keys.len());
        let mut required_codes = BTreeSet::new();
        for (owner, slots) in keys {
            let p = read_account(&before_trie, owner)?;
            let q = read_account(&after_trie, owner)?;
            check_phase_value(before, owner, &p)?;
            check_phase_value(after, owner, &q)?;
            let mut values = Vec::with_capacity(slots.len());
            for slot in slots {
                let pv = read_slot(&before_trie, owner, slot, p.is_some())?;
                let qv = read_slot(&after_trie, owner, slot, q.is_some())?;
                check_phase_slot(before, owner, slot, pv)?;
                check_phase_slot(after, owner, slot, qv)?;
                values.push(SlotValue {
                    key: word(slot),
                    before: word(pv),
                    after: word(qv),
                });
            }
            for a in [&p, &q].into_iter().flatten() {
                required_codes.insert(B256::from(
                    U256::from_limbs(a.code_hash).to_be_bytes::<32>(),
                ));
            }
            lifecycle.push(LifecycleFacts {
                address: address(owner),
                before_journal: flags(before, owner)?,
                after_journal: flags(after, owner)?,
            });
            accounts.push(AccountInput {
                address: address(owner),
                before: p,
                after: q,
                slots: values,
            });
        }
        // Code actually selected through a delegation is distinct from the
        // designation account's own bytes and must have its own real image.
        for event in calls.iter().filter(|e| e["event"] == "call") {
            required_codes.insert(field(event, "known_executed_code_hash")?);
        }
        let code_images = required_codes
            .into_iter()
            .filter(|hash| *hash != KECCAK256_EMPTY)
            .map(|hash| {
                let bytes = codes
                    .get(&hash)
                    .with_context(|| format!("missing actual code preimage {hash}"))?;
                Ok(CodeImage {
                    digest: digest(hash),
                    bytes: bytes.to_vec(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let (warm_accounts, warm_slots) = warmth(before)?;
        ensure!(
            warm_accounts.contains(&address(caller)) && warm_accounts.contains(&address(target)),
            "root sender/target initial warmth missing"
        );
        if let Some(access) = signed.access_list() {
            for entry in &access.0 {
                ensure!(
                    warm_accounts.contains(&address(entry.address)),
                    "signed access-list account is not initially warm"
                );
                for key in &entry.storage_keys {
                    ensure!(
                        warm_slots
                            .iter()
                            .any(|slot| slot.owner == address(entry.address)
                                && slot.slot == digest(*key)),
                        "signed access-list slot is not initially warm"
                    );
                }
            }
        }
        let header = &self.block.header;
        let admission = AdmittedMessage {
            run: identity.run,
            generation: identity.generation,
            initial_clock: identity.initial_clock,
            kind: MessageKind::Call,
            caller: address(caller),
            target: address(target),
            value: word(signed.value()),
            gas,
            input: ImmutableInput {
                owner: identity.input_owner,
                offset: identity.input_offset,
                bytes: signed.input().to_vec(),
            },
            environment: MessageEnvironment {
                gas_price: word(U256::from(
                    signed.effective_gas_price(header.base_fee_per_gas),
                )),
                coinbase: address(header.beneficiary),
                timestamp: word(U256::from(header.timestamp)),
                block_number: word(U256::from(header.number)),
                previous_randao: digest(header.mix_hash),
                gas_limit: word(U256::from(header.gas_limit)),
                chain_id: word(U256::from(1)),
                base_fee: word(U256::from(
                    header.base_fee_per_gas.context("Osaka base fee missing")?,
                )),
                blob_base_fee: word(self.blob_base_fee),
                block_hashes: self
                    .block_hashes
                    .iter()
                    .map(|(&number, &hash)| BlockHash {
                        number: word(U256::from(number)),
                        hash: digest(hash),
                    })
                    .collect(),
                blob_hashes: signed
                    .blob_versioned_hashes()
                    .unwrap_or(&[])
                    .iter()
                    .copied()
                    .map(digest)
                    .collect(),
            },
            warm_accounts,
            warm_slots,
        };
        admitted_message::normalize(&admission)?;
        let (expected, output, log_data) = public_result(transaction, end)?;
        let final_auxiliary = FinalAuxiliary::new(after)?;
        let auxiliary = final_auxiliary.inventory(&accounts, trace, resources)?;
        let lifecycle_events = calls
            .iter()
            .filter(|e| e["event"] == "create" || e["event"] == "create_end")
            .cloned()
            .collect();
        let native_calls = native_calls(calls)?;
        let provider_input = ProviderInput {
            old_root: digest(old_root),
            new_root: digest(new_root),
            accounts,
            auxiliary,
        };
        Ok(ExtractedMessage {
            admission,
            expected,
            provider_input,
            final_auxiliary,
            lifecycle,
            code_images,
            output,
            log_data,
            lifecycle_events,
            native_calls,
        })
    }

    fn phase(&self, root: B256) -> Result<SparseState> {
        let witness = ExecutionWitness {
            state: self.nodes.values().cloned().map(Bytes::from).collect(),
            ..Default::default()
        };
        Ok(trie_operation("ADMISSION_PHASE_TRIE", || SparseState::new(&witness, root))?.0)
    }
}

fn phase_root(stage: &Value) -> Result<B256> {
    ensure!(
        stage["standalone_authenticated_state_root"] == true && stage["rcs_authority"] == false,
        "missing native authenticated phase root"
    );
    field(
        stage
            .get("authenticated_state")
            .context("missing authenticated state")?,
        "state_root",
    )
}
fn read_account(trie: &SparseState, owner: Address) -> Result<Option<AccountValue>> {
    Ok(
        trie_operation("ADMISSION_ACCOUNT", || trie.account(owner))?.map(|a| AccountValue {
            nonce: a.nonce,
            balance: word(a.balance),
            code_hash: digest(a.code_hash),
            storage_root: digest(a.storage_root),
        }),
    )
}
fn read_slot(trie: &SparseState, owner: Address, key: U256, exists: bool) -> Result<U256> {
    if !exists {
        return Ok(U256::ZERO);
    } // Proven account exclusion, not a cache miss.
    Ok(trie_operation("ADMISSION_STORAGE", || {
        trie.storage(owner, key)
    })?)
}
fn recorded_account<'a>(stage: &'a Value, owner: Address) -> Result<Option<&'a Value>> {
    Ok(object(
        &stage["authenticated_state"],
        "authenticated_account_values",
    )?
    .get(&format!("{owner:#x}")))
}
fn check_phase_value(stage: &Value, owner: Address, actual: &Option<AccountValue>) -> Result<()> {
    if let Some(recorded) = recorded_account(stage, owner)? {
        ensure!(
            field::<bool>(recorded, "exists")? == actual.is_some(),
            "recorded phase existence differs from MPT"
        );
        if let Some(a) = actual {
            ensure!(
                field::<u64>(recorded, "nonce")? == a.nonce
                    && word(uint(&recorded["balance"])?) == a.balance
                    && digest(field(recorded, "code_hash")?) == a.code_hash
                    && digest(field(recorded, "storage_root")?) == a.storage_root,
                "recorded phase account differs from MPT"
            );
        }
    }
    Ok(())
}
fn check_phase_slot(stage: &Value, owner: Address, slot: U256, actual: U256) -> Result<()> {
    if let Some(account) = recorded_account(stage, owner)? {
        if let Some(value) = object(account, "storage_values")?.get(&format!("0x{slot:064x}")) {
            ensure!(
                uint(value)? == actual,
                "recorded phase slot differs from MPT"
            );
        }
    }
    Ok(())
}
fn flags(stage: &Value, owner: Address) -> Result<Option<JournalFlags>> {
    object(stage, "accounts")?
        .get(&format!("{owner:#x}"))
        .map(|a| {
            Ok(JournalFlags {
                touched: field(a, "touched")?,
                created: field(a, "created")?,
                selfdestructed: field(a, "selfdestructed")?,
                loaded_as_not_existing: field(a, "loaded_as_not_existing")?,
            })
        })
        .transpose()
}
fn warmth(stage: &Value) -> Result<(Vec<[u64; 3]>, Vec<WarmSlot>)> {
    let mut accounts = BTreeSet::<Address>::new();
    let mut slots = BTreeSet::<(Address, U256)>::new();
    for value in array(stage, "preloaded_precompile_addresses")? {
        accounts.insert(serde_json::from_value(value.clone())?);
    }
    accounts.insert(field(stage, "preloaded_coinbase")?);
    for (owner, keys) in object(stage, "preloaded_access_list")? {
        let owner: Address = owner.parse()?;
        accounts.insert(owner);
        for key in keys.as_array().context("preloaded storage-key array")? {
            slots.insert((owner, uint(key)?));
        }
    }
    for (owner, account) in object(stage, "accounts")? {
        let owner: Address = owner.parse()?;
        if !field::<bool>(account, "cold")? {
            accounts.insert(owner);
        }
        for (slot, value) in object(account, "storage")? {
            if !field::<bool>(value, "cold")? {
                slots.insert((owner, uint(&Value::String(slot.clone()))?));
            }
        }
    }
    Ok((
        accounts.into_iter().map(address).collect(),
        slots
            .into_iter()
            .map(|(owner, slot)| WarmSlot {
                owner: address(owner),
                slot: word(slot),
            })
            .collect(),
    ))
}

/// Complete native Q transient map plus explicit final warm/cold entries. A
/// transient-map exclusion means zero by the saved journal contract. Missing
/// final account/slot warmth does not mean cold and is returned as an error.
pub struct FinalAuxiliary {
    warmth: BTreeMap<(u64, [u64; 3], [u64; 4]), [u64; 4]>,
    transient: BTreeMap<([u64; 3], [u64; 4]), [u64; 4]>,
}
impl FinalAuxiliary {
    fn new(stage: &Value) -> Result<Self> {
        ensure!(
            uint(&stage["transient_absent_value"])? == U256::ZERO,
            "transient absence contract missing"
        );
        let (warm_accounts, warm_slots) = warmth(stage)?;
        let mut values = BTreeMap::new();
        for owner in warm_accounts {
            values.insert((14, owner, [0; 4]), [1, 0, 0, 0]);
        }
        for slot in warm_slots {
            values.insert((13, slot.owner, slot.slot), [1, 0, 0, 0]);
        }
        for (owner, a) in object(stage, "accounts")? {
            let owner = address(owner.parse()?);
            let value = [u64::from(!field::<bool>(a, "cold")?), 0, 0, 0];
            if let Some(old) = values.insert((14, owner, [0; 4]), value) {
                ensure!(old == value, "final preloaded/account warmth conflict");
            }
            for (key, s) in object(a, "storage")? {
                let key = word(uint(&Value::String(key.clone()))?);
                let value = [u64::from(!field::<bool>(s, "cold")?), 0, 0, 0];
                if let Some(old) = values.insert((13, owner, key), value) {
                    ensure!(old == value, "final preloaded/slot warmth conflict");
                }
            }
        }
        let mut transient = BTreeMap::new();
        for row in array(stage, "transient_storage")? {
            let owner = address(field(row, "address")?);
            let key = word(uint(&row["key"])?);
            let value = word(uint(&row["current"])?);
            ensure!(
                transient.insert((owner, key), value).is_none(),
                "duplicate final transient slot"
            );
        }
        Ok(Self {
            warmth: values,
            transient,
        })
    }

    pub fn lookup(&self, namespace: u64, owner: [u64; 3], key: [u64; 4]) -> Result<AuxiliaryValue> {
        ensure!(
            owner[2] <= u64::from(u32::MAX),
            "auxiliary owner exceeds160 bits"
        );
        let value = match namespace {
            12 => self.transient.get(&(owner, key)).copied().unwrap_or([0; 4]),
            13 | 14 => *self.warmth.get(&(namespace, owner, key)).with_context(|| {
                format!("unobserved final warmth {namespace}/{owner:?}/{key:?}")
            })?,
            _ => bail!("unsupported final auxiliary namespace {namespace}"),
        };
        Ok(AuxiliaryValue {
            namespace,
            owner,
            key,
            value,
        })
    }

    fn inventory(
        &self,
        accounts: &[AccountInput],
        trace: &Value,
        resources: Option<&Value>,
    ) -> Result<Vec<AuxiliaryValue>> {
        let mut keys = self.warmth.keys().copied().collect::<BTreeSet<_>>();
        keys.extend(self.transient.keys().map(|(owner, key)| (12, *owner, *key)));
        for account in accounts {
            keys.insert((14, account.address, [0; 4]));
            keys.extend(
                account
                    .slots
                    .iter()
                    .map(|slot| (13, account.address, slot.key)),
            );
        }
        if let Some(resources) = resources {
            for event in array(resources, "records")? {
                let t = &event["transient_storage"];
                if !t.is_null() && t["access_observed"] == true {
                    keys.insert((12, address(field(t, "address")?), word(uint(&t["key"])?)));
                }
            }
        }
        // These observed keys supplement the complete Q map. Capped opcode
        // capture is not an admission condition; later real component accesses
        // can use lookup() against the same explicit transient-state contract.
        for step in array(trace, "steps")? {
            if matches!(step["opcode"].as_str(), Some("0x5c" | "0x5d")) {
                if let Some(key) = array(step, "top17_stack")?.first() {
                    keys.insert((
                        12,
                        address(field(step, "storage_address")?),
                        word(uint(key)?),
                    ));
                }
            }
        }
        keys.into_iter()
            .map(|(namespace, owner, key)| self.lookup(namespace, owner, key))
            .collect()
    }
}

fn native_calls(calls: &[Value]) -> Result<Vec<NativeCall>> {
    calls
        .iter()
        .filter(|event| event["event"] == "call" && event["native"] == true)
        .map(|event| {
            let host_frame: u64 = field(event, "host_frame_id")?;
            let end = one(
                calls.iter().filter(|e| {
                    e["event"] == "call_end" && e["host_frame_id"].as_u64() == Some(host_frame)
                }),
                "native call end",
            )?;
            ensure!(
                end["output_capture_complete"] == true,
                "native output bytes unavailable"
            );
            let input: Bytes = field(event, "input")?;
            let output: Bytes = field(end, "output")?;
            ensure!(
                field::<u64>(event, "input_bytes")? == u64::try_from(input.len())?
                    && field::<u64>(end, "output_bytes")? == u64::try_from(output.len())?,
                "native candidate byte lengths differ"
            );
            Ok(NativeCall {
                host_frame,
                address: address(field(event, "code_address")?),
                gas_in: field(event, "gas_limit")?,
                gas_out: field(end, "gas_remaining")?,
                input: input.to_vec(),
                output: output.to_vec(),
                result: field(end, "result")?,
            })
        })
        .collect()
}

fn public_result(
    transaction: &Value,
    end: &Value,
) -> Result<(PublicClaims, Vec<u8>, Vec<Vec<u8>>)> {
    let success: bool = field(transaction, "success")?;
    let halt: bool = field(transaction, "halt")?;
    ensure!(!(success && halt), "native result success/halt conflict");
    let status = if success {
        0
    } else if halt {
        2
    } else {
        1
    };
    let unused: u64 = field(end, "gas_remaining")?;
    let refund: i64 = field(end, "refund_counter_before_cap")?;
    ensure!(
        transaction["unused_execution_gas"].as_u64() == Some(unused)
            && transaction["raw_refund_before_cap"].as_i64() == Some(refund),
        "root result gas/refund differ"
    );
    ensure!(
        end["output_capture_complete"] == true,
        "root output bytes unavailable"
    );
    let output: Bytes = field(end, "output")?;
    if transaction["output"].is_null() {
        ensure!(halt && output.is_empty(), "missing non-halt result output");
    } else {
        ensure!(
            field::<Bytes>(transaction, "output")? == output,
            "root output differs"
        );
    }
    ensure!(
        field::<u64>(end, "output_bytes")? == u64::try_from(output.len())?,
        "root output size differs"
    );
    let logs = array(transaction, "logs")?;
    ensure!(
        status == 0 || logs.is_empty(),
        "non-success result retains logs"
    );
    let mut events = Vec::with_capacity(logs.len());
    let mut log_data = Vec::with_capacity(logs.len());
    for (index, log) in logs.iter().enumerate() {
        let raw: Bytes = field(log, "data")?;
        let topics: Vec<B256> = field(log, "topics")?;
        ensure!(topics.len() <= 4, "event topic count exceeds4");
        let mut padded = [[0; 4]; 4];
        for (target, hash) in padded.iter_mut().zip(&topics) {
            *target = digest(*hash);
        }
        events.push(PublicEvent {
            index: u32::try_from(index)?,
            address: address(field(log, "address")?),
            topic_count: u64::try_from(topics.len())?,
            topics: padded,
            data_length: u64::try_from(raw.len())?,
            data_hash: digest(keccak256(&raw)),
        });
        log_data.push(raw.to_vec());
    }
    let expected = PublicClaims {
        summary: PublicSummary {
            status,
            unused_gas: unused,
            refund_bits: refund as u64,
            output_size: u64::try_from(output.len())?,
            output_hash: digest(keccak256(&output)),
            log_count: u32::try_from(logs.len())?,
        },
        events,
    };
    Ok((expected, output.to_vec(), log_data))
}
