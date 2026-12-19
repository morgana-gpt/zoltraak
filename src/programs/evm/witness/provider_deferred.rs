//! Deferred authenticated provider construction over untrusted tentative P rows.
//!
//! Tentative rows are NOT component emissions or extra permissible boundaries.
//! They only let the witness generator run before the trie producer. The real
//! P/Q traversal must later reproduce every initial row exactly, consume actual
//! closing histories, chain the actual allocator, and pass complete validation.
use super::{
    provider::{self, ProviderInput},
    resources::{self, Ledger, ResourceKey},
    root::{CatalogueState, RootEntry},
};
use crate::dsl::Program;
use crate::programs::evm::{
    admitted_message,
    root_auxiliary::RootAuxiliaryJob,
    trie_accounts::{
        self, AccountEndpoint, AccountFieldEndpoint, AccountFields, AccountTraversalJob,
        CodeIdentity, LifecycleEndpoint, ManifestEndpoint,
    },
    trie_storage::{NodePreimageSource, StorageSlotEndpoint},
    validate,
};
use crate::{Error, ErrorPath, ErrorType, Result};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Advice retained until the real deferred traversal verifies it. No authority
/// is acquired by constructing this object or placing its rows in a Ledger.
pub struct TentativeState {
    pub(crate) run: u64,
    pub(crate) generation: u64,
    pub(crate) rows: Vec<Vec<u64>>,
}
pub struct DeferredEntry {
    pub entry: RootEntry,
    pub(crate) tentative: TentativeState,
}
/// First-pass frames stay private and borrow the exact immutable Program that
/// produced them. No serialized plan can construct a retained provider piece.
pub(crate) struct RetainedTrieFrames<'program> {
    program: &'program Program,
    selector_inputs: Vec<u64>,
    root_boundary: Vec<u64>,
    work: Vec<u64>,
    allocator_after: Vec<u64>,
    closing: BTreeMap<ResourceKey, Vec<u64>>,
    frames: Vec<Vec<Vec<u64>>>,
}
pub(crate) struct DeferredFinish<'program> {
    pub(crate) steps: Vec<Value>,
    pub(crate) retained: RetainedTrieFrames<'program>,
}
impl RetainedTrieFrames<'_> {
    pub(crate) fn follows(&self, step: &crate::programs::evm::message_plan::PlannedStep) -> bool {
        step.replacement_key.is_none()
            && matches!(
                &step.operation,
                crate::programs::evm::message_plan::Operation::Kernel { component, inputs }
                    if component == "root_state_selected" && inputs == &self.selector_inputs
            )
    }

    pub(crate) fn check_binding(
        &self,
        program: &Program,
        claim: &crate::programs::evm::message_witness::MessageClaim,
    ) -> Result<()> {
        require(
            std::ptr::eq(self.program, program),
            "retained trie frames belong to another Program",
        )?;
        let mut roots = vec![100, claim.admission.run, claim.admission.generation];
        roots.extend(claim.old_root);
        roots.extend(claim.new_root);
        require(
            self.root_boundary == roots
                && self.work.len() == 37
                && self.work[0..3] == [81, claim.admission.run, 1]
                && self.work[6] == claim.admission.generation
                && self.allocator_after == [27, claim.final_next_owner],
            "retained trie public/allocator boundary differs from the message",
        )?;
        let mut selector = vec![claim.admission.run, claim.admission.generation];
        selector.extend(claim.old_root);
        selector.extend(claim.new_root);
        selector.extend_from_slice(&self.work[12..21]);
        require(
            self.selector_inputs == selector,
            "retained trie work differs from its exact selector operation",
        )
    }

    pub(crate) fn into_frames(
        self,
        program: &Program,
        claim: &crate::programs::evm::message_witness::MessageClaim,
    ) -> Result<Vec<Vec<Vec<u64>>>> {
        self.check_binding(program, claim)?;
        Ok(self.frames)
    }

    /// Final refresh only seeds absent RAM rows; seed_initial never replaces
    /// existing rows, no KV/allocator write follows, and recipe finalization
    /// borrows Ledger immutably. These closing endpoints therefore stay exact,
    /// including current manifest rows. No timestamps are rewritten here.
    pub(crate) fn check_final_resources(&self, ledger: &Ledger) -> Result<()> {
        require(
            ledger.owned.get(&27) == Some(&self.allocator_after),
            "retained trie allocator changed after the provider ran",
        )?;
        for (key, expected) in &self.closing {
            require(
                ledger.lookup(key)?.as_ref() == Some(expected),
                "retained trie closing resource changed after the provider ran",
            )?;
        }
        Ok(())
    }
}
pub(crate) struct Initial {
    pub(crate) tentative: TentativeState,
    pub(crate) auxiliary: RootAuxiliaryJob,
}
fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason.into())
}
fn require(ok: bool, reason: impl Into<String>) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid(reason)) }
}
fn key(kind: u64, owner: [u64; 3], generation: u64, field: [u64; 4]) -> ResourceKey {
    ResourceKey::Kv {
        kind,
        owner,
        scope: generation,
        key: field,
    }
}
fn row(kind: u64, owner: [u64; 3], generation: u64, field: [u64; 4], value: [u64; 4]) -> Vec<u64> {
    let mut row = vec![1, kind];
    row.extend(owner);
    row.push(generation);
    row.extend(field);
    row.push(0);
    row.extend(value);
    row
}
fn rows_by_key(
    rows: impl IntoIterator<Item = Vec<u64>>,
) -> Result<BTreeMap<ResourceKey, Vec<u64>>> {
    let mut result = BTreeMap::new();
    for row in rows {
        require(
            row.len() == 15 && matches!(row.get(1), Some(11 | 15 | 16 | 22)),
            "deferred state row is not exact account/storage/lifecycle KV15",
        )?;
        let key = resources::resource_key(&row)?;
        require(
            result.insert(key, row).is_none(),
            "duplicate deferred state resource key",
        )?;
    }
    Ok(result)
}
fn read(
    ledger: &Ledger,
    kind: u64,
    owner: [u64; 3],
    generation: u64,
    field: [u64; 4],
) -> Result<Vec<u64>> {
    let k = key(kind, owner, generation, field);
    let r = ledger
        .lookup(&k)?
        .ok_or_else(|| invalid(format!("missing actual closing KV: {k:?}")))?;
    require(
        resources::resource_key(&r)? == k,
        "closing KV lookup changed identity",
    )?;
    Ok(r)
}

