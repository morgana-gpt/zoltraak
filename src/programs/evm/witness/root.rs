//! Generic owned root-entry orchestration over actual EVM kernels/providers.
//! Code images and P/Q nodes are witness advice. Real catalogue/hash/trie/aux
//! executions bind their used values; full message/block validation is still
//! mandatory. No block number, fixture, source count or parser is selected here.
use super::resources::{MemoryKey, ResourceKey};
use crate::dsl::Program;
use crate::programs::evm::{
    admitted_message, control::ExecutionControl, copy::MemoryWord, hash_slices, integers,
    root_auxiliary, trie_accounts, validate,
};
use crate::{Error, ErrorPath, ErrorType, Result};
use serde_json::{Value, json};
use std::collections::BTreeMap;
#[path = "root_completion.rs"]
mod completion;
#[path = "root_delegation.rs"]
pub(crate) mod delegation;
pub use completion::{RootCompletion, execute as complete};
pub type Frames = Vec<Vec<Vec<u64>>>;
pub type ProviderJobs = (
    trie_accounts::AccountTraversalJob,
    root_auxiliary::RootAuxiliaryJob,
);

pub struct CodeImage {
    pub digest: [u64; 4],
    pub bytes: Vec<u8>,
}
/// Bounds are source inputs checked by real declaration kernels, not defaults.
pub struct RootLimits {
    pub ram_words: u64,
    pub stack_words: u64,
    pub frame_final_clock: u64,
    pub journal_entries: u64,
    pub journal_final_clock: u64,
    pub log_words: u64,
}
pub struct RootEntryJob {
    pub admission: admitted_message::AdmittedMessage,
    pub initial_allocator: [u64; 2],
    pub old_root: [u64; 4],
    pub new_root: [u64; 4],
    pub code_images: Vec<CodeImage>,
    pub limits: RootLimits,
}
/// Read-only callback view. Every handle, stamp and allocator comes from real
/// source execution. Nonzero balance entries are OPEN obligations, not extra
/// permissible public endpoints.
pub struct CatalogueState {
    pub admission: admitted_message::AdmittedMessage,
    pub frames: Frames,
    pub steps: Vec<Value>,
    pub balance: BTreeMap<Vec<u64>, i64>,
    pub memory: BTreeMap<MemoryKey, Vec<u64>>,
    pub code_handles: BTreeMap<[u64; 4], u64>,
    pub next_owner: u64,
}
pub enum RootStart {
    Running(ExecutionControl),
    EmptyHalt(Vec<u64>),
    Native(Vec<u64>),
}
pub struct RootEntry {
    pub state: CatalogueState,
    pub start: RootStart,
    pub execution_code_address: [u64; 3],
    pub execution_code_hash: Option<[u64; 4]>,
    pub current_resources: Vec<Vec<u64>>,
}
impl RootEntry {
    /// Bookkeeping is not witness authority. Ordinary entry uses actual emitted
    /// histories; deferred entry carries explicit tentative P KV advice that
    /// the final trie producer must verify before full message acceptance.
    pub fn ledger(&self) -> Result<super::resources::Ledger> {
        let mut kv = BTreeMap::new();
        for row in &self.current_resources {
            kv.insert(kv_key(row)?, row.clone());
        }
        let mut owned = BTreeMap::new();
        let mut demands = BTreeMap::new();
        let mut journal = None;
        for (row, count) in self.state.balance.iter().filter(|(_, count)| **count > 0) {
            if matches!(row.first(), Some(21 | 27 | 72)) {
                require(
                    *count == 1 && owned.insert(row[0], row.clone()).is_none(),
                    "root owned packet is not unique",
                )?;
            }
            if row.len() == 6 && row[0] == 5 {
                require(
                    *count == 1 && demands.insert((row[1], row[3]), row.clone()).is_none(),
                    "root declaration demand is not unique",
                )?;
            }
            if row.first() == Some(&24) {
                require(
                    *count == 1 && journal.replace(row.clone()).is_none(),
                    "root journal demand is not unique",
                )?;
            }
        }
        let (control, pending) = match &self.start {
            RootStart::Running(control) => (control.to_tuple()?, None),
            RootStart::EmptyHalt(packet) | RootStart::Native(packet) => {
                (vec![], Some(packet.clone()))
            }
        };
        let mut ledger = super::resources::Ledger::new(
            self.state.memory.clone(),
            kv,
            owned,
            demands,
            journal.ok_or_else(|| invalid("root has no genuine journal declaration demand"))?,
            control,
        );
        ledger.pending = pending;
        Ok(ledger)
    }
}
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, message.into())
}
fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(invalid(message))
    }
}
fn byte_word(bytes: &[u8]) -> [u64; 4] {
    let mut padded = [0; 32];
    padded[..bytes.len()].copy_from_slice(bytes);
    std::array::from_fn(|index| {
        u64::from_be_bytes(padded[24 - 8 * index..32 - 8 * index].try_into().unwrap())
    })
}
fn unique(rows: &[Vec<u64>], tag: u64) -> Result<Vec<u64>> {
    let selected: Vec<_> = rows
        .iter()
        .filter(|row| row.first() == Some(&tag))
        .collect();
    require(
        selected.len() == 1,
        "generated prelude packet tag is not unique",
    )?;
    Ok(selected[0].clone())
}

