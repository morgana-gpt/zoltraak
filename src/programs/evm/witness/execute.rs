//! Generic opcode and owned service-phase witness execution.
//! Advice selects attempts, never permissions. Actual kernels/local equations,
//! read audits and Ledger cuts decide transitions. A block coordinator still
//! provides genuine declarations and closes the complete typed witness.
use super::{
    inputs::{self, CompiledPureDirectory, GatherOutcome},
    resources::{self, Ledger, ResourceKey},
};
use crate::programs::evm::{
    circuit::{NamedCircuit, PortWord},
    control::ExecutionControl,
    integers,
    native_receipt::{NativeOutputV2, NativeReceiptV1, NativeReceiptV2},
    validate,
};
use crate::{Error, ErrorPath, ErrorType, Result, dsl::Program};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
#[path = "phase_call.rs"]
mod phase_call;
#[path = "phase_copy.rs"]
mod phase_copy;
#[path = "phase_creation.rs"]
mod phase_creation;
#[path = "phase_exp.rs"]
mod phase_exp;
#[path = "phase_exp_power_two.rs"]
mod phase_exp_power_two;
#[path = "phase_hash.rs"]
mod phase_hash;
#[path = "phase_journal.rs"]
mod phase_journal;
#[path = "phase_lifecycle.rs"]
mod phase_lifecycle;
#[path = "phase_native.rs"]
mod phase_native;
#[path = "phase_native_external.rs"]
mod phase_native_external;
#[path = "phase_native_hash.rs"]
mod phase_native_hash;
#[path = "phase_native_identity.rs"]
mod phase_native_identity;
#[path = "phase_native_modexp.rs"]
mod phase_native_modexp;
#[path = "phase_return.rs"]
mod phase_return;
#[path = "phase_rollback.rs"]
pub(crate) mod rollback;
#[path = "timing.rs"]
pub(crate) mod timing;
pub type Frames = Vec<Vec<Vec<u64>>>;
fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason.into())
}
fn require(ok: bool, reason: impl Into<String>) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid(reason)) }
}
fn directory(program: &Program, names: &[String]) -> Result<()> {
    require(
        names.len() == program.source.components.len()
            && names.iter().all(|name| !name.is_empty())
            && names.iter().collect::<BTreeSet<_>>().len() == names.len(),
        "witness component directory differs from actual program",
    )
}

pub struct Fragment {
    pub frames: Frames,
    pub steps: Vec<Value>,
    pub report: Value,
    pub next: Vec<u64>,
    pub native_receipt: Option<NativeReceiptV1>,
    pub native_receipt_v2: Option<NativeReceiptV2>,
}
pub struct OpcodeExecution {
    pub component: String,
    pub inputs: Vec<u64>,
    pub frames: Frames,
    pub messages: validate::WordMessages,
    pub next_tag: u64,
    /// Service recipes that follow the actual opcode kernel, in execution order.
    pub extra_steps: Vec<Value>,
}
pub enum OpcodePreparation {
    Ready(OpcodeExecution),
    NeedsResources(Vec<ResourceKey>),
}

fn candidate(circuit: &NamedCircuit, opcode: u64) -> bool {
    if !circuit.name.starts_with("opcode_") {
        return false;
    }
    let Some(control) = circuit.receives.iter().find(|port| {
        port.len() == 11 && matches!(port.first(), Some(PortWord::Constant { word: 2 }))
    }) else {
        return false;
    };
    if let PortWord::Constant { word } = control[1] {
        return word == opcode;
    }
    // Names only enumerate attempts. Actual control and local guards bind it.
    let bytes: Vec<u64> = circuit
        .name
        .match_indices("0x")
        .filter_map(|(at, _)| {
            circuit
                .name
                .get(at + 2..at + 4)
                .and_then(|s| u64::from_str_radix(s, 16).ok())
        })
        .collect();
    if circuit.name.contains("_to_") && bytes.len() == 2 {
        bytes[0] <= opcode && opcode <= bytes[1]
    } else {
        bytes.contains(&opcode)
    }
}

