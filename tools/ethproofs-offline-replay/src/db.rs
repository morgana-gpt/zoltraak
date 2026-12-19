//! Strict supplied-state database; missing records never acquire zero authority.
use alloy_primitives::{keccak256, Address, Bytes, B256, U256, KECCAK256_EMPTY};
use anyhow::{ensure, Result};
use revm::{database_interface::DBErrorMarker, primitives::AddressMap,
    state::{Account, AccountInfo, Bytecode}, Database, DatabaseCommit};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet}, fmt};

#[derive(Debug, Clone)]
pub struct Missing(pub String);
impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) }
}
impl std::error::Error for Missing {}
impl DBErrorMarker for Missing {}
#[derive(Deserialize)]
struct StorageRow { slot: U256, value: U256, exists: bool }
#[derive(Deserialize)]
struct AccountRow {
    address: Address, exists: bool, nonce: u64, balance: U256,
    code_hash: B256, storage_root: B256, storage: Vec<StorageRow>,
}
#[derive(Deserialize)]
pub struct Prestate {
    pub schema_version: u32, pub parent_state_root: B256,
    pub source_reth_candidate_sha256: String,
    accounts: Vec<AccountRow>, code_images: BTreeMap<B256, Bytes>,
}
#[derive(Clone, Debug)]
pub struct KnownAccount {
    pub info: AccountInfo, pub slots: BTreeMap<U256, U256>, pub complete_empty_base: bool,
}
#[derive(Debug)]
pub struct StrictDb {
    pub accounts: BTreeMap<Address, Option<KnownAccount>>,
    pub codes: BTreeMap<B256, Bytecode>, pub block_hashes: BTreeMap<u64, B256>,
    pub reads: [u64; 4], dirty: BTreeSet<Address>, storage_reset: BTreeSet<Address>,
    writes: BTreeMap<Address, BTreeMap<U256, U256>>, commit_error: Option<Missing>,
}
impl StrictDb {
    pub fn new(prestate: Prestate, block_hashes: BTreeMap<u64, B256>) -> Result<Self> {
        let empty_root: B256 = "0x56e81f171bcc55a6ff8345e692c0f86e5b48e01b996cadc001622fb5e363b421".parse()?;
        let mut codes = BTreeMap::new();
        for (hash, raw) in prestate.code_images {
            ensure!(keccak256(&raw) == hash, "supplied code hash mismatch");
            codes.insert(hash, Bytecode::new_raw_checked(raw)?);
        }
        codes.entry(KECCAK256_EMPTY).or_default();
        let mut accounts = BTreeMap::new();
        for row in prestate.accounts {
            let mut slots = BTreeMap::new();
            for slot in row.storage {
                ensure!(slot.exists == !slot.value.is_zero(), "slot membership/value mismatch");
                ensure!(slots.insert(slot.slot, slot.value).is_none(), "duplicate authenticated slot");
            }
            let account = if row.exists {
                Some(KnownAccount { info: AccountInfo { nonce: row.nonce, balance: row.balance,
                    code_hash: row.code_hash, account_id: None, code: None },
                    slots, complete_empty_base: row.storage_root == empty_root })
            } else {
                ensure!(row.nonce == 0 && row.balance.is_zero() && row.code_hash == KECCAK256_EMPTY
                    && row.storage_root == empty_root && slots.values().all(|v| v.is_zero()),
                    "inconsistent authenticated absence"); None
            };
            ensure!(accounts.insert(row.address, account).is_none(), "duplicate authenticated account");
        }
        Ok(Self { accounts, codes, block_hashes, reads: [0; 4], dirty: BTreeSet::new(),
            storage_reset: BTreeSet::new(), writes: BTreeMap::new(), commit_error: None })
    }
    pub fn check(&self) -> std::result::Result<(), Missing> {
        self.commit_error.clone().map_or(Ok(()), Err)
    }
    pub fn final_changes(&self) -> BTreeMap<String,Value> {
        self.dirty.iter().map(|address| {
            let a = self.accounts.get(address).expect("checked changed record");
            let info = a.as_ref().map(|a| a.info.clone()).unwrap_or_default();
            (format!("{address:#x}"),json!({"exists":a.is_some(),"nonce":info.nonce,"balance":info.balance,
                "code_hash":info.code_hash,"storage_reset":self.storage_reset.contains(address),
                "storage_changes":self.writes.get(address).into_iter().flat_map(|s|s.iter())
                    .map(|(slot,value)|(format!("0x{slot:064x}"),format!("{value:#x}"))).collect::<BTreeMap<_,_>>()}) )
        }).collect()
    }
}
impl Database for StrictDb {
    type Error = Missing;
    fn basic(&mut self, address: Address) -> std::result::Result<Option<AccountInfo>, Missing> {
        self.check()?; self.reads[0] += 1;
        self.accounts.get(&address).map(|a|a.as_ref().map(|a|a.info.clone()))
            .ok_or_else(||Missing(format!("MISSING_ACCOUNT {address}")))
    }
    fn code_by_hash(&mut self, hash: B256) -> std::result::Result<Bytecode, Missing> {
        self.check()?; self.reads[1] += 1;
        self.codes.get(&hash).cloned().ok_or_else(||Missing(format!("MISSING_CODE {hash}")))
    }
    fn storage(&mut self, address: Address, key: U256) -> std::result::Result<U256, Missing> {
        self.check()?; self.reads[2] += 1;
        let a = self.accounts.get(&address).ok_or_else(||Missing(format!("MISSING_ACCOUNT {address}")))?;
        let Some(a) = a else { return Ok(U256::ZERO); };
        a.slots.get(&key).copied().or_else(||a.complete_empty_base.then_some(U256::ZERO))
            .ok_or_else(||Missing(format!("MISSING_STORAGE {address} {key:#x}")))
    }
    fn block_hash(&mut self, number: u64) -> std::result::Result<B256, Missing> {
        self.check()?; self.reads[3] += 1;
        self.block_hashes.get(&number).copied().ok_or_else(||Missing(format!("MISSING_BLOCK_HASH {number}")))
    }
}
impl DatabaseCommit for StrictDb {
    fn commit(&mut self, changes: AddressMap<Account>) {
        if self.commit_error.is_some() { return; }
        for (address, mut account) in changes {
            if !account.is_touched() { continue; }
            let Some(stored) = self.accounts.get_mut(&address) else {
                self.commit_error = Some(Missing(format!("COMMIT_UNKNOWN_ACCOUNT {address}"))); return;
            };
            self.dirty.insert(address);
            if account.is_selfdestructed() || account.is_empty() {
                *stored = None; self.storage_reset.insert(address); self.writes.remove(&address); continue;
            }
            if account.is_created() || stored.is_none() {
                *stored = Some(KnownAccount {info:AccountInfo::default(),slots:BTreeMap::new(),complete_empty_base:true});
                self.storage_reset.insert(address); self.writes.remove(&address);
            }
            let stored = stored.as_mut().expect("live execution account");
            if let Some(code) = account.info.code.take() {
                if code.hash_slow() != account.info.code_hash {
                    self.commit_error = Some(Missing(format!("COMMIT_CODE_HASH {address}"))); return;
                }
                self.codes.insert(account.info.code_hash, code);
            }
            for (slot, value) in account.changed_storage_slots() {
                stored.slots.insert(*slot, value.present_value());
                self.writes.entry(address).or_default().insert(*slot, value.present_value());
            }
            stored.info = account.info;
        }
    }
}