fn kv_key(row: &[u64]) -> Result<ResourceKey> {
    require(row.len() == 15 && row[0] == 1, "root prelude KV row schema")?;
    Ok(ResourceKey::Kv {
        kind: row[1],
        owner: row[2..5].try_into().unwrap(),
        scope: row[5],
        key: row[6..10].try_into().unwrap(),
    })
}
fn account_key(kind: u64, owner: [u64; 3], generation: u64, key: u64) -> ResourceKey {
    ResourceKey::Kv {
        kind,
        owner,
        scope: generation,
        key: [key, 0, 0, 0],
    }
}
struct Builder<'a> {
    program: &'a Program,
    names: &'a [String],
    prelude: CatalogueState,
    current_kv: BTreeMap<ResourceKey, Vec<u64>>,
}
impl Builder<'_> {
    fn record(
        &mut self,
        operation: Value,
        replacement_key: Option<String>,
        frames: Frames,
        declares_memory: bool,
    ) -> Result<validate::WordMessages> {
        validate::local_frames(&self.program.source, &frames)?;
        let messages = validate::word_messages(&self.program.source, &frames)?;
        for (rows, delta) in [(&messages.sends, 1), (&messages.receives, -1)] {
            for row in rows {
                *self.prelude.balance.entry(row.clone()).or_default() += delta;
            }
        }
        let mut receives = BTreeMap::<Vec<u64>, usize>::new();
        for row in &messages.receives {
            if row.len() == 9 && row[0] == 1 {
                *receives.entry(row.clone()).or_default() += 1;
            }
        }
        for row in &messages.sends {
            if row.len() == 9 && row[0] == 1 {
                let cancels = receives.get_mut(row).is_some_and(|count| {
                    if *count == 0 {
                        false
                    } else {
                        *count -= 1;
                        true
                    }
                });
                // Equal read/write packets have no history effect. Only the
                // explicit owned declaration producers below may seed such a
                // provisional zero-clock history. An inactive partial tail
                // must never replace the scanner's actual last code word.
                if cancels
                    && (!declares_memory
                        || self
                            .prelude
                            .memory
                            .get(&(row[1], row[2], row[3]))
                            .is_some_and(|old| old != row))
                {
                    continue;
                }
                // Packet enumeration is by physical component, not execution
                // order. Strict resource clocks select the final history.
                let key = (row[1], row[2], row[3]);
                if let Some(old) = self.prelude.memory.get(&key) {
                    require(
                        old[4] != row[4] || old[5..9] == row[5..9],
                        "generated RAM histories disagree at the same clock",
                    )?;
                    if old[4] > row[4] {
                        continue;
                    }
                }
                self.prelude.memory.insert(key, row.clone());
            }
            if row.len() == 2 && row[0] == 27 {
                self.prelude.next_owner = row[1];
            }
        }
        // Only noncanceled writes advance current KV. Actual provider reports
        // explicitly seed their emitted initial rows even when a provisional
        // closing promise happens to be the same tuple.

        for row in messages
            .sends
            .iter()
            .filter(|row| row.len() == 15 && row[0] == 1)
        {
            if messages.receives.iter().any(|other| other == row) {
                continue;
            }
            let key = kv_key(row)?;
            if let Some(old) = self.current_kv.get(&key) {
                require(
                    old[10] != row[10] || old == row,
                    "prelude KV histories disagree at one clock",
                )?;
                if old[10] > row[10] {
                    continue;
                }
            }
            self.current_kv.insert(key, row.clone());
        }
        for (destination, mut produced) in self.prelude.frames.iter_mut().zip(frames) {
            destination.append(&mut produced);
        }
        self.prelude
            .steps
            .push(json!({"replacement_key":replacement_key,"operation":operation}));
        Ok(messages)
    }
    fn kernel(
        &mut self,
        component: &str,
        inputs: Vec<u64>,
        replacement_key: Option<String>,
    ) -> Result<validate::WordMessages> {
        let id = self
            .names
            .iter()
            .position(|name| name == component)
            .ok_or_else(|| invalid(format!("missing root-prelude component {component}")))?;
        let execution = self
            .program
            .run(id as u32, &inputs, |_, site, context, count| {
                integers::witness_advice(site, context, count)
            })?;
        let declares_memory = matches!(
            component,
            "code_scan_direct_first"
                | "code_scan_direct_rest"
                | "code_scan_done"
                | "code_load_hash_complete"
                | "root_environment_declare"
        );
        self.record(
            json!({"kind":"kernel","component":component,"inputs":inputs}),
            replacement_key,
            execution.frames,
            declares_memory,
        )
        .map_err(|error| invalid(format!("root prelude {component}: {error}")))
    }
    fn owned_packet(&self, tag: u64, width: usize) -> Result<Vec<u64>> {
        let rows: Vec<_> = self
            .prelude
            .balance
            .iter()
            .filter(|(row, count)| **count > 0 && row.first() == Some(&tag))
            .collect();
        require(
            rows.len() == 1 && *rows[0].1 == 1 && rows[0].0.len() == width,
            "root prefix has no unique actual owned packet",
        )?;
        Ok(rows[0].0.clone())
    }
    fn fresh_lifecycle(&self, owner: [u64; 3], key: u64) -> Result<()> {
        let row = self
            .current_kv
            .get(&account_key(
                22,
                owner,
                self.prelude.admission.generation,
                key,
            ))
            .ok_or_else(|| invalid("root effect lacks a genuine lifecycle provider"))?;
        require(
            row[10] == 0 && row[11..15] == [0; 4],
            "root lifecycle effect requires the actual fresh initial history",
        )
    }
    fn seed_current(&mut self, row: Vec<u64>) -> Result<()> {
        let key = kv_key(&row)?;
        require(
            row[10] == 0 && self.current_kv.get(&key).is_none_or(|old| old == &row),
            "provider initial KV row is not a consistent emitted initial history",
        )?;
        self.current_kv.insert(key, row);
        Ok(())
    }
    fn current_account(&self, owner: [u64; 3], key: u64) -> Result<Vec<u64>> {
        self.current_kv
            .get(&account_key(
                16,
                owner,
                self.prelude.admission.generation,
                key,
            ))
            .cloned()
            .ok_or_else(|| invalid("root has no genuine current account provider"))
    }
    fn install_providers(&mut self, jobs: ProviderJobs, roots: ([u64; 4], [u64; 4])) -> Result<()> {
        let (trie_job, auxiliary_job) = jobs;
        let admission = &self.prelude.admission;
        require(
            trie_job.run == admission.run
                && trie_job.generation == admission.generation
                && trie_job.scope_owner == [0; 3]
                && trie_job.old_root == roots.0
                && trie_job.new_root == roots.1
                && trie_job.next_owner == self.prelude.next_owner
                && self.prelude.balance.get(&vec![27, trie_job.next_owner]) == Some(&1)
                && serde_json::to_value(&auxiliary_job.admission)?
                    == serde_json::to_value(admission)?,
            "root providers differ from literal admission/roots/actual allocator",
        )?;
        require(
            trie_job.manifests.len() == self.prelude.code_handles.len(),
            "root trie provider must bind every generated code manifest",
        )?;
        let mut handles = std::collections::BTreeSet::new();
        for manifest in &trie_job.manifests {
            require(
                self.prelude.code_handles.get(&manifest.digest) == Some(&manifest.handle)
                    && handles.insert(manifest.handle)
                    && self
                        .prelude
                        .memory
                        .get(&(7, manifest.handle, manifest.size))
                        == Some(&manifest.to_tuple()),
                "root manifest is not an exact current scanner/hash output",
            )?;
        }
        // Existing core job types deliberately do not implement Serialize.
        // Encode their exact fields for ordinary replay/replacement recipes.
        let nodes: Vec<_> = trie_job
            .nodes
            .iter()
            .map(|node| json!({"digest":node.digest,"bytes":node.bytes}))
            .collect();
        let trie_json = json!({"run":trie_job.run,"scope_owner":trie_job.scope_owner,
            "generation":trie_job.generation,"next_owner":trie_job.next_owner,
            "old_root":trie_job.old_root,"new_root":trie_job.new_root,"nodes":nodes,
            "accounts":trie_job.accounts,"manifests":trie_job.manifests});
        let trie = trie_accounts::execute(self.program, self.names, trie_job)?;
        trie.validate(self.program)?;
        self.record(
            json!({"kind":"trie_accounts","job":trie_json}),
            Some("trie-provider".into()),
            trie.frames,
            false,
        )?;
        // Physical component enumeration is not allocator execution order.
        // Use the source-validated complete trie cut's unique actual output27.
        require(
            trie.report.allocator_after.len() == 2
                && trie.report.allocator_after[0] == 27
                && self.prelude.balance.get(&trie.report.allocator_after) == Some(&1)
                && self
                    .prelude
                    .balance
                    .iter()
                    .filter(|(row, count)| row.first() == Some(&27) && **count > 0)
                    .count()
                    == 1,
            "root trie provider has no unique generated outgoing allocator",
        )?;
        self.prelude.next_owner = trie.report.allocator_after[1];
        for row in trie
            .report
            .initial_account
            .iter()
            .chain(&trie.report.initial_lifecycle)
        {
            self.seed_current(row.to_tuple())?;
        }
        for row in trie
            .report
            .initial_current
            .iter()
            .chain(&trie.report.initial_original)
        {
            self.seed_current(row.to_tuple())?;
        }
        // This is the genuine public-root selector, not an external trie81 cut.
        let mut selector = vec![
            self.prelude.admission.run,
            self.prelude.admission.generation,
        ];
        selector.extend(roots.0);
        selector.extend(roots.1);
        selector.extend_from_slice(&trie.report.work[12..21]);
        self.kernel("root_state_selected", selector, None)?;
        self.install_auxiliary(auxiliary_job)
    }
    fn install_auxiliary(&mut self, auxiliary_job: root_auxiliary::RootAuxiliaryJob) -> Result<()> {
        require(
            serde_json::to_value(&auxiliary_job.admission)?
                == serde_json::to_value(&self.prelude.admission)?,
            "root auxiliary differs from literal admission",
        )?;
        let aux_json = json!({"admission":auxiliary_job.admission,"state":auxiliary_job.state,
            "input_timestamps":auxiliary_job.input_timestamps,
            "history_timestamps":auxiliary_job.history_timestamps,
            "environment_timestamps":auxiliary_job.environment_timestamps});
        let auxiliary = root_auxiliary::execute(self.program, self.names, auxiliary_job)?;
        auxiliary.validate(self.program)?;
        self.record(
            json!({"kind":"root_auxiliary","job":aux_json}),
            Some("root-auxiliary".into()),
            auxiliary.frames,
            true,
        )?;
        for row in &auxiliary.report.histories_before {
            if row.len() == 15 {
                self.seed_current(row.clone())?;
            }
        }
        Ok(())
    }
    fn resolve_root(&mut self, pending: &[u64], expected_metadata: [u64; 4]) -> Result<Vec<u64>> {
        let clock = pending[5];
        let owner = self.prelude.admission.target;
        let metadata = self.current_account(owner, 2)?;
        let warm_key = account_key(14, owner, self.prelude.admission.generation, 0);
        let warm = self
            .current_kv
            .get(&warm_key)
            .cloned()
            .ok_or_else(|| invalid("root target has no genuine warmth provider"))?;
        require(
            metadata[10] < clock
                && metadata[11..15] == expected_metadata
                && warm[10] < clock
                && warm[11..15] == [1, 0, 0, 0],
            "context recipient metadata/warmth differs from genuine current histories",
        )?;
        let mut inputs = pending[1..].to_vec();
        inputs.extend(expected_metadata);
        require(
            expected_metadata[3] <= 1 && (expected_metadata[3] != 0 || expected_metadata == [0; 4]),
            "root recipient has noncanonical existence/absent metadata",
        )?;
        let balance_active = self.prelude.admission.value == [0; 4]
            && expected_metadata[3] == 1
            && expected_metadata[0] == 0
            && expected_metadata[2] == 0;
        let balance_stamp = if balance_active {
            let balance = self.current_account(owner, 0)?;
            require(
                balance[10] < clock,
                "root balance has no strict prior history",
            )?;
            inputs.extend_from_slice(&balance[11..15]);
            balance[10]
        } else {
            inputs.extend([0; 4]);
            0
        };
        let property_stamp = if !delegation::native(owner) && expected_metadata[2] == 23 {
            let property = self
                .prelude
                .memory
                .get(&(7, expected_metadata[1], 0))
                .ok_or_else(|| invalid("missing actual scanner-created designation property"))?;
            require(
                property[4] < clock,
                "designation property has no strict prior clock",
            )?;
            inputs.extend_from_slice(&property[5..9]);
            property[4]
        } else {
            inputs.extend([0; 4]);
            0
        };
        inputs.extend([metadata[10], balance_stamp, property_stamp, warm[10]]);
        let messages = self.kernel("root_call_resolve", inputs, None)?;
        let pending = unique(&messages.sends, 91)?;
        if pending[1] != 1 {
            require(
                pending[1] == 2,
                "root resolver emitted an unsupported phase",
            )?;
            return Ok(pending);
        }
        let fragment = delegation::execute_root(self.program, self.names, &pending, |key| {
            Ok(self.current_kv.get(key).cloned())
        })?;
        require(
            fragment.steps.len() == 1,
            "delegation fragment recipe width differs",
        )?;
        let messages = self.record(
            fragment.steps[0]["operation"].clone(),
            None,
            fragment.frames,
            false,
        )?;
        let next = unique(&messages.sends, 91)?;
        require(
            next == fragment.packet,
            "recorded delegation output differs from checked helper",
        )?;
        Ok(next)
    }
    /// Select an existing source conformation from the actual resolver packet
    /// and current authenticated account histories. The integer computations
    /// below propose a conformation; its real kernel and full ledger closure
    /// remain the acceptance authority.
    fn root_effects(&mut self, pending: &[u64]) -> Result<Vec<u64>> {
        require(
            pending.len() == 28
                && pending[..2] == [91, 2]
                && pending[2] == self.prelude.admission.run
                && pending[6] == 0
                && pending[27] <= 1,
            "root effects require the actual resolved CALL packet",
        )?;
        require(
            self.owned_packet(91, 28)? == pending,
            "root effects did not receive the actual owned resolver output",
        )?;
        let run = self.prelude.admission.run;
        let target = self.prelude.admission.target;
        let caller = self.prelude.admission.caller;
        let amount = self.prelude.admission.value;
        let clock = pending[5];
        let head = self.owned_packet(21, 4)?;
        require(
            head[1] == run && head[3] == 0 && head[2] <= clock,
            "root effects require their actual fresh journal head",
        )?;
        let mut inputs = pending[1..].to_vec();
        let (component, journal_top) = if amount == [0; 4] {
            if pending[27] == 0 {
                ("root_call_zero_plain", 0)
            } else {
                let metadata = self.current_account(target, 2)?;
                require(
                    metadata[14] <= 1 && metadata[10] < clock,
                    "root empty touch lacks current metadata",
                )?;
                self.fresh_lifecycle(target, 2)?;
                self.fresh_lifecycle(target, 3)?;
                inputs.extend_from_slice(&metadata[11..15]);
                inputs.extend([metadata[10], head[2]]);
                ("root_call_zero_touch", 1 + u64::from(metadata[14] == 0))
            }
        } else if target == caller {
            let balance = self.current_account(caller, 0)?;
            require(
                balance[10] < clock,
                "root self transfer lacks current funding history",
            )?;
            inputs.extend_from_slice(&balance[11..15]);
            inputs.push(balance[10]);
            ("root_call_value_self", 0)
        } else {
            let sender = self.current_account(caller, 0)?;
            let balance = self.current_account(target, 0)?;
            let metadata = self.current_account(target, 2)?;
            require(
                sender[10] < clock
                    && balance[10] < clock
                    && metadata[10] < clock
                    && metadata[14] <= 1,
                "root value transfer lacks current account histories",
            )?;
            // The authored rare conformation covers modular AddBalance landing
            // on zero with nonce/code empty; no GF arithmetic or host admission
            // bit decides this path. Both alternatives recheck the whole sum.
            let mut carry = 0u128;
            let mut after = [0u64; 4];
            for i in 0..4 {
                let sum = u128::from(balance[11 + i]) + u128::from(amount[i]) + carry;
                after[i] = sum as u64;
                carry = sum >> 64;
            }
            let wrap_touch = after == [0; 4] && metadata[11] == 0 && metadata[13] == 0;
            if wrap_touch {
                self.fresh_lifecycle(target, 2)?;
            }
            inputs.extend_from_slice(&sender[11..15]);
            inputs.extend_from_slice(&balance[11..15]);
            inputs.extend_from_slice(&metadata[11..15]);
            inputs.extend([sender[10], balance[10], metadata[10], head[2]]);
            if wrap_touch {
                ("root_call_value_wrap_touch", 3)
            } else {
                ("root_call_value_distinct", 2 + u64::from(metadata[14] == 0))
            }
        };
        let messages = self.kernel(component, inputs, None)?;
        require(
            unique(&messages.receives, 91)? == pending,
            "root effect kernel consumed another resolver packet",
        )?;
        let next = unique(&messages.sends, 91)?;
        let mut expected = pending.to_vec();
        expected[1] = 7;
        expected[27] = 0;
        if component != "root_call_zero_plain" {
            expected[5] = clock
                .checked_add(1)
                .ok_or_else(|| invalid("root effect clock overflow"))?;
        }
        require(
            next == expected,
            "root effect changed the bound CALL or selected code",
        )?;
        let after_head = self.owned_packet(21, 4)?;
        if journal_top == 0 {
            require(
                after_head == head,
                "nonjournaled root effect changed its owned head",
            )?;
        } else {
            require(
                after_head == [21, run, expected[5], journal_top],
                "root effect emitted another journal frontier",
            )?;
            // Every active append is an actual source output. Its zero-clock
            // input remains an owned declaration obligation, closed by the
            // generic message coordinator's one joint journal recipe.
            let demand = self.owned_packet(24, 4)?;
            require(
                demand[1] == run && journal_top <= demand[2] && clock <= demand[3],
                "root effect journal exceeds its actual declaration demand",
            )?;
            for index in 0..journal_top {
                for namespace in 8..=10 {
                    let row = self
                        .prelude
                        .memory
                        .get(&(namespace, run, index))
                        .ok_or_else(|| invalid("root effect lost a produced journal cell"))?;
                    require(
                        row[4] == clock,
                        "root effect journal triple has another stamp",
                    )?;
                }
            }
        }
        Ok(next)
    }
    fn load_code(&mut self, request: Vec<u64>, code: &[u8], digest: [u64; 4]) -> Result<Vec<u64>> {
        let handle = self.prelude.next_owner;
        require(
            self.prelude.code_handles.insert(digest, handle).is_none(),
            "duplicate owned code catalogue digest",
        )?;
        let mut inputs = request[1..].to_vec();
        inputs.push(handle);
        let messages = self.kernel("code_load_direct", inputs, None)?;
        let mut cursor = unique(&messages.sends, 37)?;
        while cursor[7] != 0 {
            let index =
                usize::try_from(cursor[6]).map_err(|_| invalid("code index exceeds usize"))?;
            let start = index
                .checked_mul(32)
                .ok_or_else(|| invalid("code index overflow"))?;
            require(start < code.len(), "scanner cursor exceeds actual code")?;
            let mut inputs = cursor[1..9].to_vec();
            inputs.extend(byte_word(&code[start..code.len().min(start + 32)]));
            inputs.extend([0; 4]);
            let name = if index == 0 {
                "code_scan_direct_first"
            } else {
                "code_scan_direct_rest"
            };
            let messages =
                self.kernel(name, inputs, Some(format!("code-scan:{handle}:{index}")))?;
            cursor = unique(&messages.sends, 37)?;
        }
        let mut inputs = cursor[1..].to_vec();
        inputs.extend([0; 2]);
        let messages = self.kernel(
            "code_scan_done",
            inputs,
            Some(format!("code-tail:{handle}")),
        )?;
        let request = unique(&messages.sends, 32)?;
        let pending = unique(&messages.sends, 38)?;
        let mut memory = Vec::new();
        for index in 0..(code.len() as u64).div_ceil(32) {
            let row = self
                .prelude
                .memory
                .get(&(5, handle, index))
                .ok_or_else(|| invalid("scanner did not declare raw code word"))?;
            memory.push(MemoryWord {
                namespace: 5,
                owner: handle,
                index,
                timestamp: row[4],
                value: row[5..9].try_into().unwrap(),
            });
        }
        let job = json!({"run":request[1],"ticket":request[2],"clock":request[3],"source_namespace":5,
            "source_owner":handle,"source_address":0,"byte_count":code.len(),"memory":memory});
        let execution = hash_slices::execute(
            self.program,
            self.names,
            serde_json::from_value(job.clone())?,
        )?;
        require(
            execution.report.request == request && execution.report.completion[4..8] == digest,
            "actual code Keccak does not match authenticated account hash",
        )?;
        let completion = execution.report.completion.clone();
        self.record(
            json!({"kind":"hash","job":job}),
            None,
            execution.frames,
            false,
        )?;
        let mut inputs = pending[1..].to_vec();
        inputs.extend(&completion[3..8]);
        inputs.push(0);
        let messages = self.kernel(
            "code_load_hash_complete",
            inputs,
            Some(format!("code-manifest:{handle}")),
        )?;
        unique(&messages.sends, 40)
    }
}