/// Gather and run one source opcode without changing the ledger. The caller
/// may install only actual-demand declarations for NeedsResources, then retry.
/// Constructor conformations not installed here fail explicitly. Fault dispatch
/// is accepted only from the actual source control and executed by shared_fault.
/// General EXP completes its resource-free arithmetic/resume before exposing one
/// paired RAM cut; callers must retain the returned ordered extra_steps.
pub fn prepare_opcode(
    program: &Program,
    names: &[String],
    circuits: &BTreeMap<usize, NamedCircuit>,
    pure_callees: &BTreeMap<String, NamedCircuit>,
    compiled: &CompiledPureDirectory<'_>,
    ledger: &Ledger,
) -> Result<OpcodePreparation> {
    let _timing = timing::span("opcode_prepare_inclusive");
    directory(program, names)?;
    require(
        names.len() == program.source.components.len() && std::ptr::eq(compiled.program(), program),
        "opcode directories do not refer to the exact program",
    )?;
    require(
        ledger.pending.is_none(),
        "opcode attempted while an owned phase is pending",
    )?;
    let control = ExecutionControl::from_tuple(&ledger.control)?;
    if control.dispatch == 65536 {
        let id = names
            .iter()
            .position(|name| name == "shared_fault")
            .ok_or_else(|| invalid("actual program has no shared_fault kernel"))?;
        let inputs = vec![
            control.run,
            control.frame,
            control.code,
            control.clock,
            control.pc,
            u64::from(control.gas),
            u64::from(control.height),
            control.code_size,
            u64::from(control.memory_words),
        ];
        timing::add("shared_fault_attempts", 1);
        let execution = {
            let _timing = timing::span("opcode_program_run");
            program.run(id as u32, &inputs, |_, _, _, _| {
                Err(invalid("unexpected shared_fault advice"))
            })?
        };
        {
            let _timing = timing::span("opcode_candidate_local_check");
            validate::local_frames(&program.source, &execution.frames)?;
        }
        let messages_timing = timing::span("opcode_messages_and_read_audit");
        let messages = validate::word_messages(&program.source, &execution.frames)?;
        require(
            messages.receives == vec![control.to_tuple()?]
                && messages.sends
                    == vec![vec![
                        16,
                        control.run,
                        control.frame,
                        control.clock,
                        2,
                        0,
                        0,
                        0,
                        0,
                    ]],
            "shared_fault changed its actual owned cut",
        )?;
        drop(messages_timing);
        return Ok(OpcodePreparation::Ready(OpcodeExecution {
            component: names[id].clone(),
            inputs,
            frames: execution.frames,
            messages,
            next_tag: 16,
            extra_steps: vec![],
        }));
    }
    require(
        control.dispatch <= 255,
        "unsupported source dispatch conformation",
    )?;
    let mut missing = BTreeSet::new();
    let mut errors = vec![];
    let mut candidates = circuits
        .iter()
        .filter(|(_, c)| candidate(c, control.dispatch))
        .collect::<Vec<_>>();
    // Try ordinary conformations first; pessimistic source guards remain the
    // authority for exceptional execution, never an external failure flag.
    candidates.sort_by_key(|(id, circuit)| (circuit.name.contains("pessimistic"), **id));
    for (&id, circuit) in candidates {
        timing::add("opcode_candidate_attempts", 1);
        require(
            names.get(id) == Some(&circuit.name),
            "raw circuit index/name differs from actual program",
        )?;
        let gather_timing = timing::span("opcode_gather_inclusive");
        let proposal = if circuit.name == phase_exp_power_two::COMPONENT {
            phase_exp_power_two::propose(&control, |key| ledger.lookup(key))?
        } else {
            None
        };
        let gathered = if let Some(proposal) = proposal {
            Ok(GatherOutcome::Ready(proposal))
        } else {
            inputs::GatherTemplate::new(circuit, pure_callees, compiled).gather_with_owned(
                &control,
                |key| ledger.lookup(key),
                |flag| Ok(ledger.owned.get(&flag).cloned()),
                |target, args| {
                    let name = names
                        .get(target as usize)
                        .ok_or_else(|| invalid("pure callee outside actual program"))?;
                    require(
                        compiled.entry(name).is_some_and(|e| e.component == target),
                        "uncertified pure callee",
                    )?;
                    let evaluated = {
                        let _timing = timing::span("gather_pure_program_run_nested");
                        compiled
                            .program()
                            .run(target, args, |_, site, context, count| {
                                integers::witness_advice(site, context, count)
                            })?
                    };
                    {
                        let _timing = timing::span("gather_pure_local_check_nested");
                        validate::local_frames(&program.source, &evaluated.frames)?;
                    }
                    Ok(evaluated.outputs)
                },
            )
        };
        drop(gather_timing);
        let gathered = match gathered {
            Ok(GatherOutcome::Ready(g)) => g,
            Ok(GatherOutcome::Unresolved(u)) => {
                timing::add("opcode_gather_unresolved", 1);
                for blocked in u.blocked {
                    if let Some(key) = blocked.key {
                        missing.insert(key);
                    }
                }
                continue;
            }
            Err(error) => {
                timing::add("opcode_gather_errors", 1);
                errors.push(error.to_string());
                continue;
            }
        };
        let evaluated = {
            let _timing = timing::span("opcode_program_run");
            program.run(id as u32, &gathered.inputs, |_, site, context, count| {
                integers::witness_advice(site, context, count)
            })
        };
        let execution = match evaluated {
            Ok(e) => e,
            Err(error) => {
                timing::add("opcode_program_run_errors", 1);
                errors.push(error.to_string());
                continue;
            }
        };
        let checked = {
            let _timing = timing::span("opcode_candidate_local_check");
            validate::local_frames(&program.source, &execution.frames)
        };
        if let Err(error) = checked {
            timing::add("opcode_candidate_local_rejections", 1);
            errors.push(error.to_string());
            continue;
        }
        let messages = {
            let _timing = timing::span("opcode_messages_and_read_audit");
            let messages = validate::word_messages(&program.source, &execution.frames)?;
            resources::audit_gathered(&gathered, &messages)?;
            let received = resources::unique(&messages.receives, 2)?;
            require(
                ExecutionControl::from_tuple(&received)?.to_tuple()? == control.to_tuple()?,
                "opcode did not consume actual hot control",
            )?;
            messages
        };
        let next: Vec<_> = [2, 16, 17, 28, 32, 43, 103]
            .into_iter()
            .filter(|tag| messages.sends.iter().any(|row| row.first() == Some(tag)))
            .collect();
        require(
            next.len() == 1,
            "unimplemented or ambiguous opcode owned phase",
        )?;
        let mut frames = execution.frames;
        let mut messages = messages;
        let mut next_tag = next[0];
        let mut extra_steps = vec![];
        if next_tag == 103 {
            let _timing = timing::span("opcode_exp_completion_inclusive");
            // EXP begin consumes the lower stack endpoint; only resume emits
            // its replacement. Compose the actual source phases before applying
            // one strict RAM transition, rather than inventing an interim row.
            let request = resources::unique(&messages.sends, 103)?;
            let saved = resources::unique(&messages.sends, 104)?;
            let completion = phase_exp::execute(program, names, &request, &saved)?;
            require(
                frames.len() == completion.frames.len(),
                "EXP opcode/service component directories differ",
            )?;
            for (destination, visits) in frames.iter_mut().zip(completion.frames) {
                destination.extend(visits);
            }
            extra_steps = completion.steps;
            validate::local_frames(&program.source, &frames)?;
            messages = validate::word_messages(&program.source, &frames)?;
            let mut private = BTreeMap::<Vec<u64>, i64>::new();
            for (rows, sign) in [(&messages.sends, 1), (&messages.receives, -1)] {
                for row in rows
                    .iter()
                    .filter(|row| matches!(row.first(), Some(103 | 104 | 105 | 106)))
                {
                    *private.entry(row.clone()).or_default() += sign;
                }
            }
            require(
                private.values().all(|count| *count == 0),
                "EXP opcode/job/result/saved packets failed internal closure",
            )?;
            require(
                resources::frontier(&messages.receives, &messages.sends, 2)?
                    == control.to_tuple()?,
                "EXP complete fragment consumes another actual hot control",
            )?;
            resources::frontier(&messages.sends, &messages.receives, 2)?;
            next_tag = 2;
        }
        timing::add("opcode_candidates_accepted", 1);
        return Ok(OpcodePreparation::Ready(OpcodeExecution {
            component: circuit.name.clone(),
            inputs: gathered.inputs,
            frames,
            messages,
            next_tag,
            extra_steps,
        }));
    }
    if !missing.is_empty() {
        return Ok(OpcodePreparation::NeedsResources(
            missing.into_iter().collect(),
        ));
    }
    Err(invalid(format!(
        "no implemented valid opcode conformation; errors={errors:?}"
    )))
}