/// Construct tentative values only from explicit P snapshots and genuine P
/// catalogue identities. Actual trie execution, not this host decoding, must
/// authenticate them before any MessageWitness can be returned.
pub(crate) fn initial(catalogue: &CatalogueState, input: &ProviderInput) -> Result<Initial> {
    admitted_message::normalize(&catalogue.admission)?;
    let manifests = provider::manifests(catalogue)?;
    let p_hashes: BTreeSet<_> = input
        .accounts
        .iter()
        .filter_map(|a| a.before.as_ref())
        .map(|a| a.code_hash)
        .filter(|h| *h != provider::EMPTY_CODE_HASH)
        .collect();
    require(
        manifests.keys().all(|h| p_hashes.contains(h)),
        "deferred entry catalogue must contain P code only, not future Q runtime code",
    )?;
    let auxiliary = provider::auxiliary_values(input)?;
    let mut addresses = BTreeSet::new();
    let mut rows = vec![];
    let generation = catalogue.admission.generation;
    for account in &input.accounts {
        require(
            account.address[2] <= u64::from(u32::MAX) && addresses.insert(account.address),
            "tentative account address is wide or repeated",
        )?;
        require(
            auxiliary.contains_key(&(14, account.address, [0; 4])),
            "tentative account lacks explicit final warmth",
        )?;
        let hash = account
            .before
            .as_ref()
            .map_or(provider::EMPTY_CODE_HASH, |v| v.code_hash);
        let code = provider::code_identity(hash, &manifests)?;
        let metadata = account
            .before
            .as_ref()
            .map_or([0; 4], |v| [v.nonce, code.handle, code.size, 1]);
        rows.push(row(
            16,
            account.address,
            generation,
            [0; 4],
            account.before.as_ref().map_or([0; 4], |v| v.balance),
        ));
        rows.push(row(16, account.address, generation, [1, 0, 0, 0], hash));
        rows.push(row(16, account.address, generation, [2, 0, 0, 0], metadata));
        for field in 0..4 {
            rows.push(row(
                22,
                account.address,
                generation,
                [field, 0, 0, 0],
                [0; 4],
            ));
        }
        let mut keys = BTreeSet::new();
        for slot in &account.slots {
            require(
                keys.insert(slot.key) && auxiliary.contains_key(&(13, account.address, slot.key)),
                "tentative slot is duplicated or lacks final warmth",
            )?;
            require(
                account.before.is_some() || slot.before == [0; 4],
                "asserted P account exclusion has nonzero storage",
            )?;
            for kind in [11, 15] {
                rows.push(row(
                    kind,
                    account.address,
                    generation,
                    slot.key,
                    slot.before,
                ));
            }
        }
    }
    require(
        addresses.contains(&catalogue.admission.caller)
            && addresses.contains(&catalogue.admission.target),
        "tentative root caller/recipient opening is missing",
    )?;
    let rows = rows_by_key(rows)?.into_values().collect();
    Ok(Initial {
        tentative: TentativeState {
            run: catalogue.admission.run,
            generation,
            rows,
        },
        auxiliary: provider::auxiliary_job(catalogue, input)?,
    })
}

