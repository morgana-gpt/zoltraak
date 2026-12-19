//! Account traversal composes actual account terminals and their exact storage
//! work with the shared concrete trie engine. Code manifest histories remain
//! an explicit before/after interface to genuine external code declarations.
use super::trie_shared::message;
use super::trie_storage::{StorageNodePreimage, StorageRecord, StorageSlotEndpoint, bind_storage};
use super::trie_traversal::{
    self, ChildWork, Engine, LeafInfo, Terminal, TrieViewReport, invalid, order, packet,
    prepare_key,
};
use crate::Result;
use crate::dsl::Program;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AccountFieldEndpoint {
    pub timestamp: u64,
    pub value: [u64; 4],
}
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AccountFields {
    #[serde(default)]
    pub balance: Option<AccountFieldEndpoint>,
    #[serde(default)]
    pub code_hash: Option<AccountFieldEndpoint>,
    #[serde(default)]
    pub metadata: Option<AccountFieldEndpoint>,
}
impl AccountFields {
    fn mask(&self) -> u64 {
        u64::from(self.balance.is_some())
            + 2 * u64::from(self.code_hash.is_some())
            + 4 * u64::from(self.metadata.is_some())
    }
    fn field(&self, key: usize) -> Option<&AccountFieldEndpoint> {
        match key {
            0 => self.balance.as_ref(),
            1 => self.code_hash.as_ref(),
            _ => self.metadata.as_ref(),
        }
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LifecycleEndpoint {
    pub timestamp: u64,
    pub value: u64,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CodeIdentity {
    pub handle: u64,
    pub size: u64,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AccountEndpoint {
    pub address: [u64; 3],
    pub fields: AccountFields,
    pub lifecycle: [LifecycleEndpoint; 4],
    #[serde(default)]
    pub initial_code: Option<CodeIdentity>,
    #[serde(default)]
    pub slots: Vec<StorageSlotEndpoint>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestEndpoint {
    pub handle: u64,
    pub size: u64,
    pub timestamp: u64,
    pub digest: [u64; 4],
}
impl ManifestEndpoint {
    pub fn to_tuple(&self) -> Vec<u64> {
        let mut t = vec![1, 7, self.handle, self.size, self.timestamp];
        t.extend(self.digest);
        t
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountTraversalJob {
    pub run: u64,
    pub scope_owner: [u64; 3],
    pub generation: u64,
    pub next_owner: u64,
    pub old_root: [u64; 4],
    pub new_root: [u64; 4],
    pub nodes: Vec<StorageNodePreimage>,
    pub accounts: Vec<AccountEndpoint>,
    #[serde(default)]
    pub manifests: Vec<ManifestEndpoint>,
}
#[derive(Clone, Serialize)]
pub struct AccountRecord {
    pub namespace: u64,
    pub owner: [u64; 3],
    pub generation: u64,
    pub key: u64,
    pub timestamp: u64,
    pub value: [u64; 4],
}
impl AccountRecord {
    pub fn to_tuple(&self) -> Vec<u64> {
        let mut t = vec![1, self.namespace];
        t.extend(self.owner);
        t.extend([self.generation, self.key, 0, 0, 0, self.timestamp]);
        t.extend(self.value);
        t
    }
}
#[derive(Serialize)]
pub struct AccountTraversalReport {
    pub work: Vec<u64>,
    pub allocator_before: Vec<u64>,
    pub allocator_after: Vec<u64>,
    pub final_account: Vec<AccountRecord>,
    pub initial_account: Vec<AccountRecord>,
    pub final_lifecycle: Vec<AccountRecord>,
    pub initial_lifecycle: Vec<AccountRecord>,
    pub final_current: Vec<StorageRecord>,
    pub final_original: Vec<StorageRecord>,
    pub initial_current: Vec<StorageRecord>,
    pub initial_original: Vec<StorageRecord>,
    pub manifest_before: Vec<ManifestEndpoint>,
    pub manifest_after: Vec<ManifestEndpoint>,
    pub delegated_storage: Vec<Vec<u64>>,
    pub views: Vec<TrieViewReport>,
    pub component_visits: BTreeMap<String, usize>,
}
impl AccountTraversalReport {
    pub fn initial_boundary(&self) -> Vec<Vec<u64>> {
        let mut rows = vec![self.work.clone(), self.allocator_before.clone()];
        rows.extend(self.final_account.iter().map(AccountRecord::to_tuple));
        rows.extend(self.final_lifecycle.iter().map(AccountRecord::to_tuple));
        rows.extend(self.final_current.iter().map(StorageRecord::to_tuple));
        rows.extend(self.final_original.iter().map(StorageRecord::to_tuple));
        rows.extend(self.manifest_before.iter().map(ManifestEndpoint::to_tuple));
        rows
    }
    pub fn final_boundary(&self) -> Vec<Vec<u64>> {
        let mut rows = vec![self.allocator_after.clone()];
        rows.extend(self.initial_account.iter().map(AccountRecord::to_tuple));
        rows.extend(self.initial_lifecycle.iter().map(AccountRecord::to_tuple));
        rows.extend(self.initial_current.iter().map(StorageRecord::to_tuple));
        rows.extend(self.initial_original.iter().map(StorageRecord::to_tuple));
        rows.extend(self.manifest_after.iter().map(ManifestEndpoint::to_tuple));
        rows
    }
}
pub struct AccountTraversalExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: AccountTraversalReport,
}
impl AccountTraversalExecution {
    pub fn validate(&self, program: &Program) -> Result<()> {
        let report = &self.report;
        if report.work.len() != 37
            || report.work[0] != 81
            || report.work[2] != 1
            || report.work[7] != 0
            || report.work[8..12] != [0; 4]
        {
            return Err(invalid("account report root-work profile"));
        }
        let count = report.work[12] as usize;
        let generation = report.work[6];
        let mut life_sets = vec![];
        for (rows, initial) in [
            (&report.final_lifecycle, false),
            (&report.initial_lifecycle, true),
        ] {
            let mut groups = BTreeMap::<[u64; 3], BTreeSet<u64>>::new();
            for row in rows {
                if row.namespace != 22
                    || row.generation != generation
                    || row.key > 3
                    || row.value[0] > 1
                    || row.value[1..] != [0; 3]
                    || (initial && (row.timestamp != 0 || row.value != [0; 4]))
                    || !groups.entry(row.owner).or_default().insert(row.key)
                {
                    return Err(invalid("account report lifecycle endpoints"));
                }
            }
            if groups.len() != count || groups.values().any(|keys| keys.len() != 4) {
                return Err(invalid("account report lifecycle coverage"));
            }
            life_sets.push(groups.keys().copied().collect::<BTreeSet<_>>());
        }
        if life_sets[0] != life_sets[1] {
            return Err(invalid("account report lifecycle identities"));
        }
        let owners = &life_sets[0];
        let mut account_sets = vec![];
        for (rows, initial) in [
            (&report.final_account, false),
            (&report.initial_account, true),
        ] {
            let mut keys = BTreeSet::new();
            for row in rows {
                if row.namespace != 16
                    || row.generation != generation
                    || row.key > 2
                    || !owners.contains(&row.owner)
                    || (initial && row.timestamp != 0)
                    || !keys.insert((row.owner, row.key))
                {
                    return Err(invalid("account report owned field identity"));
                }
            }
            if keys
                .iter()
                .any(|(owner, key)| *key == 1 && !keys.contains(&(*owner, 2)))
            {
                return Err(invalid("account report hash ownership requires metadata"));
            }
            account_sets.push(keys);
        }
        if account_sets[0] != account_sets[1] {
            return Err(invalid("account report omitted fields became outputs"));
        }
        let mut storage_sets = vec![];
        for (rows, space, initial) in [
            (&report.final_current, 11, false),
            (&report.final_original, 15, false),
            (&report.initial_current, 11, true),
            (&report.initial_original, 15, true),
        ] {
            let mut keys = BTreeSet::new();
            for row in rows {
                if row.namespace != space
                    || row.generation != generation
                    || !owners.contains(&row.owner)
                    || (initial && row.timestamp != 0)
                    || !keys.insert((row.owner, row.slot))
                {
                    return Err(invalid("account report storage endpoints"));
                }
            }
            storage_sets.push(keys);
        }
        if storage_sets.windows(2).any(|pair| pair[0] != pair[1]) {
            return Err(invalid("account report storage key sets"));
        }
        let mut before = BTreeMap::new();
        for row in &report.manifest_before {
            if row.handle == 0 || row.size == 0 || before.insert(row.handle, row).is_some() {
                return Err(invalid("account report manifest before identity"));
            }
        }
        if before.len() != report.manifest_after.len() {
            return Err(invalid("account report manifest coverage"));
        }
        let mut seen = BTreeSet::new();
        for row in &report.manifest_after {
            let old = before
                .get(&row.handle)
                .ok_or_else(|| invalid("account report manifest after identity"))?;
            if !seen.insert(row.handle)
                || row.size != old.size
                || row.digest != old.digest
                || row.timestamp <= old.timestamp
            {
                return Err(invalid("account report manifest readonly timeline"));
            }
        }
        if report.delegated_storage.len() != count
            || report.delegated_storage.iter().any(|work| {
                work.len() != 37
                    || !matches!(work[2], 0 | 2)
                    || work[7] != 0
                    || work[8..12] != [0; 4]
            })
        {
            return Err(invalid("account report storage delegation count/profile"));
        }
        let messages = super::validate::word_messages(&program.source, &self.frames)?;
        let mut delegated_owners = BTreeSet::new();
        for work in &report.delegated_storage {
            let owner: [u64; 3] = work[3..6].try_into().unwrap();
            if work[1] != report.work[1]
                || work[6] != generation
                || !owners.contains(&owner)
                || !delegated_owners.insert(owner)
                || !messages.sends.contains(work)
                || !messages.receives.contains(work)
            {
                return Err(invalid(
                    "account report storage work is not an actual consumed message",
                ));
            }
            let selected = storage_sets[0]
                .iter()
                .filter(|(address, _)| *address == owner)
                .count();
            if work[12] != selected as u64 {
                return Err(invalid("account report delegated slot count"));
            }
        }
        trie_traversal::validate_boundary(
            program,
            &self.frames,
            report.initial_boundary(),
            report.final_boundary(),
            &report.views,
        )
    }
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}
struct AccountData {
    endpoint: AccountEndpoint,
    slots: Vec<usize>,
}
struct ManifestTimeline {
    before: ManifestEndpoint,
    current: u64,
    used: bool,
}
struct AccountTerminal {
    accounts: BTreeMap<usize, AccountData>,
    slots: BTreeMap<usize, StorageSlotEndpoint>,
    manifests: BTreeMap<u64, ManifestTimeline>,
    initial_account: Vec<AccountRecord>,
    initial_lifecycle: Vec<AccountRecord>,
    initial_current: Vec<StorageRecord>,
    initial_original: Vec<StorageRecord>,
    delegated: Vec<Vec<u64>>,
}
impl AccountTerminal {
    fn code_block(&mut self, identity: CodeIdentity, active: bool) -> Result<[u64; 4]> {
        if !active {
            return Ok([0; 4]);
        }
        if identity.size == 0 {
            if identity.handle != 0 {
                return Err(invalid("empty code identity must use handle0"));
            }
            return Ok([0; 4]);
        }
        if identity.handle == 0 {
            return Err(invalid("positive code identity requires nonzero handle"));
        }
        let timeline = self
            .manifests
            .get_mut(&identity.handle)
            .ok_or_else(|| invalid("missing genuine code manifest before endpoint"))?;
        let previous = timeline.current;
        let next = previous
            .checked_add(1)
            .ok_or_else(|| invalid("code manifest reader timestamp overflow"))?;
        timeline.current = next;
        timeline.used = true;
        Ok([identity.handle, identity.size, previous, next])
    }
    fn account_leaf(leaf: &LeafInfo) -> Vec<u64> {
        let s = &leaf.summary;
        let mut block = vec![s[3], s[2], s[4], s[5], s[8]];
        block.extend(&s[9..19]);
        block.extend(leaf.values);
        block
    }
    fn bind_account(
        &mut self,
        engine: &mut Engine<'_>,
        work: &[u64],
        key: usize,
    ) -> Result<Vec<ChildWork>> {
        let data = self
            .accounts
            .get(&key)
            .ok_or_else(|| invalid("account terminal key family mismatch"))?;
        let endpoint = data.endpoint.clone();
        let selected = data.slots.clone();
        let fields = &endpoint.fields;
        let old = &work[21..29];
        let new = &work[29..37];
        if !matches!(old[0], 0 | 5) || !matches!(new[0], 0 | 5) {
            return Err(invalid("account terminal is not empty/leaf"));
        }
        let old_present = old[0] == 5;
        let new_present = new[0] == 5;
        let shared = old_present && new_present && old[1] == new[1];
        let old_leaf = if old_present {
            Some(engine.leaf(old[1])?)
        } else {
            None
        };
        let new_leaf = if new_present {
            Some(engine.leaf(new[1])?)
        } else {
            None
        };
        let owns_metadata = fields.metadata.is_some();
        let mut args = vec![work[1]];
        args.extend(&work[3..6]);
        args.push(work[6]);
        args.extend(endpoint.address);
        args.extend(&work[8..12]);
        args.push(fields.mask());
        for index in 0..3 {
            args.push(fields.field(index).map_or(0, |field| field.timestamp));
        }
        args.extend(endpoint.lifecycle.iter().map(|state| state.timestamp));
        args.extend(endpoint.lifecycle.iter().map(|state| state.value));
        args.push(selected.len() as u64);
        args.extend(
            selected
                .first()
                .map_or([0; 4], |&index| engine.keys[index].digest),
        );
        args.extend(
            selected
                .last()
                .map_or([0; 4], |&index| engine.keys[index].digest),
        );
        if old_present {
            let identity = if owns_metadata {
                endpoint.initial_code.clone().ok_or_else(|| {
                    invalid("owned initial metadata requires explicit code identity")
                })?
            } else {
                CodeIdentity { handle: 0, size: 0 }
            };
            args.extend(self.code_block(identity, owns_metadata)?);
        }
        let raw_metadata = fields.metadata.as_ref().map_or([0; 4], |field| field.value);
        if new_present {
            args.extend(self.code_block(
                CodeIdentity {
                    handle: raw_metadata[1],
                    size: raw_metadata[2],
                },
                owns_metadata,
            )?);
        } else {
            args.extend(fields.balance.as_ref().map_or([0; 4], |field| field.value));
            args.extend(
                fields
                    .code_hash
                    .as_ref()
                    .map_or([0; 4], |field| field.value),
            );
            args.extend(raw_metadata);
        }
        if let Some(leaf) = &old_leaf {
            args.extend(Self::account_leaf(leaf));
        }
        if new_present && !shared {
            args.extend(Self::account_leaf(new_leaf.as_ref().unwrap()));
        }
        let suffix = if !old_present {
            if new_present {
                "empty_leaf"
            } else {
                "empty_empty"
            }
        } else if !new_present {
            "leaf_empty"
        } else if shared {
            "shared_leaf_leaf"
        } else {
            "distinct_leaf_leaf"
        };
        let messages = engine.invoke_cached(&format!("trie_account_value_{suffix}"), &args, key)?;
        for tuple in &messages.sends {
            if tuple.len() != 15 || tuple[0] != 1 || !matches!(tuple[1], 16 | 22) {
                continue;
            }
            let record = AccountRecord {
                namespace: tuple[1],
                owner: tuple[2..5].try_into().unwrap(),
                generation: tuple[5],
                key: tuple[6],
                timestamp: tuple[10],
                value: tuple[11..15].try_into().unwrap(),
            };
            if tuple[1] == 22 {
                self.initial_lifecycle.push(record);
            } else if fields.field(tuple[6] as usize).is_some() {
                self.initial_account.push(record);
            }
        }
        let child = message(&messages.sends, 81)?;
        self.delegated.push(child.clone());
        Ok(vec![ChildWork {
            work: child,
            selected,
        }])
    }
}
impl Terminal for AccountTerminal {
    fn bind(
        &mut self,
        engine: &mut Engine<'_>,
        work: &[u64],
        key: usize,
    ) -> Result<Vec<ChildWork>> {
        if work[2] == 1 {
            return self.bind_account(engine, work, key);
        }
        let endpoint = self
            .slots
            .get(&key)
            .ok_or_else(|| invalid("storage terminal key family mismatch"))?;
        let (current, original) = bind_storage(engine, work, key, endpoint)?;
        self.initial_current.extend(current);
        self.initial_original.extend(original);
        Ok(vec![])
    }
}

fn check_job_bounds(job: &AccountTraversalJob) -> Result<()> {
    if job.scope_owner[2] > u64::from(u32::MAX)
        || job.next_owner == 0
        || job.next_owner == u64::MAX
        || job.accounts.len() > u32::MAX as usize
    {
        return Err(invalid("account traversal scope/count/allocator bounds"));
    }
    Ok(())
}

/// One account-root capability and actual VM endpoints are input resources.
/// Manifest before/after endpoints remain open to their genuine code producers.
pub fn execute(
    program: &Program,
    names: &[String],
    mut job: AccountTraversalJob,
) -> Result<AccountTraversalExecution> {
    check_job_bounds(&job)?;
    let mut preimages = BTreeMap::new();
    for node in std::mem::take(&mut job.nodes) {
        if let Some(old) = preimages.insert(node.digest, node.bytes.clone()) {
            if old != node.bytes {
                return Err(invalid("ambiguous trie-node preimage"));
            }
        }
    }
    execute_with_node_source(program, names, job, &preimages)
}

/// Traverse using borrowed node advice. Supplied bytes retain the same actual
/// opened-node parser/hash checks; this is not an unchecked trusted index API.
/// Legacy jobs use execute(), which checks their explicit preimage collection.
pub fn execute_with_node_source(
    program: &Program,
    names: &[String],
    job: AccountTraversalJob,
    preimages: &dyn super::trie_storage::NodePreimageSource,
) -> Result<AccountTraversalExecution> {
    check_job_bounds(&job)?;
    if !job.nodes.is_empty() {
        return Err(invalid("borrowed traversal cannot also carry owned node advice"));
    }
    let mut addresses = BTreeSet::new();
    let mut routed = vec![];
    for account in job.accounts {
        if account.address[2] > u64::from(u32::MAX)
            || !addresses.insert(account.address)
            || account.slots.len() > u32::MAX as usize
        {
            return Err(invalid("account address uniqueness/width or slot count"));
        }
        if account.fields.code_hash.is_some() && account.fields.metadata.is_none() {
            return Err(invalid("account hash ownership requires metadata"));
        }
        if account.lifecycle.iter().any(|state| state.value > 1) {
            return Err(invalid(
                "account lifecycle endpoints must be canonical bits",
            ));
        }
        let key = prepare_key(
            program,
            names,
            "trie_hash_address",
            account.address.to_vec(),
        )?;
        routed.push((key, account));
    }
    routed.sort_by_key(|(key, _)| order(key.digest));
    if routed
        .windows(2)
        .any(|pair| pair[0].0.digest == pair[1].0.digest)
    {
        return Err(invalid("distinct addresses have a secure-key collision"));
    }
    let root_count = routed.len();
    let mut keys = vec![];
    let mut account_data = BTreeMap::new();
    for (key, endpoint) in routed {
        let index = keys.len();
        keys.push(key);
        account_data.insert(
            index,
            AccountData {
                endpoint,
                slots: vec![],
            },
        );
    }
    let mut slot_endpoints = BTreeMap::new();
    let mut final_account = vec![];
    let mut final_lifecycle = vec![];
    let mut final_current = vec![];
    let mut final_original = vec![];
    for data in account_data.values_mut() {
        let account = &data.endpoint;
        let owner = account.address;
        for key in 0..3 {
            if let Some(field) = account.fields.field(key) {
                final_account.push(AccountRecord {
                    namespace: 16,
                    owner,
                    generation: job.generation,
                    key: key as u64,
                    timestamp: field.timestamp,
                    value: field.value,
                });
            }
        }
        for (key, state) in account.lifecycle.iter().enumerate() {
            final_lifecycle.push(AccountRecord {
                namespace: 22,
                owner,
                generation: job.generation,
                key: key as u64,
                timestamp: state.timestamp,
                value: [state.value, 0, 0, 0],
            });
        }
        let mut raw_keys = BTreeSet::new();
        let mut slots = vec![];
        for endpoint in &account.slots {
            if !raw_keys.insert(endpoint.slot) {
                return Err(invalid("duplicate account storage slot"));
            }
            let key = prepare_key(program, names, "trie_hash_slot", endpoint.slot.to_vec())?;
            slots.push((key, endpoint.clone()));
        }
        slots.sort_by_key(|(key, _)| order(key.digest));
        if slots
            .windows(2)
            .any(|pair| pair[0].0.digest == pair[1].0.digest)
        {
            return Err(invalid("distinct slots have a secure-key collision"));
        }
        for (key, endpoint) in slots {
            let index = keys.len();
            keys.push(key);
            data.slots.push(index);
            final_current.push(StorageRecord {
                namespace: 11,
                owner,
                generation: job.generation,
                slot: endpoint.slot,
                timestamp: endpoint.current_timestamp,
                value: endpoint.current_value,
            });
            final_original.push(StorageRecord {
                namespace: 15,
                owner,
                generation: job.generation,
                slot: endpoint.slot,
                timestamp: endpoint.original_timestamp,
                value: endpoint.original_value,
            });
            slot_endpoints.insert(index, endpoint);
        }
    }
    let mut manifests = BTreeMap::new();
    for before in job.manifests {
        if before.handle == 0 || before.size == 0 || manifests.contains_key(&before.handle) {
            return Err(invalid("manifest pool needs unique positive handle/size"));
        }
        manifests.insert(
            before.handle,
            ManifestTimeline {
                current: before.timestamp,
                before,
                used: false,
            },
        );
    }
    let mut context = vec![job.run, 1];
    context.extend(job.scope_owner);
    context.extend([job.generation, 0]);
    context.extend([0; 4]);
    context.push(root_count as u64);
    context.extend(if root_count == 0 {
        [0; 4]
    } else {
        keys[0].digest
    });
    context.extend(if root_count == 0 {
        [0; 4]
    } else {
        keys[root_count - 1].digest
    });
    let root = |digest: [u64; 4]| {
        let mut cursor = vec![1, 0, 0, 2];
        cursor.extend(digest);
        cursor
    };
    let work = packet(&context, &root(job.old_root), &root(job.new_root));
    let mut engine = Engine::new(program, names, job.run, job.next_owner, preimages, keys);
    let mut terminal = AccountTerminal {
        accounts: account_data,
        slots: slot_endpoints,
        manifests,
        initial_account: vec![],
        initial_lifecycle: vec![],
        initial_current: vec![],
        initial_original: vec![],
        delegated: vec![],
    };
    let selected: Vec<_> = (0..root_count).collect();
    engine.run_work(work.clone(), &selected, &mut terminal)?;
    if engine.keys.iter().any(|key| key.call.is_some()) {
        return Err(invalid(
            "secure address/slot call was not consumed by its actual terminal",
        ));
    }
    let views = engine.close_views()?;
    let mut manifest_before = vec![];
    let mut manifest_after = vec![];
    for timeline in terminal
        .manifests
        .into_values()
        .filter(|timeline| timeline.used)
    {
        let mut after = timeline.before.clone();
        after.timestamp = timeline.current;
        manifest_before.push(timeline.before);
        manifest_after.push(after);
    }
    let component_visits = names
        .iter()
        .zip(&engine.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    let execution = AccountTraversalExecution {
        frames: engine.frames,
        report: AccountTraversalReport {
            work,
            allocator_before: vec![27, job.next_owner],
            allocator_after: vec![27, engine.next_owner],
            final_account,
            initial_account: terminal.initial_account,
            final_lifecycle,
            initial_lifecycle: terminal.initial_lifecycle,
            final_current,
            final_original,
            initial_current: terminal.initial_current,
            initial_original: terminal.initial_original,
            manifest_before,
            manifest_after,
            delegated_storage: terminal.delegated,
            views,
            component_visits,
        },
    };
    execution.validate(program)?;
    Ok(execution)
}
pub fn execute_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<AccountTraversalExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