fn register_outputs(ledger: &mut Ledger, messages: &validate::WordMessages) -> Result<()> {
    for row in &messages.sends {
        if row.len() == 6 && row[0] == 5 {
            let key = (row[1], row[3]);
            require(
                ledger.demands.get(&key).is_none_or(|old| old == row),
                "declaration demand identity changed",
            )?;
            ledger.demands.insert(key, row.clone());
        }
    }
    // A complete return/rollback/copy phase may produce and consume its own
    // continuation internally. Register only the actual surviving owned cut.
    let mut saved = BTreeMap::<Vec<u64>, i64>::new();
    for (rows, sign) in [(&messages.sends, 1), (&messages.receives, -1)] {
        for row in rows
            .iter()
            .filter(|row| matches!(row.first(), Some(7 | 35 | 104)))
        {
            *saved.entry(row.clone()).or_default() += sign;
        }
    }
    for (row, count) in saved {
        require((-1..=1).contains(&count), "duplicate saved continuation")?;
        if count == 1 {
            require(
                ledger.owned.get(&row[0]).is_none(),
                "saved continuation already pending",
            )?;
            ledger.owned.insert(row[0], row);
        }
    }
    Ok(())
}
pub fn apply_opcode(ledger: &mut Ledger, opcode: &OpcodeExecution) -> Result<()> {
    let _timing = timing::span("opcode_ledger_apply");
    ledger.apply(&opcode.messages, &opcode.component, opcode.next_tag)?;
    register_outputs(ledger, &opcode.messages)
}

