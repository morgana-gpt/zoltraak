//! Typed account/storage advice for the existing authenticated provider engines.
//!
//! The inventory is not proof authority. `root::generate` executes and checks
//! the returned trie/auxiliary jobs; the complete message must then close. P
//! values are decoded by those engines, rather than installed from this input.
//! This first builder supports ordinary account histories with zero final
//! lifecycle flags. Runtime creation/replacement and deletion need the later
//! actual-manifest/final-history binding seam, and are not guessed here.
use super::root::{CatalogueState, ProviderJobs};
use crate::programs::evm::{
    admitted_message,
    root_auxiliary::{RootAuxiliaryJob, StateClosingEndpoint},
    trie_accounts::{
        AccountEndpoint, AccountFieldEndpoint, AccountFields, AccountTraversalJob, CodeIdentity,
        LifecycleEndpoint, ManifestEndpoint,
    },
    trie_storage::{StorageNodePreimage, StorageSlotEndpoint},
};
use crate::{Error, ErrorPath, ErrorType, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type NodePreimages = BTreeMap<[u64; 4], Vec<u8>>;

/// Same empty-code digest used by the account codec and code manifest source.
pub(super) const EMPTY_CODE_HASH: [u64; 4] = [
    0x7bfad8045d85a470,
    0xe500b653ca82273b,
    0x927e7db2dcc703c0,
    0xc5d2460186f7233c,
];

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AccountValue {
    pub nonce: u64,
    pub balance: [u64; 4],
    pub code_hash: [u64; 4],
    pub storage_root: [u64; 4],
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SlotValue {
    pub key: [u64; 4],
    pub before: [u64; 4],
    pub after: [u64; 4],
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AccountInput {
    pub address: [u64; 3],
    /// None names an asserted trie exclusion, never a failed/omitted lookup.
    pub before: Option<AccountValue>,
    pub after: Option<AccountValue>,
    pub slots: Vec<SlotValue>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AuxiliaryValue {
    /// Existing transient12, slot-warmth13 or account-warmth14 namespace.
    pub namespace: u64,
    pub owner: [u64; 3],
    pub key: [u64; 4],
    pub value: [u64; 4],
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderInput {
    pub old_root: [u64; 4],
    pub new_root: [u64; 4],
    pub accounts: Vec<AccountInput>,
    /// Exact requested final values, not initial-zero/warmth placeholders.
    pub auxiliary: Vec<AuxiliaryValue>,
}

fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason.into())
}
fn require(ok: bool, reason: impl Into<String>) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid(reason)) }
}
fn endpoint(value: [u64; 4]) -> AccountFieldEndpoint {
    AccountFieldEndpoint {
        timestamp: 0,
        value,
    }
}

pub(super) fn manifests(
    catalogue: &CatalogueState,
) -> Result<BTreeMap<[u64; 4], ManifestEndpoint>> {
    let mut result = BTreeMap::new();
    let mut handles = BTreeSet::new();
    for (&digest, &handle) in &catalogue.code_handles {
        require(
            handle != 0 && handles.insert(handle),
            "catalogue code handles are zero or repeated",
        )?;
        let mut rows = catalogue.memory.iter().filter(|entry| {
            let (namespace, owner, index) = *entry.0;
            let row = entry.1;
            namespace == 7 && owner == handle && index != 0 && row.len() == 9 && row[5..9] == digest
        });
        let (&(namespace, owner, size), row) = rows
            .next()
            .ok_or_else(|| invalid("catalogue digest lacks its actual current manifest history"))?;
        require(
            rows.next().is_none() && row[..4] == [1, namespace, owner, size],
            "catalogue manifest history is ambiguous or has a different RAM identity",
        )?;
        result.insert(
            digest,
            ManifestEndpoint {
                handle,
                size,
                timestamp: row[4],
                digest,
            },
        );
    }
    Ok(result)
}
pub(super) fn code_identity(
    digest: [u64; 4],
    manifests: &BTreeMap<[u64; 4], ManifestEndpoint>,
) -> Result<CodeIdentity> {
    if digest == EMPTY_CODE_HASH {
        return Ok(CodeIdentity { handle: 0, size: 0 });
    }
    let manifest = manifests.get(&digest)
        .ok_or_else(|| invalid("account code digest has no genuine catalogue manifest; late runtime binding is required"))?;
    Ok(CodeIdentity {
        handle: manifest.handle,
        size: manifest.size,
    })
}

