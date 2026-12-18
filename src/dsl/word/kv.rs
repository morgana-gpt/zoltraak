//! Admission boundary for the typed KV declaration sources.
//!
//! Initial/final persistent words and the complete initial slot-warmth set
//! are admitted statement data, not authenticated by this helper. Original
//! snapshots receive no independent value fact: their source reads the
//! actual persistent timeline. All scopes must be supplied together to check
//! initializer uniqueness across runs and transactions in the combined proof.
use super::{invalid, link::ResourceBoundary};
use crate::Result;
use std::collections::{BTreeMap, BTreeSet};

pub type Word256 = [u64; 4];
pub const DEMAND_CHANNEL: u64 = 111;
pub const CURSOR_CHANNEL: u64 = 112;
pub const TRANSACTION_SCOPE_LIMIT: u64 = 1 << 31;

/// This tag describes a demand; it is not proof of allocation/reset authority.
/// `from_admitted` only emits `FactBacked`. A `FreshZero` demand must come
/// from an owned allocator/reset producer in the composed program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersistentInitialization {
    FactBacked,
    FreshZero,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationParameter {
    PersistentInitialization(PersistentInitialization),
    TransactionStartEpoch(u64),
    TransactionLocal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Owner160 {
    pub low: u64,
    pub middle: u64,
    pub high: u64,
}
impl Owner160 {
    pub fn limbs(self) -> [u64; 3] {
        [self.low, self.middle, self.high]
    }
    pub(super) fn validate(self) -> Result<()> {
        if self.high > u32::MAX.into() {
            return Err(invalid("KV owner exceeds 160 bits"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PersistentEntry {
    pub key: Word256,
    pub initial_value: Word256,
    pub final_value: Word256,
}

/// One continuously owned persistent instance across the combined block.
/// A fresh account epoch needs actual creation/allocator authorization;
/// choosing a zero initial word here does not prove account creation.
#[derive(Clone, Copy, Debug)]
pub struct PersistentScope<'a> {
    pub run: u64,
    pub owner: Owner160,
    pub persistent_epoch: u64,
    pub initial_clock: u64,
    pub final_clock: u64,
    pub entries: &'a [PersistentEntry],
}

#[derive(Clone, Copy, Debug)]
pub struct KeySelection<'a> {
    pub owner: Owner160,
    pub keys: &'a [Word256],
}

/// The start epoch must come from the admitted transaction-start account,
/// independently of the epoch carried by later executing frames.
#[derive(Clone, Copy, Debug)]
pub struct OriginalSelection<'a> {
    pub owner: Owner160,
    pub transaction_start_epoch: u64,
    pub keys: &'a [Word256],
}

#[derive(Clone, Copy, Debug)]
pub struct TransactionBoundary<'a> {
    pub run: u64,
    pub transaction_scope: u64,
    pub start_clock: u64,
    pub final_clock: u64,
    pub transient: &'a [KeySelection<'a>],
    pub warmth: &'a [KeySelection<'a>],
    pub original: &'a [OriginalSelection<'a>],
    /// Complete admitted initial membership, not just the subset the prover
    /// chooses to visit. Repeated access-list entries denote the same member.
    pub admitted_warm_slots: &'a [(Owner160, Word256)],
}

#[derive(Clone, Debug)]
pub struct ScopeView {
    pub kind: u64,
    pub run: u64,
    pub owner: Owner160,
    pub resource_scope: u64,
    pub initial_clock: u64,
    pub final_clock: u64,
    pub parameter: DeclarationParameter,
    /// Numeric 256-bit ordering, with little-endian limb representation.
    pub keys: Vec<Word256>,
}

#[derive(Clone, Debug, Default)]
pub struct PublicKvBoundary {
    pub resources: ResourceBoundary,
    pub scopes: Vec<ScopeView>,
}

fn sorted_keys(keys: impl IntoIterator<Item = Word256>) -> Result<Vec<Word256>> {
    let mut unique = BTreeSet::new();
    for key in keys {
        if !unique.insert(key) {
            return Err(invalid("KV declaration key repeats in one scope"));
        }
    }
    let mut keys: Vec<_> = unique.into_iter().collect();
    keys.sort_by(|left, right| left.iter().rev().cmp(right.iter().rev()));
    Ok(keys)
}

fn authorize(
    result: &mut PublicKvBoundary,
    identities: &mut BTreeSet<(u64, Owner160, u64)>,
    scope: ScopeView,
) -> Result<()> {
    scope.owner.validate()?;
    if scope.initial_clock > scope.final_clock {
        return Err(invalid("KV initial clock exceeds final clock"));
    }
    // Resource histories omit run: initializer identity must omit it too.
    if !identities.insert((scope.kind, scope.owner, scope.resource_scope)) {
        return Err(invalid(
            "KV initializer repeats across runs or transactions",
        ));
    }
    let parameter = match (scope.kind, scope.parameter) {
        (
            11,
            DeclarationParameter::PersistentInitialization(PersistentInitialization::FactBacked),
        ) => 0,
        (15, DeclarationParameter::TransactionStartEpoch(epoch)) => epoch,
        (12 | 13, DeclarationParameter::TransactionLocal) => 0,
        _ => {
            return Err(invalid(
                "admitted KV boundary cannot authorize this initialization mode",
            ));
        }
    };
    let mut demand = vec![DEMAND_CHANNEL, scope.kind, scope.run];
    demand.extend(scope.owner.limbs());
    demand.extend([
        scope.resource_scope,
        scope.initial_clock,
        scope.final_clock,
        parameter,
    ]);
    result.resources.sends.push(demand);
    result.scopes.push(scope);
    Ok(())
}

