//! Provides a zeth-backed sparse MPT implementation for the stateless validator guest program.
#![allow(warnings)]
// Copyright 2025 RISC Zero, Inc.
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
use alloc::{sync::Arc, vec::Vec};
use core::{cell::RefCell, marker::PhantomData};

use crate::{StatelessTrie, StatelessTrieError, WitnessDbError};
use alloy_primitives::{
    Address, B256, Bytes, KECCAK256_EMPTY, U256, keccak256,
    map::{B256IndexMap, indexmap::map::Entry},
};
use alloy_rpc_types_debug::ExecutionWitness;
use alloy_trie::{EMPTY_ROOT_HASH, TrieAccount, nodes::TrieNode};
use reth_trie_common::HashedPostState;
use revm_bytecode::Bytecode;
use zeth_mpt::CachedTrie;

/// Immutable preimages whose labels and canonical node encodings were checked
/// at construction. Root/storage views share this one index without rehashing.
#[derive(Debug, Clone)]
pub struct ValidatedNodeIndex {
    nodes: Arc<B256IndexMap<Bytes>>,
}
impl ValidatedNodeIndex {
    fn insert(nodes: &mut B256IndexMap<Bytes>, hash: B256, raw: Bytes) -> alloy_rlp::Result<()> {
        let _: TrieNode = alloy_rlp::decode_exact(&raw)?;
        if let Some(previous) = nodes.get(&hash) {
            if previous != &raw {
                return Err(alloy_rlp::Error::Custom("conflicting node preimages"));
            }
        } else {
            nodes.insert(hash, raw);
        }
        Ok(())
    }

    /// Validate untrusted digest labels once. There is no unchecked public
    /// constructor or mutable access to the resulting shared base map.
    pub fn from_preimages(nodes: B256IndexMap<Bytes>) -> alloy_rlp::Result<Self> {
        for (hash, raw) in &nodes {
            if keccak256(raw) != *hash {
                return Err(alloy_rlp::Error::Custom("node preimage/hash mismatch"));
            }
            let _: TrieNode = alloy_rlp::decode_exact(raw)?;
        }
        Ok(Self { nodes: Arc::new(nodes) })
    }

    /// Legacy raw witnesses still compute/check their own digest index.
    pub fn from_rlp(nodes: impl IntoIterator<Item = Bytes>) -> alloy_rlp::Result<Self> {
        let mut indexed = B256IndexMap::default();
        for raw in nodes {
            Self::insert(&mut indexed, keccak256(&raw), raw)?;
        }
        Ok(Self { nodes: Arc::new(indexed) })
    }

    pub fn get(&self, hash: &B256) -> Option<&[u8]> {
        self.nodes.get(hash).map(|raw| raw.as_ref())
    }
}

/// Zero-overhead helper for tries that only contain RLP encoded data.
#[derive(Debug, Clone, Default)]
#[repr(transparent)]
struct RlpTrie<T> {
    inner: CachedTrie,
    phantom: PhantomData<T>,
}

impl<T: alloy_rlp::Decodable + alloy_rlp::Encodable> RlpTrie<T> {
    fn new(inner: CachedTrie) -> Self {
        Self { inner, phantom: PhantomData }
    }

    pub fn from_prehashed(
        root: B256,
        rlp_by_digest: &B256IndexMap<impl AsRef<[u8]>>,
    ) -> alloy_rlp::Result<Self> {
        Ok(Self::new(CachedTrie::from_prehashed_nodes(root, rlp_by_digest)?))
    }

    pub fn get(&self, key: impl AsRef<[u8]>) -> alloy_rlp::Result<Option<T>> {
        self.inner.get(key).map(alloy_rlp::decode_exact).transpose()
    }

    pub fn insert(&mut self, key: impl AsRef<[u8]>, value: T) {
        self.inner.insert(key, alloy_rlp::encode(value));
    }

    pub fn remove(&mut self, key: impl AsRef<[u8]>) -> bool {
        self.inner.remove(key)
    }

    pub fn hash(&mut self) -> B256 {
        self.inner.hash()
    }
}

/// Represents a sparse version of the Ethereum world state.
/// This is significantly more performant than the Reth default.
#[derive(Debug, Clone)]
pub struct SparseState {
    /// state MPT containing all used accounts
    state: RlpTrie<TrieAccount>,
    /// storage MPTs sorted by the hashed address of their account
    storages: RefCell<B256IndexMap<RlpTrie<U256>>>,

    /// all relevant MPT nodes by their Keccak hash
    rlp_by_digest: ValidatedNodeIndex,
}

impl SparseState {
    /// Create a root view over an already validated immutable index. Only the
    /// Arc is cloned by callers; the index is not scanned or copied. Upstream
    /// hydration still opens the nodes reachable from this root by lookup.
    pub fn from_validated_nodes(
        root: B256,
        index: ValidatedNodeIndex,
    ) -> alloy_rlp::Result<Self> {
        let state = RlpTrie::from_prehashed(root, index.nodes.as_ref())?;
        Ok(Self { state, storages: RefCell::new(B256IndexMap::default()), rlp_by_digest: index })
    }