/// Execute the real declaration protocol, matching its actual demand5.
/// Existing current histories are preserved; only emitted initial rows seed
/// previously absent keys. Keep this replacement recipe and refresh it later.
pub fn declare_scratch(
    program: &Program,
    names: &[String],
    ledger: &mut Ledger,
    job: crate::programs::evm::declarations::ScratchDeclarationJob,
) -> Result<Fragment> {
    let _timing = timing::span("scratch_declaration_inclusive");
    timing::add("scratch_requested_cells", job.words.len());
    directory(program, names)?;
    let demand = ledger
        .demands
        .get(&(job.namespace, job.owner))
        .ok_or_else(|| invalid("scratch declaration has no actual source demand"))?;
    require(
        *demand
            == [
                5,
                job.namespace,
                job.run,
                job.owner,
                job.limit,
                job.final_clock,
            ],
        "scratch job differs from actual demand",
    )?;
    let indices: BTreeSet<_> = job.words.iter().map(|word| word.index).collect();
    require(
        ledger
            .memory
            .keys()
            .filter(|key| key.0 == job.namespace && key.1 == job.owner)
            .all(|key| indices.contains(&key.2)),
        "scratch replacement omits a current history",
    )?;
    let encoded = json!({"run":job.run,"namespace":job.namespace,"owner":job.owner,
        "limit":job.limit,"final_clock":job.final_clock,"words":job.words});
    let execution = crate::programs::evm::declarations::execute(program, names, &job)?;
    timing::generated_words("scratch_generated_frame_words", &execution.frames);
    timing::add(
        "scratch_generated_initial_ram_rows",
        execution.report.initial_memory.len(),
    );
    require(
        execution.report.demand == *demand,
        "scratch engine consumed different demand",
    )?;
    for row in &execution.report.initial_memory {
        resources::seed_initial(ledger, row.clone())?;
    }
    let next = ledger.pending.as_ref().unwrap_or(&ledger.control).clone();
    Ok(Fragment {
        frames: execution.frames,
        steps: vec![
            json!({"replacement_key":format!("scratch:{}:{}",job.namespace,job.owner),
            "operation":{"kind":"scratch_declarations","job":encoded}}),
        ],
        report: json!({"demand":execution.report.demand,"closing_promises_pending":true}),
        next,
        native_receipt: None,
        native_receipt_v2: None,
    })
}

