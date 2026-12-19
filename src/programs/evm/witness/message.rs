//! Generate one closed admitted-message witness from actual component execution.
//! State/code data and native outputs remain advice. Declaration demands, local
//! equations and final typed MessagePlan replay decide acceptance; native
//! receipts retain their independent external verification obligations.
use super::{
    execute::{self, OpcodePreparation, timing},
    inputs::CompiledPureDirectory,
    provider::ProviderInput,
    provider_deferred,
    resources::{self, Ledger, ResourceKey},
    root::{self, CatalogueState, ProviderJobs, RootCompletion, RootEntry, RootEntryJob},
};
use crate::{
    Error, ErrorPath, ErrorType, Result,
    dsl::Program,
    programs::evm::{
        admitted_message::AdmittedMessage,
        circuit::NamedCircuit,
        declarations::{ScratchDeclarationJob, ScratchWord},
        message_plan::{self, MessagePlan},
        message_witness::MessageClaim,
        native_receipt::NativeOutputV2,
        root_auxiliary::{self, RootAuxiliaryJob, StateClosingEndpoint},
        root_public::PublicClaims,
        trie_storage::NodePreimageSource,
        validate,
    },
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason.into())
}
fn require(ok: bool, reason: impl Into<String>) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid(reason)) }
}

struct Directories {
    resources: BTreeMap<usize, NamedCircuit>,
    pure: BTreeMap<String, NamedCircuit>,
    pure_roots: Vec<u32>,
}
fn directories(program: &Program, names: &[String], raw: &str) -> Result<Directories> {
    let _timing = timing::span("source_directory_prepare_inclusive");
    require(
        names.len() == program.source.components.len(),
        "message component names differ from actual Program",
    )?;
    let ids: BTreeMap<_, _> = names
        .iter()
        .enumerate()
        .map(|(id, name)| (name.as_str(), id))
        .collect();
    require(
        ids.len() == names.len() && names.iter().all(|name| !name.is_empty()),
        "message component names are empty or repeated",
    )?;
    let mut resources = BTreeMap::new();
    let mut pure = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut roots = BTreeSet::new();
    for circuit in serde_json::from_str::<Vec<NamedCircuit>>(raw)? {
        require(
            seen.insert(circuit.name.clone()),
            "raw message circuit name is repeated",
        )?;
        let id = *ids
            .get(circuit.name.as_str())
            .ok_or_else(|| invalid(format!("raw circuit absent from Program: {}", circuit.name)))?;
        // Include actual fault-conformation callees such as memory_quote too.
        // Resource workers' crypto calls are not integer-advice roots.
        if circuit.name.starts_with("opcode_") {
            for call in &circuit.calls {
                let target = *ids.get(call.callee.as_str()).ok_or_else(|| {
                    invalid(format!(
                        "raw opcode callee absent from Program: {}",
                        call.callee
                    ))
                })?;
                roots
                    .insert(u32::try_from(target).map_err(|_| invalid("pure target exceeds u32"))?);
            }
        }
        if circuit.sends.is_empty() && circuit.receives.is_empty() {
            pure.insert(circuit.name.clone(), circuit);
        } else {
            resources.insert(id, circuit);
        }
    }
    Ok(Directories {
        resources,
        pure,
        pure_roots: roots.into_iter().collect(),
    })
}

