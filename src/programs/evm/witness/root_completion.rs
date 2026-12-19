//! Complete an actual ordinary root halt, including owned failure rollback.
//! Missing histories are errors, never zero advice. Public95/96 remain outputs
//! until the caller checks the complete MessageClaim under the fixed source.
use super::super::{
    execute::rollback,
    resources::{ResourceKey, resource_key},
};
use crate::dsl::Program;
use crate::programs::evm::{
    copy::MemoryWord,
    integers,
    root_public::{
        self, LogCountEndpoint, LogMetadataEndpoint, PublicClaims, RootPublicJob, SettledResult,
    },
    validate,
};
use crate::{Error, ErrorPath, ErrorType, Result};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub type Frames = Vec<Vec<Vec<u64>>>;
pub type MemoryKey = (u64, u64, u64);

fn require(condition: bool, reason: &'static str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            reason,
        ))
    }
}
fn missing(reason: &'static str) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason)
}
fn ram_record(word: &MemoryWord) -> Vec<u64> {
    let mut row = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    row.extend(word.value);
    row
}
fn memory_key(row: &[u64]) -> Result<MemoryKey> {
    require(row.len() == 9 && row[0] == 1, "root completion RAM9 schema")?;
    Ok((row[1], row[2], row[3]))
}
fn read_ram(
    lookup: &mut impl FnMut(MemoryKey) -> Result<Option<Vec<u64>>>,
    key: MemoryKey,
) -> Result<Vec<u64>> {
    let row =
        lookup(key)?.ok_or_else(|| missing("root completion lacks actual current RAM history"))?;
    require(
        memory_key(&row)? == key,
        "root completion RAM lookup returned a different key",
    )?;
    Ok(row)
}
fn append(destination: &mut Frames, source: Frames) -> Result<()> {
    require(
        destination.len() == source.len(),
        "root completion frame table width",
    )?;
    for (to, mut from) in destination.iter_mut().zip(source) {
        to.append(&mut from);
    }
    Ok(())
}
fn one(rows: &[Vec<u64>], tag: u64) -> Result<Vec<u64>> {
    let selected = rows
        .iter()
        .filter(|row| row.first() == Some(&tag))
        .collect::<Vec<_>>();
    require(
        selected.len() == 1,
        "root completion packet tag is not unique",
    )?;
    Ok(selected[0].clone())
}
fn invoke(
    program: &Program,
    names: &[String],
    name: &str,
    inputs: Vec<u64>,
) -> Result<(Frames, Value)> {
    let id = names
        .iter()
        .position(|entry| entry == name)
        .ok_or_else(|| missing("root completion source kernel is absent"))?;
    let execution = program.run(id as u32, &inputs, |_, site, context, count| {
        integers::witness_advice(site, context, count)
    })?;
    validate::local_frames(&program.source, &execution.frames)?;
    Ok((
        execution.frames,
        json!({"replacement_key":null,"operation":{
        "kind":"kernel","component":name,"inputs":inputs}}),
    ))
}
fn padded_balance(
    rows: &mut BTreeMap<Vec<u64>, i64>,
    tuples: &[Vec<u64>],
    sign: i64,
) -> Result<()> {
    for row in tuples {
        require(
            row.len() <= 64,
            "root completion packet exceeds original bus width",
        )?;
        let mut padded = row.clone();
        padded.resize(64, 0);
        let count = rows.entry(padded).or_default();
        *count = count
            .checked_add(sign)
            .ok_or_else(|| missing("root completion packet count overflow"))?;
    }
    Ok(())
}
fn add_memory(rows: &mut BTreeMap<MemoryKey, Vec<u64>>, row: Vec<u64>) -> Result<()> {
    let key = memory_key(&row)?;
    if let Some(old) = rows.get(&key) {
        require(
            old == &row,
            "root completion joins inconsistent copies of one current RAM row",
        )?;
    } else {
        rows.insert(key, row);
    }
    Ok(())
}
fn add_range(keys: &mut BTreeSet<MemoryKey>, owner: u64, offset: u64, size: u64) -> Result<()> {
    if size == 0 {
        return Ok(());
    }
    let end = offset
        .checked_add(size)
        .ok_or_else(|| missing("root public source range overflow"))?;
    require(
        owner != 0 && offset < 1 << 26 && size < 1 << 26 && end < 1 << 26,
        "root public source is outside the ordinary affordable RAM domain",
    )?;
    for index in offset / 32..end.div_ceil(32) {
        keys.insert((0, owner, index));
    }
    Ok(())
}