/// Jointly regenerate the single journal provider using its actual24. A new
/// index is zero-initialized by source declaration frames, never a free row.
pub fn declare_journal(
    program: &Program,
    names: &[String],
    ledger: &mut Ledger,
    new_indices: &[u64],
) -> Result<Fragment> {
    let _timing = timing::span("journal_declaration_inclusive");
    timing::add("journal_requested_new_indices", new_indices.len());
    directory(program, names)?;
    let demand = ledger.journal_demand.clone();
    require(
        demand.len() == 4 && demand[0] == 24,
        "journal has no actual demand24",
    )?;
    let mut endpoints: Vec<_> = ledger
        .memory
        .iter()
        .filter(|(key, _)| (8..=10).contains(&key.0) && key.1 == demand[1])
        .map(|(_, row)| row.clone())
        .collect();
    let mut seen = BTreeSet::new();
    for &index in new_indices {
        require(
            seen.insert(index)
                && index < demand[2]
                && (8..=10).all(|ns| !ledger.memory.contains_key(&(ns, demand[1], index))),
            "journal requested index is repeated, partially present or out of demand",
        )?;
        for ns in 8..=10 {
            endpoints.push(vec![1, ns, demand[1], index, 0, 0, 0, 0, 0]);
        }
    }
    let execution = phase_journal::execute(program, names, &demand, &endpoints)?;
    timing::generated_words("journal_generated_frame_words", &execution.frames);
    timing::add("journal_generated_initial_ram_rows", execution.initial_memory.len());
    for row in &execution.initial_memory {
        resources::seed_initial(ledger, row.clone())?;
    }
    let mut steps = execution.steps;
    for (index, step) in steps.iter_mut().enumerate() {
        step["replacement_key"] = json!(format!("journal:{index}"));
    }
    Ok(Fragment {
        frames: execution.frames,
        steps,
        report: json!({"demand":demand,"closing_promises_pending":true}),
        next: ledger.pending.as_ref().unwrap_or(&ledger.control).clone(),
        native_receipt: None,
        native_receipt_v2: None,
    })
}

/// Replace the complete journal recipe as a group; individual triple/anchor
/// replacement is not valid. All retained actual recipe keys are local to one
/// message and independent of a block/transaction index.
pub fn replace_journal_recipe(steps: &mut Vec<Value>, fresh: Vec<Value>) {
    steps.retain(|step| {
        !step["replacement_key"]
            .as_str()
            .is_some_and(|key| key.starts_with("journal:"))
    });
    steps.extend(fresh);
}