fn scratch_job(
    ledger: &Ledger,
    namespace: u64,
    owner: u64,
    extra: &BTreeSet<u64>,
) -> Result<ScratchDeclarationJob> {
    let demand = ledger.demands.get(&(namespace, owner)).ok_or_else(|| {
        invalid(format!(
            "missing actual scratch demand5 for {namespace}/{owner}"
        ))
    })?;
    require(
        demand.len() == 6 && demand[..2] == [5, namespace] && demand[3] == owner,
        "scratch demand identity/schema differs",
    )?;
    let mut words = BTreeMap::new();
    for (&(ns, current_owner, index), row) in &ledger.memory {
        if ns == namespace && current_owner == owner {
            require(
                resources::ram_key(row)? == (ns, current_owner, index),
                "scratch ledger key differs",
            )?;
            words.insert(
                index,
                ScratchWord {
                    index,
                    timestamp: row[4],
                    value: row[5..9].try_into().unwrap(),
                },
            );
        }
    }
    for &index in extra {
        require(
            index < demand[4] && !words.contains_key(&index),
            "requested scratch index is present or outside actual demand",
        )?;
        // This is only a requested endpoint. declare_scratch must run the real
        // producer before its emitted initial zero row enters the ledger.
        words.insert(
            index,
            ScratchWord {
                index,
                timestamp: 0,
                value: [0; 4],
            },
        );
    }
    Ok(ScratchDeclarationJob {
        run: demand[2],
        namespace,
        owner,
        limit: demand[4],
        final_clock: demand[5],
        words: words.into_values().collect(),
    })
}
fn retain_scratch(steps: &mut Vec<Value>, fragment: execute::Fragment) -> Result<()> {
    require(
        fragment.steps.len() == 1,
        "scratch recipe must have one replacement step",
    )?;
    let key = fragment.steps[0]["replacement_key"]
        .as_str()
        .ok_or_else(|| invalid("scratch recipe has no replacement key"))?;
    require(
        key.starts_with("scratch:"),
        "scratch recipe replacement identity differs",
    )?;
    steps.retain(|step| step["replacement_key"].as_str() != Some(key));
    steps.extend(fragment.steps);
    Ok(())
}

/// Supply only requested missing rows with an actual owned declaration demand.
/// Readonly and KV data must already have real providers; no callback invents it.
fn supply(
    program: &Program,
    names: &[String],
    ledger: &mut Ledger,
    steps: &mut Vec<Value>,
    requested: Vec<ResourceKey>,
) -> Result<bool> {
    let _timing = timing::span("declaration_supply_inclusive");
    timing::add("declaration_supply_calls", 1);
    let mut scratch = BTreeMap::<(u64, u64), BTreeSet<u64>>::new();
    let mut journal = BTreeSet::new();
    for key in requested {
        if ledger.lookup(&key)?.is_some() {
            continue;
        }
        match key {
            ResourceKey::Memory {
                namespace,
                owner,
                index,
            } if (8..=10).contains(&namespace) => {
                require(
                    ledger.journal_demand.len() == 4
                        && ledger.journal_demand[..2] == [24, owner]
                        && index < ledger.journal_demand[2],
                    "requested journal row is outside the actual demand24",
                )?;
                journal.insert(index);
            }
            ResourceKey::Memory {
                namespace,
                owner,
                index,
            } => {
                require(
                    ledger.demands.contains_key(&(namespace, owner)),
                    format!(
                        "missing readonly/provider RAM without demand5: {namespace}/{owner}/{index}"
                    ),
                )?;
                scratch.entry((namespace, owner)).or_default().insert(index);
            }
            key @ ResourceKey::Kv { .. } => {
                return Err(invalid(format!("missing genuinely provided KV: {key:?}")));
            }
        }
    }
    let changed = !scratch.is_empty() || !journal.is_empty();
    if !journal.is_empty() {
        let fragment = execute::declare_journal(
            program,
            names,
            ledger,
            &journal.into_iter().collect::<Vec<_>>(),
        )?;
        execute::replace_journal_recipe(steps, fragment.steps);
    }
    for ((namespace, owner), indices) in scratch {
        let job = scratch_job(ledger, namespace, owner, &indices)?;
        let fragment = execute::declare_scratch(program, names, ledger, job)?;
        retain_scratch(steps, fragment)?;
    }
    Ok(changed)
}