/// Generate genuine catalogue/provider/root frames. The provider factory runs
/// after every code40 has joined94, and must use the actual handles/allocator.
/// Retained recipes must later refresh final promises and pass full closure.
pub fn generate(
    program: &Program,
    names: &[String],
    job: RootEntryJob,
    make_provider_jobs: impl FnOnce(&CatalogueState) -> Result<ProviderJobs>,
) -> Result<RootEntry> {
    generate_with(program, names, job, |builder, roots| {
        let jobs = make_provider_jobs(&builder.prelude)?;
        builder.install_providers(jobs, roots)
    })
}

/// Construct entry with explicit tentative P KV advice. Only the auxiliary,
/// input/environment and P code catalogue have real producers at this stage.
/// The returned tentative state MUST be verified by deferred provider finish;
/// this entry alone is not a MessageWitness or an authenticated private cut.
pub fn generate_deferred(
    program: &Program,
    names: &[String],
    job: RootEntryJob,
    input: &super::provider::ProviderInput,
) -> Result<super::provider_deferred::DeferredEntry> {
    let mut tentative = None;
    let entry = generate_with(program, names, job, |builder, roots| {
        require(
            (input.old_root, input.new_root) == roots,
            "deferred provider roots differ from literal job",
        )?;
        let initial = super::provider_deferred::initial(&builder.prelude, input)?;
        for row in &initial.tentative.rows {
            // Explicitly tentative: no component emission is asserted here.
            let key = kv_key(row)?;
            require(
                row[10] == 0 && builder.current_kv.insert(key, row.clone()).is_none(),
                "tentative initial KV conflicts with existing entry state",
            )?;
        }
        builder.install_auxiliary(initial.auxiliary)?;
        tentative = Some(initial.tentative);
        Ok(())
    })?;
    Ok(super::provider_deferred::DeferredEntry {
        entry,
        tentative: tentative.ok_or_else(|| invalid("deferred initial state was not prepared"))?,
    })
}