fn actual_manifests(ledger: &Ledger) -> Result<BTreeMap<(u64, u64), ManifestEndpoint>> {
    let mut result = BTreeMap::new();
    let mut handles = BTreeSet::new();
    for (&(namespace, handle, size), r) in &ledger.memory {
        if namespace != 7 || handle == 0 || size == 0 {
            continue;
        }
        require(
            r.len() == 9 && r[..4] == [1, 7, handle, size] && handles.insert(handle),
            "actual code manifest identity is ambiguous",
        )?;
        result.insert(
            (handle, size),
            ManifestEndpoint {
                handle,
                size,
                timestamp: r[4],
                digest: r[5..9].try_into().unwrap(),
            },
        );
    }
    Ok(result)
}
fn check_code(
    metadata: &[u64],
    hash: [u64; 4],
    manifests: &BTreeMap<(u64, u64), ManifestEndpoint>,
) -> Result<()> {
    if metadata[13] == 0 {
        require(
            metadata[12] == 0 && hash == provider::EMPTY_CODE_HASH,
            "empty actual code identity/hash differs",
        )
    } else {
        let manifest = manifests
            .get(&(metadata[12], metadata[13]))
            .ok_or_else(|| invalid("actual account handle lacks a genuine current manifest"))?;
        require(
            manifest.digest == hash,
            "actual code manifest hash differs from account history",
        )
    }
}
fn endpoint(row: &[u64]) -> AccountFieldEndpoint {
    AccountFieldEndpoint {
        timestamp: row[10],
        value: row[11..15].try_into().unwrap(),
    }
}
fn root_cursor(account: &Option<provider::AccountValue>) -> Vec<u64> {
    match account {
        Some(v) => {
            let mut r = vec![1, 0, 0, 2];
            r.extend(v.storage_root);
            r
        }
        None => vec![0; 8],
    }
}