/// Extend the existing auxiliary group, not a second declaration stream. Only
/// the new key's genuinely emitted initial row may enter the current ledger.
fn declare_transient(
    program: &Program,
    names: &[String],
    ledger: &mut Ledger,
    steps: &mut [Value],
    admission: &AdmittedMessage,
    owner: [u64; 3],
    key: [u64; 4],
    final_value: [u64; 4],
) -> Result<()> {
    let _timing = timing::span("auxiliary_regeneration_inclusive");
    let requested = ResourceKey::Kv {
        kind: 12,
        owner,
        scope: admission.generation,
        key,
    };
    require(
        owner[2] <= u64::from(u32::MAX) && ledger.lookup(&requested)?.is_none(),
        "transient declaration owner is wide or history already exists",
    )?;
    let mut groups = steps.iter().enumerate()
        .filter(|(_, step)| step["replacement_key"].as_str() == Some("root-auxiliary"));
    let index = groups.next()
        .ok_or_else(|| invalid("missing root auxiliary recipe"))?.0;
    require(groups.next().is_none(), "repeated root auxiliary recipe")?;
    require(
        steps[index]["operation"]["kind"] == "root_auxiliary",
        "root auxiliary recipe kind differs",
    )?;
    let mut encoded = steps[index]["operation"]["job"].clone();
    let mut job: RootAuxiliaryJob = serde_json::from_value(encoded.clone())?;
    require(
        serde_json::to_value(&job.admission)? == serde_json::to_value(admission)?
            && !job.state.iter().any(|row| row.namespace == 12 && row.owner == owner && row.key == key),
        "transient declaration admission differs or key is already declared",
    )?;
    job.state.push(StateClosingEndpoint {
        namespace: 12,
        owner,
        key,
        timestamp: 0,
        value: final_value,
    });
    encoded["state"] = serde_json::to_value(&job.state)?;
    let generated = root_auxiliary::execute(program, names, job)?;
    timing::generated_words("auxiliary_generated_frame_words", &generated.frames);
    timing::add(
        "auxiliary_generated_initial_rows",
        generated.report.histories_before.len(),
    );
    generated.validate(program)?;
    let mut emitted = vec![];
    for row in &generated.report.histories_before {
        if resources::resource_key(row)? == requested {
            emitted.push(row);
        }
    }
    require(emitted.len() == 1, "transient declaration does not emit one initial row")?;
    let initial = emitted[0];
    let messages = validate::word_messages(&program.source, &generated.frames)?;
    require(
        initial.len() == 15 && initial[10] == 0 && initial[11..15] == [0; 4]
            && messages.sends.iter().any(|row| row == initial),
        "transient initial history is not an actual emitted zero-clock zero row",
    )?;
    ledger.kv.insert(requested, initial.clone());
    steps[index]["operation"]["job"] = encoded;
    Ok(())
}

fn ram_range(keys: &mut Vec<ResourceKey>, owner: u64, offset: u64, length: u64) -> Result<()> {
    if length == 0 {
        return Ok(());
    }
    let end = offset
        .checked_add(length)
        .ok_or_else(|| invalid("root output range overflow"))?;
    require(
        owner != 0 && end < 1 << 26,
        "root output outside ordinary RAM domain",
    )?;
    keys.extend(
        (offset / 32..end.div_ceil(32)).map(|index| ResourceKey::Memory {
            namespace: 0,
            owner,
            index,
        }),
    );
    Ok(())
}
fn completion_resources(
    ledger: &mut Ledger,
    steps: &mut Vec<Value>,
    halt: &[u64],
    head: &[u64],
    mut supply_resources: impl FnMut(&mut Ledger, &mut Vec<Value>, Vec<ResourceKey>) -> Result<bool>,
) -> Result<()> {
    require(halt.len() == 9 && halt[0] == 16, "root halt schema differs")?;
    let mut keys = vec![];
    ram_range(&mut keys, halt[6], halt[7], halt[8])?;
    if halt[4] == 0 {
        keys.push(ResourceKey::Memory {
            namespace: 4,
            owner: halt[2],
            index: 0x103,
        });
    } else {
        // First supply source-requested journal cells, then decode their actual
        // undo targets. Missing target KV never becomes a declaration default.
        loop {
            let requested =
                execute::required_root_rollback_resources(halt, head, |key| ledger.lookup(key))?;
            if !supply_resources(ledger, steps, requested)? {
                break;
            }
        }
    }
    let count_key = ResourceKey::Kv {
        kind: 17,
        owner: [halt[1], 0, 0],
        scope: 0,
        key: [0; 4],
    };
    let count = ledger
        .lookup(&count_key)?
        .ok_or_else(|| invalid("root completion lacks genuine KV17 count"))?;
    require(
        count.len() == 15 && count[11] <= u64::from(u32::MAX) && count[12..15] == [0; 3],
        "root log count is not scalar",
    )?;
    // Failed execution rolls back all logs. Its completion engine performs the
    // real rollback; the prefragment count still remains in initial_kv.
    if halt[4] == 0 {
        let metadata_words = count[11]
            .checked_mul(6)
            .ok_or_else(|| invalid("log metadata extent overflow"))?;
        keys.extend((0..metadata_words).map(|index| ResourceKey::Memory {
            namespace: 21,
            owner: halt[1],
            index,
        }));
    }
    supply_resources(ledger, steps, keys)?;
    if halt[4] == 0 {
        let mut snapshots = vec![];
        for index in 0..count[11] {
            let descriptor = ledger.read(21, halt[1], 6 * index + 1)?;
            ram_range(&mut snapshots, descriptor[5], 0, descriptor[6])?;
        }
        supply_resources(ledger, steps, snapshots)?;
    }
    Ok(())
}