pub(super) fn auxiliary_values(
    input: &ProviderInput,
) -> Result<BTreeMap<(u64, [u64; 3], [u64; 4]), &AuxiliaryValue>> {
    let mut auxiliary = BTreeMap::new();
    for value in &input.auxiliary {
        require(
            (12..=14).contains(&value.namespace)
                && value.owner[2] <= u64::from(u32::MAX)
                && (value.namespace != 14 || value.key == [0; 4])
                && (value.namespace == 12 || (value.value[0] <= 1 && value.value[1..] == [0; 3])),
            "auxiliary namespace/address/key/value shape differs",
        )?;
        require(
            auxiliary
                .insert((value.namespace, value.owner, value.key), value)
                .is_none(),
            "duplicate requested auxiliary state key",
        )?;
    }
    Ok(auxiliary)
}

pub(super) fn auxiliary_job(
    catalogue: &CatalogueState,
    input: &ProviderInput,
) -> Result<RootAuxiliaryJob> {
    let auxiliary = auxiliary_values(input)?;
    let auxiliary = RootAuxiliaryJob {
        admission: serde_json::from_value(serde_json::to_value(&catalogue.admission)?)?,
        state: auxiliary
            .into_values()
            .map(|value| StateClosingEndpoint {
                namespace: value.namespace,
                owner: value.owner,
                key: value.key,
                timestamp: 0,
                value: value.value,
            })
            .collect(),
        input_timestamps: vec![],
        history_timestamps: vec![],
        environment_timestamps: [0; 11],
    };
    Ok(auxiliary)
}

