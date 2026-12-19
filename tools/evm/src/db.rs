//! Authenticated lazy witness reads plus a separate mutable execution overlay.
use alloy_primitives::{b256, keccak256, Address, Bytes, B256, KECCAK256_EMPTY, U256};
use alloy_rpc_types_debug::ExecutionWitness;
use anyhow::{anyhow, ensure, Result};
use reth_trie_common::{HashedPostState, HashedStorage};
use revm::{
    database_interface::DBErrorMarker,
    primitives::AddressMap,
    state::{Account, AccountInfo, Bytecode, EvmState},
    Database, DatabaseCommit,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::Arc,
};
use tries::{zeth::SparseState, StatelessTrie};

#[cfg(panic = "abort")]
compile_error!("witness trie errors require panic=unwind for the upstream missing-node boundary");

#[derive(Debug, Clone)]
pub struct Missing(pub String);
impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Missing {}
impl DBErrorMarker for Missing {}
/// The pinned trie distinguishes a proved exclusion (Ok(None)/zero) from an
/// unresolved Digest (panic). Preserve that distinction as an ordinary error.
/// An operation that mutates the trie must never be retried after this error.
pub(crate) fn trie_operation<T, E: fmt::Display>(
    label: &str,
    f: impl FnOnce() -> std::result::Result<T, E>,
) -> std::result::Result<T, Missing> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(Missing(format!("{label}: {error}"))),
        Err(payload) => {
            let detail = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("non-string upstream panic");
            Err(Missing(format!(
                "{label}: upstream witness failure: {detail}"
            )))
        }
    }
}
#[derive(Clone, Debug)]
pub struct KnownAccount {
    pub info: AccountInfo,
    pub slots: BTreeMap<U256, U256>,
    pub complete_empty_base: bool,
}
fn base_account(
    base: &SparseState,
    address: Address,
) -> std::result::Result<Option<KnownAccount>, Missing> {
    trie_operation(&format!("MPT_ACCOUNT {address}"), || base.account(address)).map(|a| {
        a.map(|a| KnownAccount {
            info: AccountInfo {
                nonce: a.nonce,
                balance: a.balance,
                code_hash: a.code_hash,
                account_id: None,
                code: None,
            },
            slots: BTreeMap::new(),
            complete_empty_base: a.storage_root
                == b256!("56e81f171bcc55a6ff8345e692c0f86e5b48e01b996cadc001622fb5e363b421"),
        })
    })
}
/// Immutable transaction-start view. Unknown cache entries still require an
/// authenticated trie lookup; absence in this map is never absence in state.
#[derive(Clone, Debug)]
pub struct Snapshot {
    base: Arc<SparseState>,
    accounts: BTreeMap<Address, Option<KnownAccount>>,
    codes: BTreeMap<B256, Bytecode>,
}
impl Snapshot {
    pub fn account(&self, address: Address) -> std::result::Result<Option<KnownAccount>, Missing> {
        if let Some(a) = self.accounts.get(&address) {
            return Ok(a.clone());
        }
        base_account(&self.base, address)
    }
    pub fn storage(&self, address: Address, key: U256) -> std::result::Result<U256, Missing> {
        let Some(a) = self.account(address)? else {
            return Ok(U256::ZERO);
        };
        if let Some(value) = a.slots.get(&key) {
            return Ok(*value);
        }
        if a.complete_empty_base {
            return Ok(U256::ZERO);
        }
        trie_operation(&format!("MPT_STORAGE {address} {key:#x}"), || {
            self.base.storage(address, key)
        })
    }
    pub fn code(&self, hash: B256) -> std::result::Result<Bytes, Missing> {
        self.codes
            .get(&hash)
            .map(Bytecode::original_bytes)
            .ok_or_else(|| Missing(format!("MISSING_CODE {hash}")))
    }
}
#[derive(Clone, Debug)]
pub struct StrictDb {
    base: Arc<SparseState>,
    pub accounts: BTreeMap<Address, Option<KnownAccount>>,
    pub codes: BTreeMap<B256, Bytecode>,
    pub block_hashes: BTreeMap<u64, B256>,
    pub reads: [u64; 4],
    dirty: BTreeSet<Address>,
    storage_reset: BTreeSet<Address>,
    writes: BTreeMap<Address, BTreeMap<U256, U256>>,
    commit_error: Option<Missing>,
}
impl StrictDb {
    pub fn new(
        witness: &ExecutionWitness,
        parent_root: B256,
        block_hashes: BTreeMap<u64, B256>,
    ) -> Result<Self> {
        // Return an ordinary error before upstream's infallible code constructor
        // can encounter malformed code. Neither path synthesizes missing code.
        for raw in &witness.codes {
            trie_operation("MPT_CODE", || Bytecode::new_raw_checked(raw.clone()))?;
        }
        ensure!(
            parent_root
                == b256!("56e81f171bcc55a6ff8345e692c0f86e5b48e01b996cadc001622fb5e363b421")
                || witness
                    .state
                    .iter()
                    .any(|raw| keccak256(raw) == parent_root),
            "parent state root preimage missing"
        );
        let (mut base, codes) =
            trie_operation("MPT_WITNESS", || SparseState::new(witness, parent_root))?;
        let initial_root = trie_operation("MPT_PARENT_ROOT", || {
            base.calculate_state_root(HashedPostState::default())
        })?;
        ensure!(
            initial_root == parent_root,
            "authenticated parent state root mismatch"
        );
        let mut codes = codes.into_iter().collect::<BTreeMap<_, _>>();
        codes.entry(KECCAK256_EMPTY).or_default();
        Ok(Self {
            base: Arc::new(base),
            accounts: BTreeMap::new(),
            codes,
            block_hashes,
            reads: [0; 4],
            dirty: BTreeSet::new(),
            storage_reset: BTreeSet::new(),
            writes: BTreeMap::new(),
            commit_error: None,
        })
    }
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            base: self.base.clone(),
            accounts: self.accounts.clone(),
            codes: self.codes.clone(),
        }
    }
    fn ensure_account(&mut self, address: Address) -> std::result::Result<(), Missing> {
        if !self.accounts.contains_key(&address) {
            let account = base_account(&self.base, address)?;
            self.accounts.insert(address, account);
        }
        Ok(())
    }
    pub fn check(&self) -> std::result::Result<(), Missing> {
        self.commit_error.clone().map_or(Ok(()), Err)
    }
    fn committed_post_state(&self) -> Result<HashedPostState> {
        self.check()?;
        let mut state = HashedPostState::with_capacity(self.dirty.len());
        for address in &self.dirty {
            let account = self
                .accounts
                .get(address)
                .ok_or_else(|| anyhow!("missing committed account {address}"))?;
            let hashed_address = keccak256(address);
            state.accounts.insert(
                hashed_address,
                account
                    .as_ref()
                    .map(|a| reth_primitives_traits::Account::from(&a.info)),
            );
            let storage = HashedStorage::from_iter(
                self.storage_reset.contains(address),
                self.writes
                    .get(address)
                    .into_iter()
                    .flat_map(|slots| slots.iter())
                    .map(|(slot, value)| (keccak256(B256::from(*slot)), *value)),
            );
            if !storage.is_empty() {
                state.storages.insert(hashed_address, storage);
            }
        }
        Ok(state)
    }
    /// Observe the actual current journal over the committed transaction-start
    /// state. Commit rules are reused on a disposable overlay, never the live DB.
    pub(crate) fn phase_state(&self, journal: &EvmState) -> Result<(SparseState, B256)> {
        self.check()?;
        let mut overlay = self.clone();
        overlay.commit(journal.clone());
        let state = overlay.committed_post_state()?;
        let mut trie = (*self.base).clone();
        let root = trie_operation("MPT_PHASE_ROOT", || trie.calculate_state_root(state))?;
        Ok((trie, root))
    }
    pub(crate) fn state_nodes(&self) -> Result<Vec<Bytes>> {
        Ok(trie_operation("MPT_EXPORT_NODES", || {
            self.base.rlp_nodes()
        })?)
    }
    /// Apply only committed changes to the authenticated parent trie. This is a
    /// terminal operation: all transaction-start snapshots must already be gone.
    pub fn reconstruct_state_root(&mut self) -> Result<B256> {
        let state = self.committed_post_state()?;
        let base = Arc::get_mut(&mut self.base).ok_or_else(|| {
            anyhow!("transaction-start snapshot still alive at final root reconstruction")
        })?;
        let result = trie_operation("MPT_FINAL_ROOT", || base.calculate_state_root(state));
        if let Err(error) = &result {
            // The upstream update may already have applied some changes. Never
            // permit another database operation after a failed terminal update.
            self.commit_error = Some(error.clone());
        }
        result.map_err(Into::into)
    }
    pub fn final_changes(&self) -> BTreeMap<String, Value> {
        self.dirty.iter().map(|address|{
            let a=self.accounts.get(address).expect("checked changed record");
            let info=a.as_ref().map(|a|a.info.clone()).unwrap_or_default();
            (format!("{address:#x}"),json!({"exists":a.is_some(),"nonce":info.nonce,"balance":info.balance,
                "code_hash":info.code_hash,"storage_reset":self.storage_reset.contains(address),
                "storage_changes":self.writes.get(address).into_iter().flat_map(|s|s.iter())
                    .map(|(slot,value)|(format!("0x{slot:064x}"),format!("{value:#x}"))).collect::<BTreeMap<_,_>>()}))
        }).collect()
    }
}
impl Database for StrictDb {
    type Error = Missing;
    fn basic(&mut self, address: Address) -> std::result::Result<Option<AccountInfo>, Missing> {
        self.check()?;
        self.reads[0] += 1;
        self.ensure_account(address)?;
        Ok(self.accounts[&address].as_ref().map(|a| a.info.clone()))
    }
    fn code_by_hash(&mut self, hash: B256) -> std::result::Result<Bytecode, Missing> {
        self.check()?;
        self.reads[1] += 1;
        self.codes
            .get(&hash)
            .cloned()
            .ok_or_else(|| Missing(format!("MISSING_CODE {hash}")))
    }
    fn storage(&mut self, address: Address, key: U256) -> std::result::Result<U256, Missing> {
        self.check()?;
        self.reads[2] += 1;
        self.ensure_account(address)?;
        let Some(a) = self.accounts[&address].as_ref() else {
            return Ok(U256::ZERO);
        };
        if let Some(value) = a.slots.get(&key) {
            return Ok(*value);
        }
        if a.complete_empty_base {
            return Ok(U256::ZERO);
        }
        let value = trie_operation(&format!("MPT_STORAGE {address} {key:#x}"), || {
            self.base.storage(address, key)
        })?;
        self.accounts
            .get_mut(&address)
            .unwrap()
            .as_mut()
            .unwrap()
            .slots
            .insert(key, value);
        Ok(value)
    }
    fn block_hash(&mut self, number: u64) -> std::result::Result<B256, Missing> {
        self.check()?;
        self.reads[3] += 1;
        self.block_hashes
            .get(&number)
            .copied()
            .ok_or_else(|| Missing(format!("MISSING_BLOCK_HASH {number}")))
    }
}
impl DatabaseCommit for StrictDb {
    fn commit(&mut self, changes: AddressMap<Account>) {
        if self.commit_error.is_some() {
            return;
        }
        for (address, mut account) in changes {
            if !account.is_touched() {
                continue;
            }
            let Some(stored) = self.accounts.get_mut(&address) else {
                self.commit_error = Some(Missing(format!("COMMIT_UNKNOWN_ACCOUNT {address}")));
                return;
            };
            self.dirty.insert(address);
            if account.is_selfdestructed() || account.is_empty() {
                *stored = None;
                self.storage_reset.insert(address);
                self.writes.remove(&address);
                continue;
            }
            if account.is_created() || stored.is_none() {
                *stored = Some(KnownAccount {
                    info: AccountInfo::default(),
                    slots: BTreeMap::new(),
                    complete_empty_base: true,
                });
                self.storage_reset.insert(address);
                self.writes.remove(&address);
            }
            let stored = stored.as_mut().expect("live execution account");
            if let Some(code) = account.info.code.take() {
                if code.hash_slow() != account.info.code_hash {
                    self.commit_error = Some(Missing(format!("COMMIT_CODE_HASH {address}")));
                    return;
                }
                self.codes.insert(account.info.code_hash, code);
            }
            for (slot, value) in account.changed_storage_slots() {
                stored.slots.insert(*slot, value.present_value());
                self.writes
                    .entry(address)
                    .or_default()
                    .insert(*slot, value.present_value());
            }
            stored.info = account.info;
        }
    }
}