fn install_completion(ledger: &mut Ledger, completion: &RootCompletion) -> Result<()> {
    require(
        completion
            .initial_memory
            .iter()
            .chain(&completion.final_memory)
            .all(|row| row.len() == 9)
            && completion
                .initial_kv
                .iter()
                .chain(&completion.final_kv)
                .all(|row| row.len() == 15),
        "root completion RAM/KV field schemas differ",
    )?;
    let mut initial = BTreeMap::new();
    for row in completion
        .initial_memory
        .iter()
        .chain(&completion.initial_kv)
    {
        let key = resources::resource_key(row)?;
        require(
            ledger.lookup(&key)?.as_ref() == Some(row) && initial.insert(key, row).is_none(),
            "root completion initial resource differs from current ledger or is repeated",
        )?;
    }
    let mut final_rows = BTreeMap::new();
    for row in completion.final_memory.iter().chain(&completion.final_kv) {
        let key = resources::resource_key(row)?;
        let old = initial
            .get(&key)
            .ok_or_else(|| invalid("root completion invents a final resource key"))?;
        require(
            resources::resource_clock(row) >= resources::resource_clock(old)
                && (resources::resource_clock(row) != resources::resource_clock(old)
                    || row == *old)
                && final_rows.insert(key, row).is_none(),
            "root completion resource clock regresses or final key repeats",
        )?;
    }
    let mut retired = BTreeSet::new();
    for row in &completion.retired_kv {
        let key = resources::resource_key(row)?;
        require(
            matches!(key, ResourceKey::Kv { .. })
                && initial.get(&key).copied() == Some(row)
                && !final_rows.contains_key(&key)
                && retired.insert(key),
            "root completion retires a stale, repeated, or surviving KV row",
        )?;
    }
    require(
        initial.len() == final_rows.len() + retired.len(),
        "root completion loses a current resource",
    )?;
    let mut retired_flags = BTreeSet::new();
    for row in &completion.retired_owned {
        require(
            matches!(row.first(), Some(21 | 72))
                && ledger.owned.get(&row[0]) == Some(row)
                && retired_flags.insert(row[0]),
            "root completion retires an unowned packet",
        )?;
    }
    require(
        retired_flags == BTreeSet::from([21, 72]),
        "root completion must consume actual21 and72 exactly once",
    )?;
    for (key, row) in final_rows {
        match key {
            ResourceKey::Memory {
                namespace,
                owner,
                index,
            } => {
                ledger.memory.insert((namespace, owner, index), row.clone());
            }
            key @ ResourceKey::Kv { .. } => {
                ledger.kv.insert(key, row.clone());
            }
        }
    }
    for key in retired {
        ledger.kv.remove(&key);
    }
    for flag in retired_flags {
        ledger.owned.remove(&flag);
    }
    ledger.pending = None;
    ledger.control.clear();
    Ok(())
}

/// Execute supported source conformations until the actual root lease closes,
/// then regenerate every provider promise and validate one complete typed plan.
/// Unsupported opcode/phase/provider domains return an error, never a fragment.
pub fn generate(
    program: &Program,
    names: &[String],
    raw_circuits_json: &str,
    job: RootEntryJob,
    expected: PublicClaims,
    make_provider_jobs: impl FnOnce(&CatalogueState) -> Result<ProviderJobs>,
    mut native_output: impl FnMut(&[u64], &Ledger) -> Result<[u64; 4]>,
) -> Result<message_plan::MessageExecution> {
    let mut message_timing = timing::message(job.admission.run);
    expected.check()?;
    let directories = directories(program, names, raw_circuits_json)?;
    let compiled = CompiledPureDirectory::new(program, names, &directories.pure_roots)?;
    let initial_allocator = job.initial_allocator;
    let (old_root, new_root) = (job.old_root, job.new_root);
    let entry = {
        let _timing = timing::span("root_entry_inclusive");
        root::generate(program, names, job, make_provider_jobs)?
    };
    let result = execute_entry(
        program,
        names,
        &directories,
        &compiled,
        entry,
        initial_allocator,
        old_root,
        new_root,
        expected,
        |packet, ledger| {
            let raw = resources::native_control(packet)?;
            let descriptor = ledger.read(4, raw[2], 0x100)?;
            require(
                raw[4..7] == [1, 0, 0]
                    && raw[7] >= 3000
                    && descriptor[6] % 32 == 0
                    && descriptor[7..9] == [128, 0],
                "legacy native callback supports aligned ECRECOVER success only",
            )?;
            let words = native_output(packet, ledger)?;
            Ok(NativeOutputV2 {
                status: 1,
                gas_out: raw[7] - 3000,
                output: words
                    .iter()
                    .rev()
                    .flat_map(|word| word.to_be_bytes())
                    .collect(),
            })
        },
        |_, _| Err(invalid("missing explicitly provided transient history")),
        |_, _| Ok(None),
    );
    if result.is_ok() {
        message_timing.complete();
    }
    result
}