fn generate_with<'a>(
    program: &'a Program,
    names: &'a [String],
    job: RootEntryJob,
    install: impl FnOnce(&mut Builder<'a>, ([u64; 4], [u64; 4])) -> Result<()>,
) -> Result<RootEntry> {
    require(
        names.len() == program.source.components.len()
            && names
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == names.len()
            && job.initial_allocator[0] == 27
            && job.initial_allocator[1] != 0
            && matches!(job.admission.kind, admitted_message::MessageKind::Call),
        "root entry directory/allocator mismatch or unimplemented CREATE entry",
    )?;
    let normalized = admitted_message::normalize(&job.admission)?;
    let mut images = BTreeMap::new();
    for image in job.code_images {
        require(
            !image.bytes.is_empty() && images.insert(image.digest, image.bytes).is_none(),
            "nonempty code catalogue has an empty or duplicate image",
        )?;
    }
    require(
        images.len() <= u32::MAX as usize,
        "code catalogue exceeds32-bit job count",
    )?;
    let initial_owner = job.initial_allocator[1];
    let run = job.admission.run;
    let initial_gas = job.admission.gas;
    let mut builder = Builder {
        program,
        names,
        current_kv: BTreeMap::new(),
        prelude: CatalogueState {
            admission: job.admission,
            frames: vec![vec![]; names.len()],
            steps: vec![],
            balance: BTreeMap::new(),
            memory: BTreeMap::new(),
            code_handles: BTreeMap::new(),
            next_owner: initial_owner,
        },
    };
    let mut inputs = normalized.authorization[1..].to_vec();
    inputs.extend([
        initial_owner,
        job.limits.ram_words,
        job.limits.stack_words,
        job.limits.frame_final_clock,
        job.limits.journal_entries,
        job.limits.journal_final_clock,
        images.len() as u64,
        job.limits.log_words,
    ]);
    let messages = builder.kernel("root_message_begin", inputs, None)?;
    let pending = unique(&messages.sends, 91)?;
    let mut catalogue = unique(&messages.sends, 94)?;
    for (digest, bytes) in &images {
        let mut inputs = catalogue[1..].to_vec();
        inputs.extend([builder.prelude.next_owner, bytes.len() as u64]);
        inputs.extend(digest);
        let messages = builder.kernel("root_catalogue_request", inputs, None)?;
        let waiting = unique(&messages.sends, 94)?;
        let ready = builder.load_code(unique(&messages.sends, 36)?, bytes, *digest)?;
        let mut inputs = waiting[1..].to_vec();
        inputs.push(ready[3]);
        catalogue = unique(
            &builder.kernel("root_catalogue_join", inputs, None)?.sends,
            94,
        )?;
    }
    let mut inputs = pending[1..].to_vec();
    inputs.push(catalogue[4]);
    let pending = unique(
        &builder.kernel("root_catalogue_finish", inputs, None)?.sends,
        91,
    )?;
    install(&mut builder, (job.old_root, job.new_root))?;
    let recipient = builder.current_account(builder.prelude.admission.target, 2)?;
    let metadata: [u64; 4] = recipient[11..15].try_into().unwrap();
    let pending = builder.resolve_root(&pending, metadata)?;
    require(
        pending[1] == 2,
        "root resolver did not reach the existing CALL effects stage",
    )?;
    let execution_code_address = pending[21..24].try_into().unwrap();
    let selected: Vec<_> = builder
        .prelude
        .code_handles
        .iter()
        .filter(|(_, handle)| **handle == pending[24])
        .map(|(digest, _)| *digest)
        .collect();
    let execution_code_hash = if pending[24] == 0 {
        require(pending[25] == 0, "zero root code handle with nonzero size")?;
        None
    } else {
        require(
            selected.len() == 1,
            "root selected handle has no unique catalogue image",
        )?;
        let bytes = images
            .get(&selected[0])
            .ok_or_else(|| invalid("root selected image missing"))?;
        require(
            bytes.len() as u64 == pending[25],
            "root selected image size differs",
        )?;
        Some(selected[0])
    };
    let pending = builder.root_effects(&pending)?;
    let pending = unique(
        &builder
            .kernel("root_frame_call", pending[1..].to_vec(), None)?
            .sends,
        91,
    )?;
    let start = if pending[26] == 1 {
        let messages = builder.kernel("root_launch_native", pending[1..].to_vec(), None)?;
        RootStart::Native(unique(&messages.sends, 30)?)
    } else if pending[25] == 0 {
        let messages = builder.kernel("root_launch_empty", pending[1..].to_vec(), None)?;
        RootStart::EmptyHalt(unique(&messages.sends, 16)?)
    } else {
        let raw = builder
            .prelude
            .memory
            .get(&(5, pending[24], 0))
            .ok_or_else(|| invalid("root launch has no genuine first code word"))?
            .clone();
        let mut inputs = pending[1..].to_vec();
        inputs.extend_from_slice(&raw[5..9]);
        inputs.push(raw[4]);
        let messages = builder.kernel("root_launch_code", inputs, None)?;
        let control = ExecutionControl::from_tuple(&unique(&messages.sends, 2)?)?;
        require(
            control.run == run
                && control.frame == initial_owner
                && control.code == pending[24]
                && control.pc == 1
                && control.height == 0
                && control.memory_words == 0
                && (control.dispatch == 65536 || u64::from(control.gas) == initial_gas),
            "root launch differs from its generated selected code identity",
        )?;
        RootStart::Running(control)
    };
    Ok(RootEntry {
        state: builder.prelude,
        start,
        execution_code_address,
        execution_code_hash,
        current_resources: builder.current_kv.into_values().collect(),
    })
}