fn number(value: &Value) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| invalid("generated recipe word is not u64"))
}
/// Refresh only generated declaration promises from actual current histories.
/// The result must be replayed by message_plan and fully validated; this does
/// not bless a mismatching final state or add private public endpoints.
pub fn finalize_declarations(steps: &mut [Value], ledger: &Ledger) -> Result<()> {
    let _timing = timing::span("declaration_finalize_inclusive");
    for step in steps {
        let Some(key) = step["replacement_key"].as_str().map(str::to_owned) else {
            continue;
        };
        let operation = &mut step["operation"];
        if key.starts_with("code-scan:") {
            let args = operation["inputs"]
                .as_array_mut()
                .ok_or_else(|| invalid("scanner recipe ABI"))?;
            require(matches!(args.len(), 16 | 17), "scanner recipe ABI width")?;
            let owner = number(&args[3])?;
            let index = number(&args[5])?;
            args[12] = json!(ledger.read(5, owner, index)?[4]);
            args[13] = json!(ledger.read(1, owner, index)?[4]);
            if index == 0 {
                args[14] = json!(ledger.read(7, owner, 0)?[4]);
            }
        } else if key.starts_with("code-tail:") {
            let args = operation["inputs"]
                .as_array_mut()
                .ok_or_else(|| invalid("tail recipe ABI"))?;
            require(matches!(args.len(), 10 | 11), "tail recipe ABI width")?;
            let first = if args.len() == 10 { 8 } else { 9 };
            let owner = number(&args[3])?;
            let size = number(&args[4])?;
            if size % 32 == 0 {
                args[first] = json!(ledger.read(5, owner, size / 32)?[4]);
            }
            args[first + 1] = json!(ledger.read(5, owner, size / 32 + 1)?[4]);
        } else if key.starts_with("code-manifest:") {
            let args = operation["inputs"]
                .as_array_mut()
                .ok_or_else(|| invalid("manifest recipe ABI"))?;
            require(args.len() == 11, "manifest recipe ABI width")?;
            args[10] = json!(ledger.read(7, number(&args[2])?, number(&args[3])?)?[4]);
        } else if key.starts_with("scratch:") {
            let ns = number(&operation["job"]["namespace"])?;
            let owner = number(&operation["job"]["owner"])?;
            operation["job"]["words"] = json!(
                ledger
                    .memory
                    .iter()
                    .filter(|(key, _)| key.0 == ns && key.1 == owner)
                    .map(|(key, row)| json!({"index":key.2,"timestamp":row[4],"value":&row[5..9]}))
                    .collect::<Vec<_>>()
            );
        } else if key == "root-auxiliary" {
            let job = &mut operation["job"];
            job["state"]=json!(ledger.kv.values().filter(|row|matches!(row[1],12|13|14))
                .map(|row|json!({"namespace":row[1],"owner":&row[2..5],"key":&row[6..10],"timestamp":row[10],"value":&row[11..15]})).collect::<Vec<_>>());
            let run = number(&job["admission"]["run"])?;
            let input_owner = number(&job["admission"]["input"]["owner"])?;
            job["input_timestamps"] = json!(
                ledger
                    .memory
                    .values()
                    .filter(|row| row[1] == 2 && row[2] == input_owner)
                    .map(|row| json!({"index":row[3],"timestamp":row[4]}))
                    .collect::<Vec<_>>()
            );
            job["history_timestamps"] = json!(
                ledger
                    .kv
                    .values()
                    .filter(|row| matches!(row[1], 18 | 19))
                    .map(|row| json!({"namespace":row[1],"index":&row[6..10],"timestamp":row[10]}))
                    .collect::<Vec<_>>()
            );
            job["environment_timestamps"] = json!(
                [
                    0x32, 0x3a, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x48, 0x4a, 0x49
                ]
                .into_iter()
                .map(|key| Ok(ledger.read(6, run, key)?[4]))
                .collect::<Result<Vec<_>>>()?
            );
        } else if key == "trie-provider" {
            let generation = number(&operation["job"]["generation"])?;
            for account in operation["job"]["accounts"]
                .as_array_mut()
                .ok_or_else(|| invalid("trie recipe accounts"))?
            {
                let owner: [u64; 3] = serde_json::from_value(account["address"].clone())?;
                for (field, name) in [(0, "balance"), (1, "code_hash"), (2, "metadata")] {
                    if account["fields"][name].is_null() {
                        continue;
                    }
                    let row = ledger
                        .lookup(&ResourceKey::Kv {
                            kind: 16,
                            owner,
                            scope: generation,
                            key: [field, 0, 0, 0],
                        })?
                        .ok_or_else(|| invalid("trie closing account has no actual history"))?;
                    require(
                        account["fields"][name]["value"] == json!(&row[11..15]),
                        "actual account differs from requested closing trie state",
                    )?;
                    account["fields"][name]["timestamp"] = json!(row[10]);
                }
                for (field, endpoint) in account["lifecycle"]
                    .as_array_mut()
                    .ok_or_else(|| invalid("trie lifecycle recipe"))?
                    .iter_mut()
                    .enumerate()
                {
                    let row = ledger
                        .lookup(&ResourceKey::Kv {
                            kind: 22,
                            owner,
                            scope: generation,
                            key: [field as u64, 0, 0, 0],
                        })?
                        .ok_or_else(|| invalid("trie lifecycle closing history missing"))?;
                    require(
                        row[11] == number(&endpoint["value"])? && row[12..15] == [0; 3],
                        "actual lifecycle differs from closing trie state",
                    )?;
                    endpoint["timestamp"] = json!(row[10]);
                }
                for slot in account["slots"]
                    .as_array_mut()
                    .ok_or_else(|| invalid("trie storage recipe"))?
                {
                    let key: [u64; 4] = serde_json::from_value(slot["slot"].clone())?;
                    for (kind, value, time) in [
                        (11, "current_value", "current_timestamp"),
                        (15, "original_value", "original_timestamp"),
                    ] {
                        let row = ledger
                            .lookup(&ResourceKey::Kv {
                                kind,
                                owner,
                                scope: generation,
                                key,
                            })?
                            .ok_or_else(|| invalid("trie storage closing history missing"))?;
                        require(
                            slot[value] == json!(&row[11..15]),
                            "actual slot differs from closing trie state",
                        )?;
                        slot[time] = json!(row[10]);
                    }
                }
            }
            // Manifest job timestamps are the genuine BEFORE histories checked
            // when the provider ran. Only the code declaration's final promise
            // advances; replacing trie BEFORE stamps with current AFTER would
            // break the source history chain.
        } else if key.starts_with("journal:") {
            require(
                operation["kind"] == "kernel"
                    && operation["component"]
                        .as_str()
                        .is_some_and(|name| name.starts_with("declare_journal_")),
                "journal group recipe differs",
            )?;
        } else {
            return Err(invalid("unknown generated declaration replacement key"));
        }
    }
    Ok(())
}