pub struct RootCompletion {
    pub steps: Vec<Value>,
    pub frames: Frames,
    pub report: Value,
    /// Exact fragment boundary, NOT extra MessageClaim authority.
    pub initial_boundary: Vec<Vec<u64>>,
    pub final_boundary: Vec<Vec<u64>>,
    /// Caller must match the initial rows, then install these final histories.
    pub initial_memory: Vec<Vec<u64>>,
    pub final_memory: Vec<Vec<u64>>,
    /// Actual pre-fragment KV rows, including the count eventually consumed.
    pub initial_kv: Vec<Vec<u64>>,
    /// Surviving post-fragment KV histories after undo, excluding retired keys.
    pub final_kv: Vec<Vec<u64>>,
    /// The supplied lease72 and head21 are consumed without replacements.
    pub retired_owned: Vec<Vec<u64>>,
    /// Pre-fragment count17 row/key to retire; undo may internally restore count0.
    pub retired_kv: Vec<Vec<u64>>,
    /// Independently fixed95/96, checked against the actual produced messages.
    pub public_outputs: Vec<Vec<u64>>,
}

/// Inputs must be the actual emitted halt16, retained root lease72 and current
/// head21. Callbacks expose only already generated current histories. This
/// helper does not execute STOP, authorize missing providers, choose a root or
/// allocator endpoint, or certify that supplied boundary rows have producers.
pub fn execute(
    program: &Program,
    names: &[String],
    halt: &[u64],
    lease: &[u64],
    head: &[u64],
    expected: PublicClaims,
    mut lookup_ram: impl FnMut(MemoryKey) -> Result<Option<Vec<u64>>>,
    mut lookup_kv: impl FnMut(u64, [u64; 3], u64, [u64; 4]) -> Result<Option<Vec<u64>>>,
) -> Result<RootCompletion> {
    require(
        names.len() == program.source.components.len()
            && names.iter().collect::<BTreeSet<_>>().len() == names.len(),
        "root completion names differ from the fixed Program",
    )?;
    require(
        halt.len() == 9
            && halt[0] == 16
            && halt[2] != 0
            && halt[3] != 0
            && halt[4] <= 2
            && halt[5] <= u64::from(u32::MAX),
        "root completion requires an actual ordinary halt16",
    )?;
    require(
        halt[4] != 2 || halt[5..9] == [0; 4],
        "exceptional root halt must burn gas and have empty output",
    )?;
    let (run, frame, clock) = (halt[1], halt[2], halt[3]);
    require(
        lease == [72, run, frame],
        "root halt does not match the retained root lease72",
    )?;
    require(
        head.len() == 4 && head[..2] == [21, run] && head[2] <= clock,
        "root settlement lacks the actual current owned head21",
    )?;
    require(
        (halt[8] == 0 && halt[6..8] == [0, 0]) || (halt[8] != 0 && halt[6] == frame),
        "root completion return view is not canonical ordinary frame RAM",
    )?;
    let (adapter_frames, adapter_step) =
        invoke(program, names, "root_halt_adapter", halt[1..].to_vec())?;
    let adapter_messages = validate::word_messages(&program.source, &adapter_frames)?;
    let result = one(&adapter_messages.sends, 71)?;
    require(
        adapter_messages.receives.len() == 2
            && adapter_messages.receives.contains(&halt.to_vec())
            && adapter_messages.receives.contains(&lease.to_vec())
            && result
                == [
                    71, run, frame, clock, halt[4], halt[5], 0, halt[6], halt[7], halt[8],
                ],
        "root halt adapter changed the actual result fields/lease",
    )?;
    let mut frames = adapter_frames;
    let mut steps = vec![adapter_step];
    let mut settle_inputs = result[1..].to_vec();
    let mut initial_memory_undo = BTreeMap::new();
    let mut final_memory_undo = BTreeMap::new();
    let mut initial_kv_map = BTreeMap::new();
    let mut final_kv_map = BTreeMap::new();
    let settled_row;
    if halt[4] == 0 {
        let refund = read_ram(&mut lookup_ram, (4, frame, 0x103))?;
        require(
            refund[4] < clock && refund[6..9] == [0; 3],
            "root refund must be an actual scalar history strictly before settlement",
        )?;
        settle_inputs.extend([refund[5], refund[4], head[3], head[2]]);
        let (settle_frames, step) = invoke(program, names, "root_settle_success", settle_inputs)?;
        let messages = validate::word_messages(&program.source, &settle_frames)?;
        settled_row = one(&messages.sends, 88)?;
        let settled_clock = clock
            .checked_add(1)
            .ok_or_else(|| missing("root settlement clock overflow"))?;
        require(
            settled_row
                == [
                    88,
                    run,
                    frame,
                    settled_clock,
                    0,
                    halt[5],
                    0,
                    halt[6],
                    halt[7],
                    halt[8],
                    refund[5],
                ],
            "root settlement changed output, gas or raw refund",
        )?;
        let mut final_refund = refund.clone();
        final_refund[4] = clock;
        add_memory(&mut initial_memory_undo, refund)?;
        add_memory(&mut final_memory_undo, final_refund)?;
        append(&mut frames, settle_frames)?;
        steps.push(step);
    } else {
        settle_inputs.extend([head[3], head[2]]);
        let (settle_frames, step) = invoke(program, names, "root_settle_failure", settle_inputs)?;
        let messages = validate::word_messages(&program.source, &settle_frames)?;
        let cursor = one(&messages.sends, 9)?;
        let pending = one(&messages.sends, 87)?;
        require(
            messages.receives == vec![result.clone(), head.to_vec()]
                && messages.sends.len() == 2
                && cursor == [9, run, clock, head[3], 0, frame]
                && pending
                    == [
                        87, run, frame, halt[4], halt[5], 0, halt[6], halt[7], halt[8],
                    ],
            "root failure emitted another rollback scope/result",
        )?;
        let reverted = rollback::execute(program, names, &cursor, |key| match key {
            ResourceKey::Memory {
                namespace,
                owner,
                index,
            } => lookup_ram((*namespace, *owner, *index)),
            ResourceKey::Kv {
                kind,
                owner,
                scope,
                key,
            } => lookup_kv(*kind, *owner, *scope, *key),
        })?;
        for row in reverted.initial_resources {
            match resource_key(&row)? {
                ResourceKey::Memory { .. } => add_memory(&mut initial_memory_undo, row)?,
                key @ ResourceKey::Kv { .. } => {
                    initial_kv_map.insert(key, row);
                }
            }
        }
        for row in reverted.final_resources {
            match resource_key(&row)? {
                ResourceKey::Memory { .. } => add_memory(&mut final_memory_undo, row)?,
                key @ ResourceKey::Kv { .. } => {
                    final_kv_map.insert(key, row);
                }
            }
        }
        let mut joined_inputs = pending[1..].to_vec();
        joined_inputs.push(reverted.completion[3]);
        let (join_frames, join_step) =
            invoke(program, names, "root_settle_after_rollback", joined_inputs)?;
        let joined = validate::word_messages(&program.source, &join_frames)?;
        settled_row = one(&joined.sends, 88)?;
        require(
            joined.receives == vec![pending, reverted.completion.clone()]
                && joined.sends.len() == 1
                && settled_row
                    == [
                        88,
                        run,
                        frame,
                        reverted.completion[3],
                        halt[4],
                        halt[5],
                        0,
                        halt[6],
                        halt[7],
                        halt[8],
                        0,
                    ],
            "root rollback settlement changed output, gas, status or refund",
        )?;
        append(&mut frames, settle_frames)?;
        append(&mut frames, reverted.frames)?;
        append(&mut frames, join_frames)?;
        steps.push(step);
        steps.extend(reverted.steps);
        steps.push(join_step);
    }
    let settled_clock = settled_row[3];
    let count_key = ResourceKey::Kv {
        kind: 17,
        owner: [run, 0, 0],
        scope: 0,
        key: [0; 4],
    };
    let count = if let Some(row) = final_kv_map.get(&count_key) {
        row.clone()
    } else {
        lookup_kv(17, [run, 0, 0], 0, [0; 4])?
            .ok_or_else(|| missing("root completion lacks actual final KV17 log count"))?
    };
    initial_kv_map
        .entry(count_key.clone())
        .or_insert_with(|| count.clone());
    final_kv_map.remove(&count_key);
    require(
        count.len() == 15
            && count[..10] == [1, 17, run, 0, 0, 0, 0, 0, 0, 0]
            && count[10] < settled_clock
            && count[11] <= u64::from(u32::MAX)
            && count[12..15] == [0; 3],
        "root completion KV17 key, scalar or timestamp differs",
    )?;
    let log_count = count[11] as u32;
    require(
        halt[4] == 0 || log_count == 0,
        "failed root rollback did not restore the initial empty log prefix",
    )?;
    require(
        expected.summary.log_count == log_count && expected.events.len() == log_count as usize,
        "actual committed count differs from the independently fixed public claims",
    )?;
    let mut metadata = Vec::with_capacity(log_count as usize);
    let mut metadata_before = BTreeMap::new();
    let mut source_keys = BTreeSet::new();
    add_range(&mut source_keys, halt[6], halt[7], halt[8])?;
    for index in 0..log_count {
        let mut cells = Vec::with_capacity(6);
        for cell in 0..6 {
            let row = read_ram(&mut lookup_ram, (21, run, 6 * u64::from(index) + cell))?;
            require(
                row[4] < settled_clock,
                "log metadata is not a current pre-publication history",
            )?;
            add_memory(&mut metadata_before, row.clone())?;
            cells.push(row);
        }
        require(
            cells.iter().all(|row| row[4] == cells[0][4])
                && cells[0][7] <= u64::from(u32::MAX)
                && cells[0][8] == 0
                && cells[1][8] == 0
                && cells[1][7] <= 4
                && cells[1][6] < 1 << 26,
            "log metadata cells do not form one canonical coupled entry",
        )?;
        let topics: [[u64; 4]; 4] = std::array::from_fn(|i| cells[i + 2][5..9].try_into().unwrap());
        let topic_count = cells[1][7];
        require(
            topics[topic_count as usize..]
                .iter()
                .all(|word| *word == [0; 4]),
            "log metadata has nonzero inactive topic words",
        )?;
        let (owner, size) = (cells[1][5], cells[1][6]);
        require(
            size != 0 || owner == 0,
            "empty LOG metadata has a noncanonical snapshot owner",
        )?;
        add_range(&mut source_keys, owner, 0, size)?;
        metadata.push(LogMetadataEndpoint {
            index,
            timestamp: cells[0][4],
            address: cells[0][5..8].try_into().unwrap(),
            snapshot_owner: owner,
            data_length: size,
            topic_count,
            topics,
        });
    }
    let mut sources_before = BTreeMap::new();
    let mut memory = Vec::with_capacity(source_keys.len());
    for key in source_keys {
        let row = read_ram(&mut lookup_ram, key)?;
        require(
            row[4] < settled_clock,
            "public source RAM is not a current pre-publication history",
        )?;
        memory.push(MemoryWord {
            namespace: key.0,
            owner: key.1,
            index: key.2,
            timestamp: row[4],
            value: row[5..9].try_into().unwrap(),
        });
        add_memory(&mut sources_before, row)?;
    }
    let job = RootPublicJob {
        settled: SettledResult {
            run,
            frame,
            clock: settled_clock,
            status: settled_row[4],
            unused_gas: settled_row[5],
            output_namespace: 0,
            output_owner: halt[6],
            output_offset: halt[7],
            output_size: halt[8],
            refund_bits: settled_row[10],
        },
        log_count: LogCountEndpoint {
            timestamp: count[10],
            count: log_count,
        },
        metadata,
        memory,
        expected,
    };
    // RootPublicJob is intentionally deserialize-only in the frozen API.
    let public_step = json!({"replacement_key":null,"operation":{"kind":"root_public","job":{
        "settled":&job.settled,"log_count":&job.log_count,"metadata":&job.metadata,
        "memory":&job.memory,"expected":&job.expected}}});
    let public = root_public::execute(program, names, job)?;
    // RootPublic's internal hash engine must never gain missing zero authority.
    // Every actual initial row must be in the complete preflight snapshot.
    let mut seen_sources = BTreeSet::new();
    for word in &public.report.initial_memory {
        let row = ram_record(word);
        let key = memory_key(&row)?;
        require(
            sources_before.get(&key) == Some(&row) && seen_sources.insert(key),
            "root-public hash invented, changed or repeated an initial source row",
        )?;
    }
    require(
        seen_sources.len() == sources_before.len(),
        "root-public source preflight coverage differs",
    )?;
    let mut seen_metadata = BTreeSet::new();
    for word in &public.report.initial_metadata {
        let row = ram_record(word);
        let key = memory_key(&row)?;
        require(
            metadata_before.get(&key) == Some(&row) && seen_metadata.insert(key),
            "root-public metadata initial row differs from current generated history",
        )?;
    }
    require(
        seen_metadata.len() == metadata_before.len(),
        "root-public metadata coverage differs",
    )?;

    let mut initial_memory = initial_memory_undo;
    for row in metadata_before.into_values() {
        add_memory(&mut initial_memory, row)?;
    }
    for row in sources_before.into_values() {
        add_memory(&mut initial_memory, row)?;
    }
    let mut final_memory = final_memory_undo;
    for word in public
        .report
        .final_metadata
        .iter()
        .chain(&public.report.final_memory)
    {
        add_memory(&mut final_memory, ram_record(word))?;
    }
    require(
        initial_memory.len() == final_memory.len(),
        "root completion final RAM coverage differs",
    )?;
    for (key, old) in &initial_memory {
        let new = final_memory
            .get(key)
            .ok_or_else(|| missing("root completion lost a final RAM history"))?;
        require(
            new[4] > old[4]
                && ((halt[4] != 0 && matches!(key.0, 8..=10)) || new[5..9] == old[5..9]),
            "root completion changed a readonly value or failed to advance its history",
        )?;
    }
    let initial_memory = initial_memory.into_values().collect::<Vec<_>>();
    let final_memory = final_memory.into_values().collect::<Vec<_>>();
    let mut public_outputs = vec![public.report.expected.summary.to_tuple(run)];
    public_outputs.extend(
        public
            .report
            .expected
            .events
            .iter()
            .map(|event| event.to_tuple(run)),
    );
    let retired_owned = vec![lease.to_vec(), head.to_vec()];
    let retired_kv = vec![initial_kv_map[&count_key].clone()];
    let initial_kv = initial_kv_map.into_values().collect::<Vec<_>>();
    let final_kv = final_kv_map.into_values().collect::<Vec<_>>();
    let mut initial_boundary = vec![halt.to_vec(), lease.to_vec(), head.to_vec()];
    initial_boundary.extend(initial_kv.iter().cloned());
    initial_boundary.extend(initial_memory.iter().cloned());
    let mut final_boundary = public_outputs.clone();
    final_boundary.extend(final_memory.iter().cloned());
    final_boundary.extend(final_kv.iter().cloned());
    let report = json!({"scope":"conditional ordinary root completion including source-owned rollback; complete MessageClaim still required",
        "root_halt":halt,"consumed_root_lease":lease,"retired_head":head,"execution_result":result,
        "settled":settled_row,"public":public.report,"retired_kv":retired_kv,
        "initial_memory":initial_memory,"final_memory":final_memory,
        "initial_kv":initial_kv,"final_kv":final_kv,
        "snapshot_preflight_complete":true,"all_returned_initial_histories_matched":true,
        "stop_executed_here":false,"allocator_or_trie_roots_selected_here":false,
        "private_endpoints_used_as_claim_authority":false,"closed_message":false});
    append(&mut frames, public.frames)?;
    steps.push(public_step);
    validate::local_frames(&program.source, &frames)?;
    let messages = validate::word_messages(&program.source, &frames)?;
    let mut balance = BTreeMap::new();
    for (rows, sign) in [
        (&messages.sends, 1),
        (&messages.receives, -1),
        (&initial_boundary, 1),
        (&final_boundary, -1),
    ] {
        padded_balance(&mut balance, rows, sign)?;
    }
    require(
        balance.values().all(|count| *count == 0),
        "root completion actual fragment boundary does not close",
    )?;
    Ok(RootCompletion {
        steps,
        frames,
        report,
        initial_boundary,
        final_boundary,
        initial_memory,
        final_memory,
        initial_kv,
        final_kv,
        retired_owned,
        retired_kv,
        public_outputs,
    })
}
