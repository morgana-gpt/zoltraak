//! Owned raw account-profile admission, distinct from Ethereum RLP decoding.
//!
//! These facts close actual execution histories. Their real account fields
//! and VM code-owner/epoch bindings have separate input types. This helper
//! does not authenticate a state root, code preimage, settlement or allocator.
use super::{
    invalid,
    kv::{Owner160, TRANSACTION_SCOPE_LIMIT, Word256},
    link::ResourceBoundary,
};
use crate::Result;
use std::collections::{BTreeMap, BTreeSet};

pub const FACT_CHANNEL: u64 = 101;
pub const FACT_FAMILY: u64 = 4;
pub const MAXIMUM_RUNTIME_CODE_SIZE: u64 = 24576;
pub const EMPTY_CODE_HASH: Word256 = [
    0x7bfad8045d85a470,
    0xe500b653ca82273b,
    0x927e7db2dcc703c0,
    0xc5d2460186f7233c,
];

/// Projected real account fields. Existence is leaf presence, rather than
/// an account emptiness test. The storage root is authenticated separately
/// against the active owner/epoch; it is not an execution key-2 field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RealAccountFields {
    pub balance: Word256,
    pub code_hash: Word256,
    pub nonce: u64,
    pub exists: bool,
}

/// VM references are not RLP account fields. Actual code bytes/manifest
/// admission binds code_owner, full_code_size and the real code hash.
/// Persistent epochs come from the canonical nonrollback allocator, or
/// explicitly admitted globally disjoint ranges across execution runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VmBindings {
    pub code_owner: u64,
    pub full_code_size: u64,
    pub persistent_epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawAccountState {
    pub account: RealAccountFields,
    pub vm: VmBindings,
}

impl RawAccountState {
    pub fn validate(self) -> Result<()> {
        // Check the original full word before any metadata packing.
        if self.vm.full_code_size > MAXIMUM_RUNTIME_CODE_SIZE {
            return Err(invalid(
                "raw account code size exceeds the admitted EVM bound",
            ));
        }
        if !self.account.exists {
            if self.account.nonce != 0
                || self.account.balance != [0; 4]
                || self.account.code_hash != [0; 4]
                || self.vm.code_owner != 0
                || self.vm.full_code_size != 0
            {
                return Err(invalid("raw absent account fields are not canonical zero"));
            }
        } else if self.vm.full_code_size == 0 {
            if self.vm.code_owner != 0 || self.account.code_hash != EMPTY_CODE_HASH {
                return Err(invalid(
                    "existing empty-code account has inconsistent VM code binding",
                ));
            }
        } else if self.vm.code_owner == 0 {
            return Err(invalid(
                "nonempty account code uses the reserved empty code owner",
            ));
        }
        Ok(())
    }

    pub fn metadata_payload(self) -> Result<Word256> {
        self.validate()?;
        Ok([
            self.account.nonce,
            self.vm.code_owner,
            self.vm.full_code_size | (u64::from(self.account.exists) << 32),
            self.vm.persistent_epoch,
        ])
    }

    fn fields(self) -> [u64; 13] {
        let mut words = [0; 13];
        words[..4].copy_from_slice(&self.account.balance);
        words[4..8].copy_from_slice(&self.account.code_hash);
        words[8] = self.account.nonce;
        words[9] = self.vm.code_owner;
        words[10] = self.vm.full_code_size;
        words[11] = u64::from(self.account.exists);
        words[12] = self.vm.persistent_epoch;
        words
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RawAccountBoundary {
    pub owner: Owner160,
    pub initial: RawAccountState,
    /// Actual final raw execution fields, not final RLP leaf contents.
    pub final_state: RawAccountState,
}

/// One combined block execution run. Changing a transaction scope never
/// restarts current accounts or the canonical nonrollback allocator.
#[derive(Clone, Copy, Debug)]
pub struct ExecutionBoundary<'a> {
    pub run: u64,
    pub initial_clock: u64,
    pub final_clock: u64,
    pub accounts: &'a [RawAccountBoundary],
}

#[derive(Clone, Copy, Debug)]
pub struct TransactionBoundary<'a> {
    pub transaction_scope: u64,
    pub start_clock: u64,
    pub final_clock: u64,
    pub warmth_owners: &'a [Owner160],
    pub lifecycle_owners: &'a [Owner160],
    /// Complete prepared initial account-warm set, including protocol-
    /// mandated addresses. Repeated members denote the same set element.
    pub admitted_warm_accounts: &'a [Owner160],
}

#[derive(Clone, Debug)]
pub struct TransactionView {
    pub transaction_scope: u64,
    pub start_clock: u64,
    pub final_clock: u64,
    pub warmth: Vec<(Owner160, bool)>,
    pub lifecycle: Vec<Owner160>,
}