/// Build provider jobs for the literal catalogue admission and supplied P/Q cut.
///
/// No account/slot value or proof preimage is synthesized on lookup failure.
/// Only timestamps are provisional. All final field values are the requested Q
/// values; the original storage values are requested P values. Initial rows and
/// every used hash/RLP/account/slot relation still come from actual trie work.
/// The shared pool is borrowed here; the existing owned traversal job receives
/// its own preimages. Unused pool entries grant no resource authority.
///
/// The ordinary lifecycle constraint is C=D=T=R=0. Actual nonzero lifecycle
/// histories must fail finalization, rather than being translated from native
/// journal flags or silently discarded. Code deployment/deletion is a separate
/// explicit unsupported frontier until the actual final-provider seam exists.
/// All three account fields are requested, so each selected positive code hash
/// requires its genuine catalogue image even if an eventual reader uses less.
pub fn build(
    catalogue: &CatalogueState,
    input: &ProviderInput,
    node_preimages: &NodePreimages,
) -> Result<ProviderJobs> {
    admitted_message::normalize(&catalogue.admission)?;
    require(
        catalogue.next_owner != 0
            && catalogue.balance.get(&vec![27, catalogue.next_owner]) == Some(&1)
            && catalogue
                .balance
                .iter()
                .filter(|(row, count)| row.first() == Some(&27) && **count > 0)
                .count()
                == 1,
        "provider allocator is not the actual surviving catalogue27",
    )?;
    for root in [input.old_root, input.new_root] {
        require(
            node_preimages
                .get(&root)
                .is_some_and(|bytes| !bytes.is_empty()),
            "requested state root has no node preimage",
        )?;
    }
    let manifests = manifests(catalogue)?;
    let auxiliary = auxiliary_values(input)?;
    let mut addresses = BTreeSet::new();
    let mut accounts = Vec::with_capacity(input.accounts.len());
    for account in &input.accounts {
        require(
            account.address[2] <= u64::from(u32::MAX) && addresses.insert(account.address),
            "requested account address is wide or repeated",
        )?;
        require(
            auxiliary.contains_key(&(14, account.address, [0; 4])),
            "selected account lacks an explicit final warmth endpoint",
        )?;
        match (&account.before, &account.after) {
            (Some(_), None) => {
                return Err(invalid(
                    "account deletion needs actual final lifecycle/cache binding",
                ));
            }
            (Some(before), Some(after)) => require(
                before.code_hash == after.code_hash,
                "changed runtime code needs actual late manifest binding",
            )?,
            (None, Some(after)) => require(
                after.code_hash == EMPTY_CODE_HASH && after.nonce == 0,
                "new contract code/nonce needs actual creation lifecycle binding",
            )?,
            _ => {}
        }
        let before_hash = account
            .before
            .as_ref()
            .map_or(EMPTY_CODE_HASH, |value| value.code_hash);
        let initial_code = code_identity(before_hash, &manifests)?;
        let after_hash = account
            .after
            .as_ref()
            .map_or(EMPTY_CODE_HASH, |value| value.code_hash);
        let final_code = code_identity(after_hash, &manifests)?;
        let final_metadata = account.after.as_ref().map_or([0; 4], |value| {
            [value.nonce, final_code.handle, final_code.size, 1]
        });
        let mut slots = Vec::with_capacity(account.slots.len());
        let mut keys = BTreeSet::new();
        for slot in &account.slots {
            require(keys.insert(slot.key), "duplicate requested account slot")?;
            require(
                auxiliary.contains_key(&(13, account.address, slot.key)),
                "selected slot lacks an explicit final warmth endpoint",
            )?;
            require(
                (account.before.is_some() || slot.before == [0; 4])
                    && (account.after.is_some() || slot.after == [0; 4]),
                "asserted account exclusion has nonzero storage",
            )?;
            slots.push(StorageSlotEndpoint {
                slot: slot.key,
                current_value: slot.after,
                original_value: slot.before,
                current_timestamp: 0,
                original_timestamp: 0,
            });
        }
        if !slots.is_empty() {
            for value in [&account.before, &account.after].into_iter().flatten() {
                require(
                    node_preimages
                        .get(&value.storage_root)
                        .is_some_and(|bytes| !bytes.is_empty()),
                    "requested storage root has no node preimage",
                )?;
            }
        }
        accounts.push(AccountEndpoint {
            address: account.address,
            fields: AccountFields {
                balance: Some(endpoint(
                    account.after.as_ref().map_or([0; 4], |value| value.balance),
                )),
                code_hash: Some(endpoint(after_hash)),
                metadata: Some(endpoint(final_metadata)),
            },
            lifecycle: std::array::from_fn(|_| LifecycleEndpoint {
                timestamp: 0,
                value: 0,
            }),
            initial_code: Some(initial_code),
            slots,
        });
    }
    require(
        addresses.contains(&catalogue.admission.caller)
            && addresses.contains(&catalogue.admission.target),
        "root caller/recipient lack requested authenticated account openings",
    )?;
    let trie = AccountTraversalJob {
        run: catalogue.admission.run,
        scope_owner: [0; 3],
        generation: catalogue.admission.generation,
        next_owner: catalogue.next_owner,
        old_root: input.old_root,
        new_root: input.new_root,
        nodes: node_preimages
            .iter()
            .map(|(&digest, bytes)| StorageNodePreimage {
                digest,
                bytes: bytes.clone(),
            })
            .collect(),
        accounts,
        manifests: manifests.into_values().collect(),
    };
    let auxiliary = auxiliary_job(catalogue, input)?;
    Ok((trie, auxiliary))
}