/// Canonical candidate with deferred P/Q authentication. Initial P KV rows are
/// tentative WG advice, not component emissions or extra boundaries. The real
/// trie producer executes after all runtime/root rollback work, checks those
/// rows exactly, and uses actual final handles, histories and allocator. No
/// MessageWitness is returned before complete typed assembly/global closure.
pub fn generate_deferred(
    program: &Program,
    names: &[String],
    raw_circuits_json: &str,
    job: RootEntryJob,
    expected: PublicClaims,
    input: &ProviderInput,
    nodes: &dyn NodePreimageSource,
    native_output: impl FnMut([u64; 3], u64, &[u8]) -> Result<NativeOutputV2>,
) -> Result<message_plan::MessageExecution> {
    Generator::new(program, names, raw_circuits_json)?.generate_deferred(
        job,
        expected,
        input,
        nodes,
        native_output,
    )
}

/// Immutable program preparation shared by all messages. Resource state and
/// provider facts remain per-message; parsed circuits and pure-call checks do
/// not need to be reconstructed for each transaction.
pub struct Generator<'program> {
    program: &'program Program,
    names: &'program [String],
    directories: Directories,
    compiled: CompiledPureDirectory<'program>,
}
impl<'program> Generator<'program> {
    pub fn new(
        program: &'program Program,
        names: &'program [String],
        raw_circuits_json: &str,
    ) -> Result<Self> {
        let _timing = timing::shared_span("generator_source_preparation_inclusive");
        let directories = directories(program, names, raw_circuits_json)?;
        let compiled = CompiledPureDirectory::new(program, names, &directories.pure_roots)?;
        Ok(Self {
            program,
            names,
            directories,
            compiled,
        })
    }

    pub fn generate_deferred(
        &self,
        job: RootEntryJob,
        expected: PublicClaims,
        input: &ProviderInput,
        nodes: &dyn NodePreimageSource,
        native_output: impl FnMut([u64; 3], u64, &[u8]) -> Result<NativeOutputV2>,
    ) -> Result<message_plan::MessageExecution> {
        self.generate_deferred_with_transient(
            job, expected, input, nodes, native_output,
            |_, _| Err(invalid("missing explicitly provided transient history")),
        )
    }

    /// Extend only actually requested transient12 keys in the current message
    /// generation. The callback supplies a final Q value, never an initial row;
    /// existing declaration kernels and complete typed replay remain mandatory.
    pub fn generate_deferred_with_transient(
        &self,
        job: RootEntryJob,
        expected: PublicClaims,
        input: &ProviderInput,
        nodes: &dyn NodePreimageSource,
        mut native_output: impl FnMut([u64; 3], u64, &[u8]) -> Result<NativeOutputV2>,
        transient_final: impl FnMut([u64; 3], [u64; 4]) -> Result<[u64; 4]>,
    ) -> Result<message_plan::MessageExecution> {
        let mut message_timing = timing::message(job.admission.run);
        let (program, names) = (self.program, self.names);
        expected.check()?;
        require(
            job.old_root == input.old_root && job.new_root == input.new_root,
            "deferred provider roots differ from literal message job",
        )?;
        let initial_allocator = job.initial_allocator;
        let (old_root, new_root) = (job.old_root, job.new_root);
        let provider_deferred::DeferredEntry { entry, tentative } = {
            let _timing = timing::span("root_entry_inclusive");
            root::generate_deferred(program, names, job, input)?
        };
        let result = execute_entry(
            program,
            names,
            &self.directories,
            &self.compiled,
            entry,
            initial_allocator,
            old_root,
            new_root,
            expected,
            |packet, ledger| {
                let (address, gas, input) = execute::native_input(packet, ledger)?;
                native_output(address, gas, &input)
            },
            transient_final,
            |ledger, steps| {
                let finished = provider_deferred::finish(
                    program, names, ledger, input, nodes, &tentative,
                )?;
                steps.extend(finished.steps);
                Ok(Some(finished.retained))
            },
        );
        if result.is_ok() {
            message_timing.complete();
        }
        result
    }
}