#[derive(Clone, Debug, Default)]
pub struct PublicAccountBoundary {
    pub resources: ResourceBoundary,
    pub account_owners: Vec<Owner160>,
    pub transactions: Vec<TransactionView>,
}

fn header(kind: u64, run: u64, owner: Owner160) -> Vec<u64> {
    let mut fact = vec![FACT_CHANNEL, FACT_FAMILY, kind, run];
    fact.extend(owner.limbs());
    fact
}

/// Emit each owner's complete fixed profile exactly once. No owner/key
/// sorting witness or private initialization cycle can replace an owned
/// fact. Call this on the entire combined execution, not separate overlapping
/// subsets. Warmth/lifecycle final flags remain private actual history data.
///
/// Actual state/code authentication and global allocator ownership remain
/// admission obligations. Before the next transaction, authorized settlement
/// must normalize deleted accounts and authorize their fresh empty epochs.
/// This helper neither performs settlement nor equates retired raw epochs
/// with final active-world trie storage.
pub fn from_admitted(
    execution: ExecutionBoundary<'_>,
    transactions: &[TransactionBoundary<'_>],
) -> Result<PublicAccountBoundary> {
    if execution.initial_clock > execution.final_clock {
        return Err(invalid("account execution clock interval is invalid"));
    }
    let mut result = PublicAccountBoundary::default();
    let mut accounts = BTreeSet::new();
    let mut code_bindings = BTreeMap::new();
    for boundary in execution.accounts {
        boundary.owner.validate()?;
        if !accounts.insert(boundary.owner) {
            return Err(invalid(
                "current account profile repeats in the combined execution",
            ));
        }
        for state in [boundary.initial, boundary.final_state] {
            state.validate()?;
            if state.vm.code_owner != 0 {
                let value = (state.vm.full_code_size, state.account.code_hash);
                if code_bindings
                    .insert(state.vm.code_owner, value)
                    .is_some_and(|old| old != value)
                {
                    return Err(invalid(
                        "one immutable code owner has inconsistent admitted size/hash bindings",
                    ));
                }
            }
        }
        // Distinctness alone is not proof of freshness; this only rejects
        // an immediately visible violation of mandatory deletion settlement.
        if boundary.initial.account.exists
            && !boundary.final_state.account.exists
            && boundary.initial.vm.persistent_epoch == boundary.final_state.vm.persistent_epoch
        {
            return Err(invalid(
                "deleted raw account reuses its previous persistent epoch",
            ));
        }
        let mut fact = header(16, execution.run, boundary.owner);
        fact.extend([execution.initial_clock, execution.final_clock]);
        fact.extend(boundary.initial.fields());
        fact.extend(boundary.final_state.fields());
        result.resources.sends.push(fact);
        result.account_owners.push(boundary.owner);
    }
    let mut scopes = BTreeSet::new();
    let mut previous_final = execution.initial_clock;
    for transaction in transactions {
        if transaction.transaction_scope >= TRANSACTION_SCOPE_LIMIT
            || !scopes.insert(transaction.transaction_scope)
            || transaction.start_clock == 0
            || transaction.start_clock < previous_final
            || transaction.start_clock > transaction.final_clock
            || transaction.final_clock > execution.final_clock
        {
            return Err(invalid(
                "account transaction scopes or clock intervals are invalid",
            ));
        }
        previous_final = transaction.final_clock;
        let mut members = BTreeSet::new();
        for &owner in transaction.admitted_warm_accounts {
            owner.validate()?;
            members.insert(owner);
        }
        let mut view = TransactionView {
            transaction_scope: transaction.transaction_scope,
            start_clock: transaction.start_clock,
            final_clock: transaction.final_clock,
            warmth: vec![],
            lifecycle: vec![],
        };
        for (kind, owners) in [
            (14, transaction.warmth_owners),
            (22, transaction.lifecycle_owners),
        ] {
            let mut unique = BTreeSet::new();
            for &owner in owners {
                owner.validate()?;
                if !unique.insert(owner) {
                    return Err(invalid(
                        "transaction account profile repeats for one owner/scope",
                    ));
                }
                let mut fact = header(kind, execution.run, owner);
                fact.extend([
                    transaction.transaction_scope,
                    transaction.start_clock,
                    transaction.final_clock,
                ]);
                if kind == 14 {
                    let initial_warm = members.contains(&owner);
                    fact.push(u64::from(initial_warm));
                    view.warmth.push((owner, initial_warm));
                } else {
                    view.lifecycle.push(owner);
                }
                result.resources.sends.push(fact);
            }
        }
        result.transactions.push(view);
    }
    result.resources.sends.sort();
    Ok(result)
}