/// Derive exact demands and persistent/access-set facts from admitted data.
///
/// Transactions are supplied in execution order, with positive start clocks
/// and nonoverlapping authorized clock intervals. Current persistent scopes
/// span those intervals; they are not reinitialized per transaction. No
/// transient final value or original snapshot value is accepted as public
/// authentication advice. Valid writers and readonly original clients are
/// composition obligations, as are actual byte/transaction/state admission
/// and fresh monotone account-epoch allocation.
/// This admission path only emits fact-backed persistent mode zero. It
/// accepts no caller-supplied fresh-zero instance or allocation/delete bit.
pub fn from_admitted(
    persistent: &[PersistentScope<'_>],
    transactions: &[TransactionBoundary<'_>],
) -> Result<PublicKvBoundary> {
    let mut result = PublicKvBoundary::default();
    let mut identities = BTreeSet::new();
    let mut persistent_index = BTreeMap::new();
    for instance in persistent {
        let keys = sorted_keys(instance.entries.iter().map(|entry| entry.key))?;
        authorize(
            &mut result,
            &mut identities,
            ScopeView {
                kind: 11,
                run: instance.run,
                owner: instance.owner,
                resource_scope: instance.persistent_epoch,
                initial_clock: instance.initial_clock,
                final_clock: instance.final_clock,
                parameter: DeclarationParameter::PersistentInitialization(
                    PersistentInitialization::FactBacked,
                ),
                keys: keys.clone(),
            },
        )?;
        persistent_index.insert(
            (instance.owner, instance.persistent_epoch),
            (
                instance.initial_clock,
                instance.final_clock,
                keys.into_iter().collect::<BTreeSet<_>>(),
            ),
        );
        for entry in instance.entries {
            let mut fact = vec![101, 3, 11, instance.run];
            fact.extend(instance.owner.limbs());
            fact.push(instance.persistent_epoch);
            fact.extend(entry.key);
            fact.extend(entry.initial_value);
            fact.extend(entry.final_value);
            result.resources.sends.push(fact);
        }
    }
    let mut transaction_scopes = BTreeSet::new();
    let mut previous_final_clock = None;
    for transaction in transactions {
        if transaction.transaction_scope >= TRANSACTION_SCOPE_LIMIT
            || !transaction_scopes.insert(transaction.transaction_scope)
        {
            return Err(invalid("transaction scope exceeds 31 bits or repeats"));
        }
        if transaction.start_clock == 0
            || transaction.start_clock > transaction.final_clock
            || previous_final_clock.is_some_and(|previous| previous > transaction.start_clock)
        {
            return Err(invalid(
                "transaction clock intervals are invalid or overlap",
            ));
        }
        previous_final_clock = Some(transaction.final_clock);
        let mut warm_members = BTreeSet::new();
        for &(owner, key) in transaction.admitted_warm_slots {
            owner.validate()?;
            warm_members.insert((owner, key));
        }
        for (kind, selections) in [(12, transaction.transient), (13, transaction.warmth)] {
            for selection in selections {
                let keys = sorted_keys(selection.keys.iter().copied())?;
                authorize(
                    &mut result,
                    &mut identities,
                    ScopeView {
                        kind,
                        run: transaction.run,
                        owner: selection.owner,
                        resource_scope: transaction.transaction_scope,
                        initial_clock: transaction.start_clock,
                        final_clock: transaction.final_clock,
                        parameter: DeclarationParameter::TransactionLocal,
                        keys: keys.clone(),
                    },
                )?;
                if kind == 13 {
                    for key in keys {
                        let mut fact = vec![101, 3, 13, transaction.run];
                        fact.extend(selection.owner.limbs());
                        fact.push(transaction.transaction_scope);
                        fact.extend(key);
                        fact.push(u64::from(warm_members.contains(&(selection.owner, key))));
                        result.resources.sends.push(fact);
                    }
                }
            }
        }
        for selection in transaction.original {
            let keys = sorted_keys(selection.keys.iter().copied())?;
            let Some((initial_clock, final_clock, persistent_keys)) =
                persistent_index.get(&(selection.owner, selection.transaction_start_epoch))
            else {
                return Err(invalid(
                    "original snapshot has no admitted persistent instance",
                ));
            };
            if *initial_clock >= transaction.start_clock
                || *final_clock < transaction.final_clock
                || keys.iter().any(|key| !persistent_keys.contains(key))
            {
                return Err(invalid(
                    "original snapshot lies outside its persistent history boundary",
                ));
            }
            authorize(
                &mut result,
                &mut identities,
                ScopeView {
                    kind: 15,
                    run: transaction.run,
                    owner: selection.owner,
                    resource_scope: transaction.transaction_scope,
                    initial_clock: transaction.start_clock,
                    final_clock: transaction.final_clock,
                    parameter: DeclarationParameter::TransactionStartEpoch(
                        selection.transaction_start_epoch,
                    ),
                    keys,
                },
            )?;
        }
    }
    result.resources.sends.sort();
    Ok(result)
}