/// Execute the genuine P/Q provider AFTER root completion/rollback. Nothing is
/// accepted from tentative state: all initial rows must match actual emissions,
/// every final row must match current RCS histories, and final whole-message
/// checks remain mandatory on the retained actual frames. Valid Q absence
/// retains private cached metadata/storage/lifecycle until the source terminal
/// decides deletion; it never substitutes Q zeros.
pub(crate) fn finish<'program>(
    program: &'program Program,
    names: &[String],
    ledger: &mut Ledger,
    input: &ProviderInput,
    nodes: &dyn NodePreimageSource,
    tentative: &TentativeState,
) -> Result<DeferredFinish<'program>> {
    require(
        ledger.pending.is_none()
            && ledger.control.is_empty()
            && ledger.child_leases.is_empty()
            && ledger.owned.len() == 1
            && ledger.owned.contains_key(&27),
        "deferred provider requires the completed actual root frontier",
    )?;
    let allocator = ledger.owned[&27].clone();
    require(
        allocator.len() == 2 && allocator[0] == 27,
        "deferred provider allocator schema",
    )?;
    let seeds = rows_by_key(tentative.rows.clone())?;
    let manifests = actual_manifests(ledger)?;
    let mut accounts = vec![];
    let mut closing = vec![];
    let mut inventory = BTreeMap::new();
    for account in &input.accounts {
        require(
            inventory.insert(account.address, account).is_none(),
            "duplicate deferred final account",
        )?;
        let owner = account.address;
        let generation = tentative.generation;
        let balance = read(ledger, 16, owner, generation, [0; 4])?;
        let hash = read(ledger, 16, owner, generation, [1, 0, 0, 0])?;
        let metadata = read(ledger, 16, owner, generation, [2, 0, 0, 0])?;
        let hash_value = hash[11..15].try_into().unwrap();
        require(metadata[14] <= 1, "actual account existence is not a bit")?;
        check_code(&metadata, hash_value, &manifests)?;
        if let Some(q) = &account.after {
            require(
                balance[11..15] == q.balance
                    && hash_value == q.code_hash
                    && metadata[11] == q.nonce
                    && metadata[14] == 1,
                "actual committed account values differ from requested Q",
            )?;
        }
        closing.extend([balance.clone(), hash.clone(), metadata.clone()]);
        let initial_metadata = seeds
            .get(&key(16, owner, generation, [2, 0, 0, 0]))
            .ok_or_else(|| invalid("initial metadata seed is missing"))?;
        let initial_hash = seeds
            .get(&key(16, owner, generation, [1, 0, 0, 0]))
            .ok_or_else(|| invalid("initial hash seed is missing"))?;
        check_code(
            initial_metadata,
            initial_hash[11..15].try_into().unwrap(),
            &manifests,
        )?;
        let mut lifecycle = vec![];
        for field in 0..4 {
            let r = read(ledger, 22, owner, generation, [field, 0, 0, 0])?;
            require(
                r[11] <= 1 && r[12..15] == [0; 3],
                "actual lifecycle row is not a canonical bit",
            )?;
            lifecycle.push(LifecycleEndpoint {
                timestamp: r[10],
                value: r[11],
            });
            closing.push(r);
        }
        let mut slots = vec![];
        for slot in &account.slots {
            require(
                account.after.is_some() || slot.after == [0; 4],
                "asserted Q account exclusion has nonzero committed storage",
            )?;
            // Q absence does not zero the private current row used for discard.
            let current = read(ledger, 11, owner, generation, slot.key)?;
            let original = read(ledger, 15, owner, generation, slot.key)?;
            require(
                original[11..15] == slot.before,
                "actual original storage differs from P",
            )?;
            if account.after.is_some() {
                require(
                    current[11..15] == slot.after,
                    "actual committed storage differs from Q",
                )?;
            }
            slots.push(StorageSlotEndpoint {
                slot: slot.key,
                current_value: current[11..15].try_into().unwrap(),
                original_value: original[11..15].try_into().unwrap(),
                current_timestamp: current[10],
                original_timestamp: original[10],
            });
            closing.extend([current, original]);
        }
        accounts.push(AccountEndpoint {
            address: owner,
            fields: AccountFields {
                balance: Some(endpoint(&balance)),
                code_hash: Some(endpoint(&hash)),
                metadata: Some(endpoint(&metadata)),
            },
            lifecycle: lifecycle
                .try_into()
                .map_err(|_| invalid("lifecycle arity differs"))?,
            initial_code: Some(CodeIdentity {
                handle: initial_metadata[12],
                size: initial_metadata[13],
            }),
            slots,
        });
    }
    for value in &input.auxiliary {
        let actual = read(
            ledger,
            value.namespace,
            value.owner,
            tentative.generation,
            value.key,
        )?;
        require(
            actual[11..15] == value.value,
            "actual auxiliary final value differs from requested Q advice",
        )?;
    }
    let job = AccountTraversalJob {
        run: tentative.run,
        scope_owner: [0; 3],
        generation: tentative.generation,
        next_owner: allocator[1],
        old_root: input.old_root,
        new_root: input.new_root,
        nodes: vec![],
        accounts,
        manifests: manifests.into_values().collect(),
    };
    let trie = trie_accounts::execute_with_node_source(program, names, job, nodes)?;
    trie.validate(program)?;
    let emitted = trie
        .report
        .initial_account
        .iter()
        .chain(&trie.report.initial_lifecycle)
        .map(|r| r.to_tuple())
        .chain(
            trie.report
                .initial_current
                .iter()
                .chain(&trie.report.initial_original)
                .map(|r| r.to_tuple()),
        );
    require(
        rows_by_key(emitted)? == seeds,
        "actual trie initial rows differ from tentative P advice",
    )?;
    let final_rows = trie
        .report
        .final_account
        .iter()
        .chain(&trie.report.final_lifecycle)
        .map(|r| r.to_tuple())
        .chain(
            trie.report
                .final_current
                .iter()
                .chain(&trie.report.final_original)
                .map(|r| r.to_tuple()),
        );
    let mut closing = rows_by_key(closing)?;
    require(
        rows_by_key(final_rows)? == closing,
        "trie closing rows differ from actual RCS histories",
    )?;
    for work in &trie.report.delegated_storage {
        let owner: [u64; 3] = work[3..6].try_into().unwrap();
        let account = inventory
            .get(&owner)
            .ok_or_else(|| invalid("trie storage work names an unknown account"))?;
        let old = root_cursor(&account.before);
        let new = if account.after.is_some() {
            root_cursor(&account.after)
        } else {
            old.clone()
        };
        let role = if account.after.is_some() { 0 } else { 2 };
        require(
            work[2] == role && work[21..29] == old && work[29..37] == new,
            "actual account presence/storage roots differ from P/Q inventory",
        )?;
    }
    require(
        trie.report.allocator_before == allocator
            && trie.report.allocator_after.len() == 2
            && trie.report.allocator_after[0] == 27
            && trie.report.allocator_after[1] >= allocator[1],
        "deferred trie allocator does not chain from actual outgoing27",
    )?;
    for before in &trie.report.manifest_before {
        require(
            ledger.memory.get(&(7, before.handle, before.size)) == Some(&before.to_tuple()),
            "deferred trie substituted a manifest history",
        )?;
    }
    let mut inputs = vec![tentative.run, tentative.generation];
    inputs.extend(input.old_root);
    inputs.extend(input.new_root);
    inputs.extend_from_slice(&trie.report.work[12..21]);
    let id = names
        .iter()
        .position(|n| n == "root_state_selected")
        .ok_or_else(|| invalid("missing root_state_selected"))?;
    let selected = program.run(id as u32, &inputs, |_, _, _, _| {
        Err(invalid("unexpected root selector advice"))
    })?;
    validate::local_frames(&program.source, &selected.frames)?;
    let messages = validate::word_messages(&program.source, &selected.frames)?;
    let mut roots = vec![100, tentative.run, tentative.generation];
    roots.extend(input.old_root);
    roots.extend(input.new_root);
    require(
        messages.sends.as_slice() == std::slice::from_ref(&trie.report.work)
            && messages.receives.as_slice() == std::slice::from_ref(&roots),
        "root selector does not bind the actual deferred trie work",
    )?;
    // Provider direction is final histories IN, initial histories OUT: retain
    // actual Q bookkeeping, and advance only genuinely emitted readonly/27 rows.
    for after in &trie.report.manifest_after {
        let row = after.to_tuple();
        require(
            closing.insert(resources::resource_key(&row)?, row.clone()).is_none(),
            "deferred trie repeats a closing manifest resource",
        )?;
        ledger
            .memory
            .insert((7, after.handle, after.size), row);
    }
    ledger.owned.insert(27, trie.report.allocator_after.clone());
    ledger.audits.push(json!({"component":"deferred trie provider","tentative_initial_rows_checked":true,
        "allocator_before":trie.report.allocator_before,"allocator_after":trie.report.allocator_after}));
    let retained = RetainedTrieFrames {
        program,
        selector_inputs: inputs.clone(),
        root_boundary: roots,
        work: trie.report.work.clone(),
        allocator_after: trie.report.allocator_after.clone(),
        closing,
        frames: trie.frames,
    };
    Ok(DeferredFinish {
        steps: vec![json!({"replacement_key":null,"operation":{"kind":"kernel","component":"root_state_selected","inputs":inputs}})],
        retained,
    })
}