    /// Export actual node preimages using the existing canonical serializer.
    /// A wholly unresolved root is serialized as a hash reference, not a node;
    /// omit that reference rather than inventing a preimage for its digest.
    pub fn rlp_nodes(&self) -> alloy_rlp::Result<Vec<Bytes>> {
        let mut nodes = self.state.inner.rlp_nodes();
        let mut saw_empty = nodes.is_empty();
        for storage in self.storages.borrow().values() {
            let storage_nodes = storage.inner.rlp_nodes();
            saw_empty |= storage_nodes.is_empty();
            nodes.extend(storage_nodes);
        }
        let mut preimages = Vec::new();
        for raw in nodes {
            if alloy_rlp::decode_exact::<B256>(&raw).is_ok() {
                continue;
            }
            let _: TrieNode = alloy_rlp::decode_exact(&raw)?;
            preimages.push(raw);
        }
        // Null tries serialize to no nodes. This is the actual canonical empty
        // node encoding; it is never used for an unresolved digest.
        if saw_empty {
            preimages.push(Bytes::from_static(&[0x80]));
        }
        Ok(preimages)
    }

    /// Removes an account from the state.
    fn remove_account(&mut self, hashed_address: &B256) {
        self.state.remove(hashed_address);
        self.storages.get_mut().remove(hashed_address);
    }

    /// Clears the storage of an account.
    fn clear_storage(&mut self, hashed_address: B256) -> &mut RlpTrie<U256> {
        match self.storages.get_mut().entry(hashed_address) {
            Entry::Occupied(mut entry) => {
                entry.insert(RlpTrie::default());
                entry
            }
            Entry::Vacant(entry) => entry.insert_entry(RlpTrie::default()),
        }
        .into_mut()
    }

    /// Returns a mutable version of the storage trie of the given account.
    fn storage_trie_mut(&mut self, hashed_address: B256) -> alloy_rlp::Result<&mut RlpTrie<U256>> {
        let trie = match self.storages.get_mut().entry(hashed_address) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                // build the storage trie matching the storage root of the account
                let storage_root =
                    self.state.get(hashed_address)?.map_or(EMPTY_ROOT_HASH, |a| a.storage_root);
                entry.insert(RlpTrie::from_prehashed(storage_root, self.rlp_by_digest.nodes.as_ref())?)
            }
        };

        Ok(trie)
    }
}

impl StatelessTrie for SparseState {
    /// Initialize the stateless trie using the `ExecutionWitness`.
    fn new(
        witness: &ExecutionWitness,
        pre_state_root: B256,
    ) -> Result<(Self, B256IndexMap<Bytecode>), StatelessTrieError> {
        let index = ValidatedNodeIndex::from_rlp(witness.state.iter().cloned())
            .map_err(|_| StatelessTrieError::WitnessRevealFailed { pre_state_root })?;
        let state = Self::from_validated_nodes(pre_state_root, index)
            .map_err(|_| StatelessTrieError::WitnessRevealFailed { pre_state_root })?;

        // hash all the supplied bytecode
        let bytecode = witness
            .codes
            .iter()
            .map(|code| (keccak256(code), Bytecode::new_raw(code.clone())))
            .collect();

        Ok((
            state,
            bytecode,
        ))
    }

    /// Returns the `TrieAccount` that corresponds to the `Address`.
    fn account(&self, address: Address) -> Result<Option<TrieAccount>, WitnessDbError> {
        let hashed_address = keccak256(address);
        match self.state.get(hashed_address)? {
            None => Ok(None),
            Some(account) => {
                // each time an account is accessed, check whether its storage trie already exists
                // otherwise construct it from the witness data and the account's storage root
                match self.storages.borrow_mut().entry(hashed_address) {
                    Entry::Vacant(entry) => {
                        entry.insert(RlpTrie::from_prehashed(
                            account.storage_root,
                            self.rlp_by_digest.nodes.as_ref(),
                        )?);
                    }
                    Entry::Occupied(_) => {}
                }

                Ok(Some(account))
            }
        }
    }

    /// Returns the storage slot value that corresponds to the given (address, slot) tuple.
    fn storage(&self, address: Address, slot: U256) -> Result<U256, WitnessDbError> {
        let storages = self.storages.borrow();
        // storage() is always be called after account(), so the storage trie must already exist
        let storage_trie = storages.get(&keccak256(address)).unwrap();
        Ok(storage_trie.get(keccak256(B256::from(slot)))?.unwrap_or(U256::ZERO))
    }

    /// Computes the new state root from the HashedPostState.
    fn calculate_state_root(&mut self, state: HashedPostState) -> Result<B256, StatelessTrieError> {
        let mut removed_accounts = Vec::new();
        for (hashed_address, account) in state.accounts {
            // nonexisting accounts must be removed from the state
            let Some(account) = account else {
                removed_accounts.push(hashed_address);
                continue;
            };

            // apply storage changes before computing the storage root
            let storage_root = match state.storages.get(&hashed_address) {
                None => self.storage_trie_mut(hashed_address).unwrap().hash(),
                Some(storage) => {
                    let storage_trie = if storage.wiped {
                        self.clear_storage(hashed_address)
                    } else {
                        self.storage_trie_mut(hashed_address).unwrap()
                    };

                    // apply all state modifications
                    for (hashed_key, value) in &storage.storage {
                        if !value.is_zero() {
                            storage_trie.insert(hashed_key, *value);
                        }
                    }
                    // removals must happen last, otherwise unresolved orphans might still exist
                    for (hashed_key, value) in &storage.storage {
                        if value.is_zero() {
                            storage_trie.remove(hashed_key);
                        }
                    }

                    storage_trie.hash()
                }
            };

            // update/insert the account after all changes have been processed
            let account = TrieAccount {
                nonce: account.nonce,
                balance: account.balance,
                storage_root,
                code_hash: account.bytecode_hash.unwrap_or(KECCAK256_EMPTY),
            };
            self.state.insert(hashed_address, account);
        }
        removed_accounts.iter().for_each(|hashed_address| self.remove_account(hashed_address));

        Ok(self.state.hash())
    }
}