fn execute_entry<'program>(
    program: &'program Program,
    names: &[String],
    directories: &Directories,
    compiled: &CompiledPureDirectory<'_>,
    entry: RootEntry,
    initial_allocator: [u64; 2],
    old_root: [u64; 4],
    new_root: [u64; 4],
    expected: PublicClaims,
    mut native_output: impl FnMut(&[u64], &Ledger) -> Result<NativeOutputV2>,
    mut transient_final: impl FnMut([u64; 3], [u64; 4]) -> Result<[u64; 4]>,
    finish_provider: impl FnOnce(
        &mut Ledger,
        &mut Vec<Value>,
    ) -> Result<Option<provider_deferred::RetainedTrieFrames<'program>>>,
) -> Result<message_plan::MessageExecution> {
    let _timing = timing::span("message_execute_entry_inclusive");
    timing::generated_words("root_entry_generated_frame_words", &entry.state.frames);
    let mut ledger = entry.ledger()?;
    let lease = ledger
        .owned
        .get(&72)
        .ok_or_else(|| invalid("root entry emits no actual lease72"))?
        .clone();
    require(
        lease.len() == 3 && lease[0] == 72 && lease[1] == entry.state.admission.run,
        "root lease identity differs",
    )?;
    let mut steps = entry.state.steps;
    let admission = entry.state.admission;
    let mut transient_finals = BTreeMap::new();
    let mut supply_resources = |ledger: &mut Ledger, steps: &mut Vec<Value>, requested: Vec<ResourceKey>| -> Result<bool> {
        let mut remaining = vec![];
        let mut changed = false;
        for resource in requested {
            if let ResourceKey::Kv { kind: 12, owner, scope, key } = &resource {
                if ledger.lookup(&resource)?.is_none() {
                    require(
                        *scope == admission.generation && owner[2] <= u64::from(u32::MAX),
                        "transient request is outside current generation/address domain",
                    )?;
                    let value = transient_final(*owner, *key)?;
                    declare_transient(program, names, ledger, steps, &admission, *owner, *key, value)?;
                    require(transient_finals.insert(resource, value).is_none(), "transient final value repeated")?;
                    changed = true;
                    continue;
                }
            }
            remaining.push(resource);
        }
        Ok(supply(program, names, ledger, steps, remaining)? || changed)
    };
    let mut native_receipts = vec![];
    let mut native_receipts_v2 = vec![];
    loop {
        if let Some(packet) = ledger.pending.clone() {
            if packet.first() == Some(&16) && packet.get(2) == Some(&lease[2]) {
                let _timing = timing::span("root_completion_inclusive");
                require(
                    ledger.child_leases.is_empty(),
                    "root halt leaves active child leases",
                )?;
                let head = ledger
                    .owned
                    .get(&21)
                    .ok_or_else(|| invalid("root halt lacks actual head21"))?
                    .clone();
                completion_resources(&mut ledger, &mut steps, &packet, &head, &mut supply_resources)?;
                let completion = root::complete(
                    program,
                    names,
                    &packet,
                    &lease,
                    &head,
                    expected.clone(),
                    |key| {
                        ledger.lookup(&ResourceKey::Memory {
                            namespace: key.0,
                            owner: key.1,
                            index: key.2,
                        })
                    },
                    |kind, owner, scope, key| {
                        ledger.lookup(&ResourceKey::Kv {
                            kind,
                            owner,
                            scope,
                            key,
                        })
                    },
                )?;
                validate::local_frames(&program.source, &completion.frames)?;
                install_completion(&mut ledger, &completion)?;
                steps.extend(completion.steps);
                break;
            }
            let requested = execute::required_pending(&ledger)?;
            if supply_resources(&mut ledger, &mut steps, requested)? {
                continue;
            }
            let output = if execute::needs_native_output(&packet)? {
                // Candidate output advice cannot create its own RAM authority.
                // Materialize only requested keys under genuine child demands,
                // then let the actual workers bind bytes/gas/status to receipts.
                let output = native_output(&packet, &ledger)?;
                let requested = execute::required_native_output(&packet, &output)?;
                supply_resources(&mut ledger, &mut steps, requested)?;
                Some(output)
            } else {
                None
            };
            let fragment = execute::execute_pending(program, names, &mut ledger, output)?;
            if let Some(receipt) = fragment.native_receipt {
                native_receipts.push(receipt);
            }
            if let Some(receipt) = fragment.native_receipt_v2 {
                native_receipts_v2.push(receipt);
            }
            steps.extend(fragment.steps);
        } else {
            match execute::prepare_opcode(
                program,
                names,
                &directories.resources,
                &directories.pure,
                compiled,
                &ledger,
            )? {
                OpcodePreparation::NeedsResources(requested) => {
                    require(
                        supply_resources(&mut ledger, &mut steps, requested)?,
                        "opcode unresolved despite all requested resources being present",
                    )?;
                }
                OpcodePreparation::Ready(opcode) => {
                    execute::apply_opcode(&mut ledger, &opcode)?;
                    steps.push(json!({"replacement_key":null,"operation":{
                        "kind":"kernel","component":opcode.component,"inputs":opcode.inputs}}));
                    steps.extend(opcode.extra_steps);
                }
            }
        }
    }
    drop(supply_resources);
    for (key, expected_value) in transient_finals {
        let row = ledger.lookup(&key)?
            .ok_or_else(|| invalid("extended transient closing history is missing"))?;
        require(
            row.len() == 15 && resources::resource_key(&row)? == key && row[11..15] == expected_value,
            "actual transient final value differs from Q advice",
        )?;
    }
    require(
        ledger.owned.len() == 1
            && ledger.owned.contains_key(&27)
            && ledger.child_leases.is_empty()
            && ledger.pending.is_none()
            && ledger.control.is_empty(),
        "message completion retains a private owned frontier",
    )?;
    let retained_provider = {
        let _timing = timing::span("deferred_provider_finish_inclusive");
        finish_provider(&mut ledger, &mut steps)?
    };
    require(
        ledger.owned.len() == 1
            && ledger.owned.contains_key(&27)
            && ledger.pending.is_none()
            && ledger.control.is_empty()
            && ledger.child_leases.is_empty(),
        "provider finish retained a private owned frontier",
    )?;
    // Even untouched demands need their real zero-word anchor. Refresh every
    // scratch group after public hashing has advanced its actual source rows.
    let refresh_timing = timing::span("final_declaration_refresh_inclusive");
    for (namespace, owner) in ledger.demands.keys().copied().collect::<Vec<_>>() {
        let job = scratch_job(&ledger, namespace, owner, &BTreeSet::new())?;
        let fragment = execute::declare_scratch(program, names, &mut ledger, job)?;
        retain_scratch(&mut steps, fragment)?;
    }
    let journal = execute::declare_journal(program, names, &mut ledger, &[])?;
    execute::replace_journal_recipe(&mut steps, journal.steps);
    execute::finalize_declarations(&mut steps, &ledger)?;
    drop(refresh_timing);
    if let Some(retained) = &retained_provider {
        retained.check_final_resources(&ledger)?;
    }
    let final_allocator = ledger
        .owned
        .get(&27)
        .ok_or_else(|| invalid("message loses actual allocator27"))?;
    require(
        initial_allocator[0] == 27 && final_allocator.len() == 2 && final_allocator[0] == 27,
        "message allocator schema differs",
    )?;
    let claim = MessageClaim {
        admission,
        old_root,
        new_root,
        initial_next_owner: initial_allocator[1],
        final_next_owner: final_allocator[1],
        expected,
        native_receipts,
        native_receipts_v2,
    };
    let plan = MessagePlan {
        claim,
        steps: steps
            .into_iter()
            .map(serde_json::from_value)
            .collect::<std::result::Result<_, _>>()?,
    };
    message_plan::execute_with_retained_provider(program, names, plan, retained_provider)
}