/// Actual root failure preflight. Missing journal triples are returned as
/// keys, then their genuine headers reveal the required undo KV keys on retry.
/// This grants no declaration or zero-value authority.
pub fn required_root_rollback_resources(
    halt: &[u64],
    head: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<ResourceKey>> {
    require(
        halt.len() == 9 && halt[0] == 16 && halt[4] <= 2 && halt[3] != 0,
        "root rollback preflight requires actual ordinary halt",
    )?;
    require(
        head.len() == 4 && head[..2] == [21, halt[1]] && head[2] <= halt[3],
        "root rollback preflight requires actual owned head",
    )?;
    if halt[4] == 0 {
        return Ok(vec![]);
    }
    rollback::required_resources(&[9, halt[1], halt[3], head[3], 0, halt[2]], |key| {
        lookup(key)
    })
}

pub fn required_pending(ledger: &Ledger) -> Result<Vec<ResourceKey>> {
    let packet = ledger
        .pending
        .as_ref()
        .ok_or_else(|| invalid("no owned phase is pending"))?;
    let memory = |keys: Vec<(u64, u64, u64)>| {
        keys.into_iter()
            .map(|(namespace, owner, index)| ResourceKey::Memory {
                namespace,
                owner,
                index,
            })
            .collect()
    };
    match packet[0] {
        17 => Ok(memory(phase_copy::required_copy_words(packet)?)),
        32 => Ok(memory(phase_hash::required_hash_words(packet)?)),
        103 => Ok(vec![]),
        30 => phase_native::required_resources(packet, |key| ledger.lookup(key)),
        31 => super::root::delegation::required_child_resources(
            packet,
            ledger
                .owned
                .get(&21)
                .ok_or_else(|| invalid("missing actual journal head"))?,
            |key| ledger.lookup(key),
        ),
        43 | 45 | 49 => phase_creation::required(ledger),
        28 => phase_call::required_resolve(ledger),
        29 => phase_call::required_entry(ledger),
        16 if ledger
            .child_leases
            .get(&packet[2])
            .is_some_and(|l| l.as_slice() == [25, packet[1], packet[2], 1]) =>
        {
            phase_lifecycle::required_return(ledger)
        }
        16 if packet.get(4) == Some(&0) => Ok(memory(phase_return::required_return_words(
            packet,
            |key| {
                ledger.lookup(&ResourceKey::Memory {
                    namespace: key.0,
                    owner: key.1,
                    index: key.2,
                })
            },
        )?)),
        16 => phase_return::required_failure_resources(
            packet,
            ledger
                .owned
                .get(&21)
                .ok_or_else(|| invalid("failed return has no actual journal head"))?,
            |key| ledger.lookup(key),
        ),
        _ => Err(invalid("owned phase has no installed coordinator")),
    }
}

/// Execute an actual pending phase after all required resources were supplied by
/// genuine declarations. Native output is advice bound into an actual receipt;
/// recovery remains a mandatory independent verifier obligation.
pub fn execute_pending(
    program: &Program,
    names: &[String],
    ledger: &mut Ledger,
    native_output: Option<NativeOutputV2>,
) -> Result<Fragment> {
    let _timing = timing::span("owned_service_inclusive");
    timing::add("owned_service_calls", 1);
    directory(program, names)?;
    let packet = ledger
        .pending
        .clone()
        .ok_or_else(|| invalid("no owned phase is pending"))?;
    let mut receipt = None;
    let mut receipt_v2 = None;
    let mut retire = None;
    let mut retire_child = None;
    let (frames, steps, report, next_tag) = match packet[0] {
        17 => {
            let saved = ledger
                .owned
                .get(&7)
                .ok_or_else(|| invalid("copy has no actual saved7"))?;
            let e = phase_copy::execute(program, names, &packet, saved, |k| {
                ledger.lookup(&ResourceKey::Memory {
                    namespace: k.0,
                    owner: k.1,
                    index: k.2,
                })
            })?;
            retire = Some(7);
            (e.frames, e.steps, e.report, 2)
        }
        32 => {
            let saved = ledger
                .owned
                .get(&35)
                .ok_or_else(|| invalid("hash has no actual saved35"))?;
            let e = phase_hash::execute(program, names, &packet, saved, |k| {
                ledger.lookup(&ResourceKey::Memory {
                    namespace: k.0,
                    owner: k.1,
                    index: k.2,
                })
            })?;
            retire = Some(35);
            (e.frames, e.steps, e.report, 2)
        }
        103 => {
            let saved = ledger
                .owned
                .get(&104)
                .ok_or_else(|| invalid("EXP has no actual saved104"))?;
            let e = phase_exp::execute(program, names, &packet, saved)?;
            retire = Some(104);
            (e.frames, e.steps, e.report, 2)
        }
        30 => {
            let e = phase_native::execute(program, names, &packet, native_output, |k| {
                ledger.lookup(k)
            })?;
            receipt = e.receipt;
            receipt_v2 = e.native_receipt_v2;
            (e.frames, e.steps, e.report, 16)
        }
        31 => {
            let head = ledger
                .owned
                .get(&21)
                .ok_or_else(|| invalid("delegation has no actual journal head"))?;
            let e = super::root::delegation::execute_child(program, names, &packet, head, |k| {
                ledger.lookup(k)
            })?;
            (e.frames, e.steps, e.report, 29)
        }
        43 | 45 | 49 => return phase_creation::execute(program, names, ledger),
        28 => return phase_call::resolve(program, names, ledger),
        29 => return phase_call::enter(program, names, ledger),
        16 if ledger
            .child_leases
            .get(&packet[2])
            .is_some_and(|l| l.as_slice() == [25, packet[1], packet[2], 1]) =>
        {
            return phase_lifecycle::return_constructor(program, names, ledger);
        }
        16 => {
            let lease = ledger
                .child_leases
                .get(&packet[2])
                .ok_or_else(|| {
                    invalid("halt has no actual child25; root settlement uses root::complete")
                })?
                .clone();
            let e = if packet.get(4) == Some(&0) {
                phase_return::execute(program, names, &packet, &lease, |k| {
                    ledger.lookup(&ResourceKey::Memory {
                        namespace: k.0,
                        owner: k.1,
                        index: k.2,
                    })
                })?
            } else {
                let head = ledger
                    .owned
                    .get(&21)
                    .ok_or_else(|| invalid("failed return has no actual journal head"))?;
                phase_return::execute_failure(program, names, &packet, &lease, head, |key| {
                    ledger.lookup(key)
                })?
            };
            retire_child = Some(packet[2]);
            (e.frames, e.steps, e.report, 2)
        }
        _ => return Err(invalid("unimplemented owned phase coordinator")),
    };
    validate::local_frames(&program.source, &frames)?;
    let messages = validate::word_messages(&program.source, &frames)?;
    let next = resources::frontier(&messages.sends, &messages.receives, next_tag)?;
    ledger.apply(&messages, "owned phase", next_tag)?;
    if let Some(flag) = retire {
        ledger.owned.remove(&flag);
    }
    if let Some(child) = retire_child {
        ledger.child_leases.remove(&child);
    }
    register_outputs(ledger, &messages)?;
    Ok(Fragment {
        frames,
        steps,
        report,
        next,
        native_receipt: receipt,
        native_receipt_v2: receipt_v2,
    })
}

/// External native advice is requested only after genuine descriptor/input
/// preflight. Existing finite engines2–5 never invoke an output oracle.
pub fn needs_native_output(packet: &[u64]) -> Result<bool> {
    Ok(packet.first() == Some(&30) && phase_native::needs_output(packet)?)
}
pub fn native_input(packet: &[u64], ledger: &Ledger) -> Result<([u64; 3], u64, Vec<u8>)> {
    phase_native::input(packet, |key| ledger.lookup(key))
}
pub fn required_native_output(packet: &[u64], output: &NativeOutputV2) -> Result<Vec<ResourceKey>> {
    phase_native::required_output_resources(packet, output)
}
