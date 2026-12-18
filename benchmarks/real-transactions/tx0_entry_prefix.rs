//! Actual tx0 entry fragment: real root prelude and source-gathered executed bodies.
//! The first six are also checked against independently validated explicit ABIs.
//! This is witness generation plus local/history checks, NOT a MessageClaim.
//! Account/trie, journal, return and root settlement obligations remain OPEN.
//! Input preparation below only selects six audited source ABIs; Program::run
//! computes their outputs and validates the actual Boolean/word constraints.
#[path = "component_inputs.rs"]
mod component_inputs;
#[path = "message_claim.rs"]
mod message_claim;
#[path = "message_empty_root.rs"]
mod message_empty_root;
#[path = "message_empty_transfer.rs"]
mod message_empty_transfer;
#[path = "message_exp_fragment.rs"]
mod message_exp_fragment;
#[path = "message_native_fragment.rs"]
mod message_native_fragment;
#[path = "message_root_prelude.rs"]
mod message_root_prelude;
#[path = "tx0_copy_fragment.rs"]
mod tx0_copy_fragment;
#[path = "tx0_exp_power_two.rs"]
mod tx0_exp_power_two;
#[path = "tx0_hash_fragment.rs"]
mod tx0_hash_fragment;
#[path = "tx0_journal_declarations.rs"]
mod tx0_journal_declarations;
#[path = "tx0_message_claim.rs"]
mod tx0_message_claim;
#[path = "tx0_return_fragment.rs"]
mod tx0_return_fragment;
#[path = "tx0_root_completion.rs"]
mod tx0_root_completion;
#[path = "tx0_root_prelude.rs"]
mod tx0_root_prelude;

use component_inputs::{GatherOutcome, GatheredInputs, ResourceKey};
use rcs::dsl::Program;
use rcs::programs::evm::{
    circuit::{NamedCircuit, PortWord},
    control::ExecutionControl,
    copy, declarations, exponentiation, hash_slices, integers,
    message_plan::{Operation, PlannedStep},
    message_witness,
    native_receipt::NativeReceiptV1,
    root_auxiliary, root_public, trie_accounts, validate,
};
use rcs::{Error, ErrorPath, ErrorType, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use tx0_root_prelude::{Frames, RootPrelude};

const SOURCE_SHA: &str = "7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd";
const TRIE_INPUTS_SHA: &str = "242eed96bd2f8c60c07e0f03aae5d6c21715bc44dec20575be5cb23c5350b412";
const STEPS_SHA: &str = "798e2f59f704d97289d2599e1a44f728c64d40d66bcdbdc6e338dfea163c3fdb";
// Physical IDs are the maintained original source IDs, not opcode projections.
const PREFIX: [(usize, u64, u64); 6] = [
    (208, 0, 0x73),
    (214, 21, 0x32),
    (148, 22, 0x14),
    (208, 23, 0x61),
    (212, 26, 0x57),
    (203, 58, 0x5b),
];
const STACK_KEY: &str = "tx0:prefix-stack-declarations";
const COLD_KEY: &str = "tx0:prefix-cold-declarations";
const MEMORY_KEY: &str = "tx0:prefix-memory-declarations";
const JOURNAL_KEY: &str = "tx0:journal-declarations:";
type Key = (u64, u64, u64);

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, detail.into())
}
fn require(ok: bool, detail: impl Into<String>) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid(detail)) }
}
fn num(value: &Value) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| invalid("missing unsigned trace field"))
}
fn hex(value: &Value) -> Result<Vec<u8>> {
    let s = value
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .ok_or_else(|| invalid("missing hex byte string"))?;
    require(s.len() % 2 == 0, "odd hex byte string")?;
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| invalid("invalid hex byte")))
        .collect()
}
fn limbs(value: &Value) -> Result<[u64; 4]> {
    let s = value
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .ok_or_else(|| invalid("missing hex scalar"))?;
    require(!s.is_empty() && s.len() <= 64, "trace scalar width")?;
    let mut result = [0; 4];
    for (i, word) in result.iter_mut().enumerate() {
        let end = s.len().saturating_sub(16 * i);
        if end == 0 {
            break;
        }
        *word = u64::from_str_radix(&s[end.saturating_sub(16)..end], 16)
            .map_err(|_| invalid("invalid trace scalar"))?;
    }
    Ok(result)
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn ram_key(row: &[u64]) -> Result<Key> {
    require(
        row.len() == 9 && row[0] == 1,
        "expected exact nine-word RAM record",
    )?;
    Ok((row[1], row[2], row[3]))
}
fn resource_key(row: &[u64]) -> Result<ResourceKey> {
    require(row.first() == Some(&1), "resource packet tag")?;
    match row.len() {
        9 => Ok(ResourceKey::Memory {
            namespace: row[1],
            owner: row[2],
            index: row[3],
        }),
        15 => Ok(ResourceKey::Kv {
            kind: row[1],
            owner: row[2..5].try_into().unwrap(),
            scope: row[5],
            key: row[6..10].try_into().unwrap(),
        }),
        _ => Err(invalid("exact RAM9/KV15 resource schema required")),
    }
}
fn resource_clock(row: &[u64]) -> u64 {
    row[if row.len() == 9 { 4 } else { 10 }]
}
fn unique(rows: &[Vec<u64>], tag: u64) -> Result<Vec<u64>> {
    let mut selected = rows.iter().filter(|r| r.first() == Some(&tag));
    let result = selected
        .next()
        .ok_or_else(|| invalid(format!("missing generated tag {tag}")))?;
    require(
        selected.next().is_none(),
        format!("nonunique generated tag {tag}"),
    )?;
    Ok(result.clone())
}
/// Native30 is a distinct owned schema, never an ExecutionControl. The source
/// entry may physically emit compact9 while the worker receives raw11; only
/// those fixed trailing zero words may be restored for phase equality.
fn native_control(packet: &[u64]) -> Result<[u64; 11]> {
    require(
        matches!(packet.len(), 9 | 11) && packet[0] == 30,
        "native control needs its actual compact9/raw11 schema",
    )?;
    let mut raw = [0; 11];
    raw[..packet.len()].copy_from_slice(packet);
    require(
        raw[8..11] == [0; 3],
        "native control has nonzero reserved padding",
    )?;
    Ok(raw)
}
fn append(saved: &mut Frames, produced: Frames) -> Result<()> {
    require(
        saved.len() == produced.len(),
        "physical frame component count",
    )?;
    for (to, mut from) in saved.iter_mut().zip(produced) {
        to.append(&mut from);
    }
    Ok(())
}

struct Ledger {
    memory: BTreeMap<Key, Vec<u64>>,
    kv: BTreeMap<ResourceKey, Vec<u64>>,
    /// These are actual generated journal21/allocator27 packets, not counters.
    owned: BTreeMap<u64, Vec<u64>>,
    demands: BTreeMap<(u64, u64), Vec<u64>>,
    /// The actual root-issued demand24, consumed once by a grouped provider.
    journal_demand: Vec<u64>,
    /// Exact child25 packets emitted by completed entries, not host frame IDs.
    child_leases: BTreeMap<u64, Vec<u64>>,
    control: Vec<u64>,
    /// An actual owned phase packet replaces consumed hot control during CALL.
    pending: Option<Vec<u64>>,
    audits: Vec<Value>,
}
impl Ledger {
    fn lookup(&self, key: &ResourceKey) -> Result<Option<Vec<u64>>> {
        Ok(match key {
            ResourceKey::Memory {
                namespace,
                owner,
                index,
            } => self.memory.get(&(*namespace, *owner, *index)).cloned(),
            ResourceKey::Kv { .. } => self.kv.get(key).cloned(),
        })
    }
    fn read(&self, ns: u64, owner: u64, index: u64) -> Result<&[u64]> {
        let row = self
            .memory
            .get(&(ns, owner, index))
            .ok_or_else(|| invalid(format!("no GENERATED RAM history for {ns}/{owner}/{index}")))?;
        require(
            ram_key(row)? == (ns, owner, index),
            "RAM ledger key mismatch",
        )?;
        Ok(row)
    }
    fn stack(&self, c: &ExecutionControl, index: u64) -> Result<&[u64]> {
        self.read(3, c.frame, index)
    }
    fn check_stack(&self, c: &ExecutionControl, top: &Value) -> Result<()> {
        let top = top
            .as_array()
            .ok_or_else(|| invalid("missing top17 trace"))?;
        require(
            top.len() == usize::from(c.height).min(17),
            "top17 live height mismatch",
        )?;
        for (i, value) in top.iter().enumerate() {
            let row = self.stack(c, u64::from(c.height) - 1 - i as u64)?;
            require(
                row[5..9] == limbs(value)?,
                format!("generated live stack differs at top offset {i}"),
            )?;
        }
        Ok(())
    }
    // Exact cancellation removes dormant resource ports before enforcing one
    // current history per actual read. No unknown key receives a zero default.
    fn apply(
        &mut self,
        messages: &validate::WordMessages,
        label: &str,
        next_tag: u64,
    ) -> Result<()> {
        let incoming = self.pending.as_ref().unwrap_or(&self.control);
        let received = unique(&messages.receives, incoming[0])?;
        require(
            if incoming[0] == 30 {
                native_control(&received)? == native_control(incoming)?
            } else {
                received == *incoming
            },
            "kernel consumes a different owned control/phase record",
        )?;
        let outgoing = unique(&messages.sends, next_tag)?;
        let mut delta = BTreeMap::<Vec<u64>, i64>::new();
        for (rows, sign) in [(&messages.receives, 1), (&messages.sends, -1)] {
            for row in rows
                .iter()
                .filter(|r| matches!(r.len(), 9 | 15) && r[0] == 1)
            {
                *delta.entry(row.clone()).or_default() += sign;
            }
        }
        let mut incoming = BTreeMap::<ResourceKey, Vec<u64>>::new();
        let mut outputs = BTreeMap::<ResourceKey, Vec<u64>>::new();
        for (row, count) in delta {
            if count == 0 {
                continue;
            }
            require(count.abs() == 1, "duplicate active RAM port")?;
            let key = resource_key(&row)?;
            let old = if count > 0 {
                incoming.insert(key, row)
            } else {
                outputs.insert(key, row)
            };
            require(old.is_none(), "multiple active RAM records for a key")?;
        }
        require(
            incoming.len() == outputs.len(),
            "unpaired generated RAM history",
        )?;
        let mut changes = vec![];
        for (key, old) in incoming {
            let actual = self
                .lookup(&key)?
                .ok_or_else(|| invalid("active read has no generated provider"))?;
            require(
                actual == old,
                format!("stale or fabricated RAM read in {label}: {key:?}"),
            )?;
            let new = outputs
                .remove(&key)
                .ok_or_else(|| invalid("missing same-key RAM output"))?;
            require(
                resource_clock(&new) > resource_clock(&old),
                "active RAM clock did not strictly increase",
            )?;
            changes.push(json!({"before":old,"after":new}));
            match key {
                ResourceKey::Memory {
                    namespace,
                    owner,
                    index,
                } => {
                    self.memory.insert((namespace, owner, index), new);
                }
                ResourceKey::Kv { .. } => {
                    self.kv.insert(key, new);
                }
            }
        }
        require(outputs.is_empty(), "unconsumed active RAM output")?;
        for flag in [21, 27] {
            if messages.receives.iter().any(|r| r.first() == Some(&flag)) {
                let old = unique(&messages.receives, flag)?;
                require(
                    self.owned.get(&flag) == Some(&old),
                    "stale or invented journal/allocator packet",
                )?;
                let new = unique(&messages.sends, flag)?;
                require(
                    if flag == 21 {
                        new.len() == 4 && old.len() == 4 && new[1] == old[1] && new[2] > old[2]
                    } else {
                        new.len() == 2 && old.len() == 2 && new[1] > old[1]
                    },
                    "owned journal/allocator did not advance",
                )?;
                self.owned.insert(flag, new);
            }
        }
        if next_tag == 2 {
            self.control = outgoing;
            self.pending = None;
        } else {
            self.pending = Some(outgoing);
        }
        self.audits.push(json!({"component":label,"resource_changes":changes,
            "control":if self.pending.is_none(){Some(&self.control)}else{None},"pending_phase":self.pending}));
        Ok(())
    }
}

fn candidate(circuit: &NamedCircuit, opcode: u64) -> bool {
    if !circuit.name.starts_with("opcode_") || circuit.name.contains("pessimistic") {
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
    // Public family names only enumerate attempts. They do not authorize an
    // opcode: gather must bind the actual raw control receive, then the actual
    // kernel must pass all local guards before the ledger can change.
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
fn audit_gathered(gathered: &GatheredInputs, messages: &validate::WordMessages) -> Result<()> {
    for read in &gathered.reads {
        require(
            messages.receives.contains(&read.tuple),
            format!(
                "gathered receive{} was not emitted by the actual kernel",
                read.receive_index
            ),
        )?;
    }
    for read in &gathered.owned_reads {
        require(
            matches!(read.flag, 21 | 27) && messages.receives.contains(&read.tuple),
            format!(
                "gathered owned receive{} was not emitted by the actual kernel",
                read.receive_index
            ),
        )?;
    }
    for row in messages
        .receives
        .iter()
        .filter(|row| matches!(row.first(), Some(21 | 27)))
    {
        require(
            gathered.owned_reads.iter().any(|read| read.tuple == *row),
            "actual owned receive was not matched by the read-only gatherer",
        )?;
    }
    let mut counts = BTreeMap::<Vec<u64>, i64>::new();
    for (rows, sign) in [(&messages.receives, 1), (&messages.sends, -1)] {
        for row in rows
            .iter()
            .filter(|r| matches!(r.len(), 9 | 15) && r[0] == 1)
        {
            *counts.entry(row.clone()).or_default() += sign;
        }
    }
    for (row, n) in counts {
        if n > 0 {
            require(
                gathered.reads.iter().any(|r| r.tuple == row),
                "actual active RAM receive was not matched by the read-only gatherer",
            )?;
        }
    }
    Ok(())
}

fn observed_call_boundary(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    packet: &[u64],
    c: &ExecutionControl,
    sequence: usize,
    parent_step: &Value,
    resources: &Value,
    l: &mut Ledger,
    pure_advice: &[Value],
) -> Result<Value> {
    require(
        packet.len() == 33
            && packet[..3] == [28, c.run, c.clock]
            && packet[3] == c.clock + 1
            && matches!(packet[4], 0xf1 | 0xf4 | 0xfa)
            && packet[4] == c.dispatch
            && packet[5] == c.frame
            && packet[6] == c.code
            && packet[8] <= u64::from(c.gas)
            && packet[11] >= u64::from(c.memory_words)
            && packet[11] < 1 << 21
            && (packet[24..28] == [0; 4] || c.dispatch == 0xf1)
            && packet[32] == 0,
        "actual successful CALL-family preparation shape",
    )?;
    let grows = packet[11] != u64::from(c.memory_words);
    let growth_reply = if grows {
        let replies: Vec<_> = pure_advice
            .iter()
            .filter(|reply| {
                reply["name"] == "memory_grow"
                    && reply["arguments"].as_array().is_some_and(|arguments| {
                        arguments.len() == 10
                            && arguments[0] == c.gas
                            && arguments[1] == c.memory_words
                    })
                    && reply["outputs"] == json!([packet[8], packet[11]])
            })
            .collect();
        require(
            replies.len() == 1,
            "CALL growth packet lacks its exact certified actual memory_grow reply",
        )?;
        Some(replies[0])
    } else {
        require(
            packet[8] == u64::from(c.gas),
            "within-memory CALL changed gas before resolution",
        )?;
        None
    };
    require(
        packet[11].checked_mul(32) == Some(num(&parent_step["memory_bytes_after_opcode"])?),
        "source CALL paid extent differs from actual immediate post-op memory",
    )?;
    let parent_host = num(&parent_step["host_frame_id"])?;
    let records = resources["records"]
        .as_array()
        .ok_or_else(|| invalid("resource records missing"))?;
    let calls: Vec<_> = records
        .iter()
        .filter(|r| {
            r["event"] == "call_start"
                && r["origin"]["sequence"] == sequence
                && r["origin"]["opcode"] == parent_step["opcode"]
                && r["origin"]["pc"] == parent_step["pc"]
                && r["origin"]["host_frame_id"] == parent_host
                && r["parent_host_frame_id"] == parent_host
        })
        .collect();
    require(
        calls.len() == 1,
        "actual CALL has no unique captured child start",
    )?;
    let child = calls[0];
    let completions: Vec<_> = records
        .iter()
        .filter(|record| {
            record["event"] == "call_end"
                && record["host_frame_id"] == child["host_frame_id"]
                && record["parent_host_frame_id"] == parent_host
                && record["origin"] == child["origin"]
        })
        .collect();
    require(
        completions.len() == 1,
        "actual CALL has no unique captured child completion",
    )?;
    let context = &packet[13..17];
    let parent_address = [context[0], context[1], context[2] & u64::from(u32::MAX), 0];
    let target_address = [packet[17], packet[18], packet[19], 0];
    let delegate = c.dispatch == 0xf4;
    let scheme = match c.dispatch {
        0xf1 => "Call",
        0xf4 => "DelegateCall",
        0xfa => "StaticCall",
        _ => unreachable!(),
    };
    let expected_caller = if delegate {
        l.read(4, c.frame, 0x33)?[5..9].try_into().unwrap()
    } else {
        parent_address
    };
    let expected_value: [u64; 4] = if delegate {
        l.read(4, c.frame, 0x34)?[5..9].try_into().unwrap()
    } else {
        packet[24..28].try_into().unwrap()
    };
    let expected_storage = if delegate {
        parent_address
    } else {
        target_address
    };
    let expected_static = context[3] & (1u64 << 32) != 0 || c.dispatch == 0xfa;
    require(
        child["scheme"] == scheme
            && child["is_static"].as_bool() == Some(expected_static)
            && limbs(&child["caller"])? == expected_caller
            && limbs(&child["code_address"])? == target_address
            && limbs(&child["storage_address"])? == expected_storage
            && limbs(&child["value"])? == expected_value,
        "prepared CALL-family code/storage/caller/value/static differs from actual child",
    )?;
    let hash = child["calldata_blob"]["sha256"]
        .as_str()
        .ok_or_else(|| invalid("child input blob missing"))?;
    let bytes = hex(&resources["blobs"][hash])?;
    require(
        sha(&bytes) == hash
            && bytes.len() as u64 == packet[29]
            && num(&child["calldata_blob"]["bytes"])? == packet[29],
        "actual child calldata size/hash",
    )?;
    // The blob is a comparison target. Each byte on the source side comes
    // from a real generated RAM0 word, never from the host capture as advice.
    for (index, expected) in bytes.iter().enumerate() {
        let address = packet[28]
            .checked_add(index as u64)
            .ok_or_else(|| invalid("CALL input address overflow"))?;
        let key = (0, c.frame, address / 32);
        if !l.memory.contains_key(&key) {
            require(
                materialize_provider(program, names, p, l, key)?,
                "CALL input word lacks its actual bounded RAM declaration",
            )?;
        }
        let row = l.read(key.0, key.1, key.2)?;
        let offset = address % 32;
        let actual = (row[5 + (3 - offset / 8) as usize] >> (8 * (7 - offset % 8))) as u8;
        require(
            actual == *expected,
            "prepared CALL input differs from generated parent memory",
        )?;
    }
    require(
        num(&child["return_memory_length"])? == packet[31]
            && (packet[31] == 0 || num(&child["return_memory_offset"])? == packet[30]),
        "actual CALL return view differs",
    )?;
    let generation = (context[2] >> 32) | (context[3] << 32);
    let target = &packet[17..20];
    let expected_context = json!({"code_address":target_address,"storage_address":expected_storage,
        "caller":expected_caller,"apparent_value":expected_value,"static":expected_static});
    // No resolution is fabricated. These exact next-stage resource classes
    // need their existing account/catalogue/warmth/history producers first.
    Ok(
        json!({"phase":"call_prepared","packet":packet,"circuit_parent_frame":c.frame,
        "observed_parent_host_frame":parent_host,"scheme":scheme,
        "expected_child_context":expected_context,
        "observed_child_host_frame":child["host_frame_id"],"observed_origin":child["origin"],
        "observed_child_completion":completions[0],
        "memory_growth":grows,"certified_memory_growth_reply":growth_reply,
        "source_input_bytes_checked":bytes.len(),"calldata_sha256":hash,
        "observed_child_gas_unbound_until_entry":child["gas_in"],
        "next_component":"call_resolve_target","next_raw_input_words":74,
        "provider_gap":[
            {"kind":"account metadata KV16","owner":target,"scope":generation,"key":[2,0,0,0],
                "needs":"authenticated P0 account plus actual code catalogue handle/size"},
            {"kind":"account warmth KV14","owner":target,"scope":generation,"key":[0,0,0,0],
                "needs":"actual normalized-public warmth provider and generated current history"},
            {"kind":"code property RAM7","index":0,"needs":"owner from generated account metadata; actual scanner/hash/catalogue provider"},
            {"kind":"return descriptor RAM4","owner":c.frame,"index":257,"needs":"actual fresh-scratch declaration/current history"},
            {"kind":"journal head21","needs":"actual generated root journal frontier, then coupled resolver port"}],
        "current_balance_authority":"generated KV histories after actual root transfer; no host/P0 snapshot substitution",
        "child_launched":false}),
    )
}

// Retained six-step reference for independently checking the generic gatherer.
// All data words and timestamps below are read from actual generated resources.
// Literal zero is used only in reserved/inactive ABI inputs of these six bodies.
fn inputs(index: usize, c: &ExecutionControl, l: &Ledger) -> Result<Vec<u64>> {
    let mut a = vec![
        c.run,
        c.frame,
        c.code,
        c.clock,
        c.pc,
        u64::from(c.gas),
        u64::from(c.height),
        c.code_size,
    ];
    let rom = || l.read(5, c.code, c.pc / 32);
    match index {
        0 | 3 => {
            let code = rom()?;
            let old = l.stack(c, u64::from(c.height))?;
            a.extend(&code[5..9]);
            a.extend([0; 4]);
            a.extend(&old[5..9]);
            a.extend([
                code[4],
                0,
                old[4],
                0,
                u64::from(c.memory_words),
                c.dispatch - 0x60,
            ]);
        }
        1 => {
            let code = rom()?;
            let old = l.stack(c, u64::from(c.height))?;
            let origin = l.read(6, c.run, 0x32)?;
            a.extend(&code[5..9]);
            a.extend(&old[5..9]);
            a.extend(&origin[5..9]);
            a.extend([
                old[4],
                origin[4],
                code[4],
                0,
                u64::from(c.memory_words),
                c.dispatch,
            ]);
        }
        2 => {
            let code = rom()?;
            let top = l.stack(c, u64::from(c.height) - 1)?;
            let lower = l.stack(c, u64::from(c.height) - 2)?;
            a.extend(&code[5..9]);
            a.extend(&top[5..9]);
            a.extend(&lower[5..9]);
            a.extend([top[4], lower[4], code[4], 0, u64::from(c.memory_words)]);
        }
        4 => {
            let top = l.stack(c, u64::from(c.height) - 1)?;
            let lower = l.stack(c, u64::from(c.height) - 2)?;
            require(
                top[6..9] == [0; 3],
                "prefix destination is not a small generated word",
            )?;
            let bitmap = l.read(1, c.code, top[5] / 32)?;
            a.extend(&bitmap[5..9]);
            a.extend(&top[5..9]);
            a.extend(&lower[5..9]);
            a.extend([top[4], lower[4], bitmap[4], 0, u64::from(c.memory_words)]);
        }
        5 => {
            let code = rom()?;
            a.extend(&code[5..9]);
            a.extend([0; 4]);
            a.extend([0, code[4], 0, u64::from(c.memory_words), 0]);
        }
        _ => return Err(invalid("unsupported prefix position")),
    }
    Ok(a)
}
fn control_matches(c: &ExecutionControl, step: &Value) -> Result<()> {
    require(
        c.pc == num(&step["pc"])?
            .checked_add(1)
            .ok_or_else(|| invalid("host pc overflow"))?
            && c.dispatch == limbs(&step["opcode"])?[0]
            && u64::from(c.gas) == num(&step["gas_remaining_before"])?
            && u64::from(c.height) == num(&step["stack_height"])?
            && u64::from(c.memory_words) * 32 == num(&step["memory_bytes_before"])?,
        "generated control differs from actual immediate trace",
    )
}

fn execution_context(
    c: &ExecutionControl,
    l: &Ledger,
    step: &Value,
    p: &RootPrelude,
    data: Option<&Value>,
) -> Result<()> {
    let address = l.read(4, c.frame, 0x30)?;
    let caller = l.read(4, c.frame, 0x33)?;
    let value = l.read(4, c.frame, 0x34)?;
    let context = l.read(4, c.frame, 0x102)?;
    require(
        address[5..9] == limbs(&step["storage_address"])?
            && caller[5..9] == limbs(&step["caller"])?
            && value[5..9] == limbs(&step["call_value"])?
            && step["is_static"].as_bool() == Some(context[8] & (1u64 << 32) != 0),
        "host frame context differs from source-generated cold records",
    )?;
    if let Some(depth) = l.memory.get(&(4, c.frame, 0x104)) {
        require(
            depth[6..9] == [0; 3] && depth[5].checked_add(1) == Some(num(&step["depth"])?),
            "host depth differs from generated circuit depth plus root offset",
        )?;
    } else {
        // Root initialization leaves depth in the fresh-zero cold domain.
        // No unknown row is used as advice; a real declaration is generated
        // before the first CALL entry actually reads this field.
        require(
            c.frame == ExecutionControl::from_tuple(&p.control)?.frame && num(&step["depth"])? == 1,
            "nonroot frame has no generated depth record",
        )?;
    }
    if let Some(data) = data {
        let actor = step["code_address"]
            .as_str()
            .ok_or_else(|| invalid("host code address missing"))?;
        let digest = limbs(&data["accounts"][actor]["before"]["code_hash"])?;
        require(
            p.code_handles.get(&digest) == Some(&c.code)
                && num(
                    &data["codes"][data["accounts"][actor]["before"]["code_hash"]
                        .as_str()
                        .unwrap()]["length"],
                )? == c.code_size,
            "host code actor differs from generated catalogue identity",
        )?;
    } else {
        require(
            step["code_address"] == step["storage_address"] && c.code == p.code_handle,
            "nonroot code context requires authenticated inventory",
        )?;
    }
    Ok(())
}
fn execute_step(program: &Program, names: &[String], step: Value) -> Result<Frames> {
    let parsed: PlannedStep = serde_json::from_value(step)?;
    let frames = match parsed.operation {
        Operation::Kernel { component, inputs } => {
            let id = names
                .iter()
                .position(|n| n == &component)
                .ok_or_else(|| invalid("unknown recipe component"))?;
            program
                .run(id as u32, &inputs, |_, site, context, count| {
                    integers::witness_advice(site, context, count)
                })?
                .frames
        }
        Operation::Hash { job } => hash_slices::execute(program, names, job)?.frames,
        Operation::Exponentiation { job } => exponentiation::execute(program, names, job)?.frames,
        Operation::Copy { job } => copy::execute(program, names, job)?.frames,
        Operation::ScratchDeclarations { job } => {
            declarations::execute(program, names, &job)?.frames
        }
        Operation::RootAuxiliary { job } => root_auxiliary::execute(program, names, job)?.frames,
        Operation::RootPublic { job } => root_public::execute(program, names, job)?.frames,
        Operation::TrieAccounts { job } => trie_accounts::execute(program, names, job)?.frames,
    };
    validate::local_frames(&program.source, &frames)?;
    Ok(frames)
}

fn scratch_provider(prelude: &RootPrelude, namespace: u64, words: Vec<Value>) -> Result<Value> {
    require(
        matches!(namespace, 0 | 3 | 4),
        "only frame memory/stack/cold scratch is supported",
    )?;
    let c = ExecutionControl::from_tuple(&prelude.control)?;
    let demands: Vec<_> = prelude
        .balance
        .iter()
        .filter(|(r, n)| **n == 1 && r.len() == 6 && r[..4] == [5, namespace, c.run, c.frame])
        .collect();
    require(
        demands.len() == 1,
        "missing unique GENERATED frame scratch demand",
    )?;
    scratch_demand_step(demands[0].0, words)
}
fn scratch_demand_step(demand: &[u64], words: Vec<Value>) -> Result<Value> {
    require(
        demand.len() == 6 && demand[0] == 5 && matches!(demand[1], 0 | 3 | 4 | 21),
        "actual memory/stack/cold/log-metadata scratch demand schema",
    )?;
    let key = if demand[1] == 21 {
        format!("tx0:log-metadata-declarations:{}", demand[3])
    } else if demand[3] == tx0_root_prelude::FRAME {
        match demand[1] {
            0 => MEMORY_KEY.to_owned(),
            3 => STACK_KEY.to_owned(),
            4 => COLD_KEY.to_owned(),
            _ => unreachable!(),
        }
    } else {
        format!("tx0:frame-scratch:{}:{}", demand[1], demand[3])
    };
    Ok(
        json!({"replacement_key":key,"operation":{"kind":"scratch_declarations","job":{
        "run":demand[2],"namespace":demand[1],"owner":demand[3],"limit":demand[4],"final_clock":demand[5],"words":words}}}),
    )
}
fn materialize_provider(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    l: &mut Ledger,
    key: Key,
) -> Result<bool> {
    if l.memory.contains_key(&key) {
        return Ok(false);
    }
    if (8..=10).contains(&key.0) {
        return materialize_journal(program, names, p, l, key);
    }
    let c = ExecutionControl::from_tuple(&l.control)?;
    let step = if matches!(key.0, 0 | 3 | 4 | 21) {
        let Some(demand) = l.demands.get(&(key.0, key.1)) else {
            return Ok(false);
        };
        if demand[2] != c.run || key.2 >= demand[4] {
            return Ok(false);
        }
        let mut words: Vec<_> = l
            .memory
            .iter()
            .filter(|(k, _)| k.0 == key.0 && k.1 == key.1)
            .map(|(k, r)| json!({"index":k.2,"timestamp":r[4],"value":&r[5..9]}))
            .collect();
        words.push(json!({"index":key.2,"timestamp":0,"value":[0,0,0,0]}));
        scratch_demand_step(demand, words)?
    } else if key.0 == 2 {
        // Only normalized immutable input101 is authority for RAM2. No host
        // memory/trace byte or out-of-range zero record is admitted here.
        let public = rcs::programs::evm::admitted_message::normalize(&p.admission)?;
        let rows: Vec<_> = public
            .auxiliary
            .iter()
            .filter(|r| {
                r.len() == 9
                    && r[..2] == [101, 2]
                    && r[2] == c.run
                    && r[3] == key.1
                    && r[4] == key.2
            })
            .collect();
        if rows.len() != 1 {
            return Ok(false);
        }
        let mut args = rows[0][2..].to_vec();
        args.push(0);
        json!({"replacement_key":format!("tx0:input:{}:{}",key.1,key.2),"operation":{
            "kind":"kernel","component":"root_input_declare","inputs":args}})
    } else {
        return Ok(false);
    };
    let frames = execute_step(program, names, step.clone())?;
    let messages = validate::word_messages(&program.source, &frames)?;
    let emitted: Vec<_> = messages
        .sends
        .iter()
        .filter(|r| r.len() == 9 && r[..4] == [1, key.0, key.1, key.2])
        .collect();
    require(
        emitted.len() == 1 && emitted[0][4] == 0,
        "provider did not emit the exact initial row",
    )?;
    if matches!(key.0, 0 | 3 | 4 | 21) {
        require(
            emitted[0][5..9] == [0; 4],
            "scratch provider emitted nonzero initial data",
        )?;
    }
    l.memory.insert(key, emitted[0].clone());
    let replacement = step["replacement_key"].as_str().unwrap();
    if let Some(old) = p
        .steps
        .iter_mut()
        .find(|s| s["replacement_key"] == replacement)
    {
        *old = step;
    } else {
        p.steps.push(step);
    }
    Ok(true)
}

/// Rebuild exactly one grouped journal provider from current generated
/// histories. Final rows are deferred promises consumed by declarations; only
/// their actual zero initial outputs may seed missing execution-ledger rows.
fn refresh_journal(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    l: &mut Ledger,
    missing_index: Option<u64>,
) -> Result<Value> {
    let demand = &l.journal_demand;
    let mut endpoints: Vec<_> = l
        .memory
        .iter()
        .filter(|(key, _)| (8..=10).contains(&key.0))
        .map(|(_, row)| row.clone())
        .collect();
    if let Some(index) = missing_index {
        require(
            (8..=10).all(|namespace| !l.memory.contains_key(&(namespace, demand[1], index))),
            "journal triple is only partially present",
        )?;
        for namespace in 8..=10 {
            endpoints.push(vec![1, namespace, demand[1], index, 0, 0, 0, 0, 0]);
        }
    }
    let declaration = tx0_journal_declarations::execute(program, names, demand, &endpoints)?;
    for row in &declaration.initial_memory {
        seed_initial(l, row.clone())?;
    }
    p.steps.retain(|step| {
        !step["replacement_key"]
            .as_str()
            .is_some_and(|key| key.starts_with(JOURNAL_KEY))
    });
    let recipe_steps = declaration.steps.len();
    for (index, mut step) in declaration.steps.into_iter().enumerate() {
        require(
            step["replacement_key"].is_null(),
            "journal helper unexpectedly owns a replacement key",
        )?;
        step["replacement_key"] = json!(format!("{JOURNAL_KEY}{index}"));
        p.steps.push(step);
    }
    Ok(
        json!({"actual_demand":l.journal_demand,"new_index":missing_index,
        "initial_memory":declaration.initial_memory,"final_memory":declaration.final_memory,
        "recipe_steps":recipe_steps,"scope":"one owned provider group; final histories are promises, not current lookup authority"}),
    )
}

fn materialize_journal(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    l: &mut Ledger,
    key: Key,
) -> Result<bool> {
    let demand = &l.journal_demand;
    let head = l
        .owned
        .get(&21)
        .ok_or_else(|| invalid("journal provider has no actual owned head21"))?;
    require(
        demand.len() == 4 && demand[0] == 24 && head.len() == 4 && head[0] == 21,
        "journal demand/head schema",
    )?;
    if key.1 != demand[1] || key.1 != head[1] || key.2 != head[3] || key.2 >= demand[2] {
        return Ok(false);
    }
    let report = refresh_journal(program, names, p, l, Some(key.2))?;
    require(
        l.memory.contains_key(&key),
        "journal provider omitted requested initial cell",
    )?;
    l.audits
        .push(json!({"provider":"coupled journal declarations","report":report}));
    Ok(true)
}

/// Called only for concrete missing receive keys returned by the current
/// source gather attempt. A cold SSTORE can request a second active append at
/// head+1; the generic provider still admits only the current-head append.
fn materialize_requested_provider(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    l: &mut Ledger,
    key: Key,
    c: &ExecutionControl,
) -> Result<bool> {
    if !l.memory.contains_key(&key) && (8..=10).contains(&key.0) && c.dispatch == 0x55 {
        let head = l
            .owned
            .get(&21)
            .ok_or_else(|| invalid("source-requested SSTORE append has no actual head21"))?;
        let demand = &l.journal_demand;
        require(
            head.len() == 4
                && head[..2] == [21, c.run]
                && demand.len() == 4
                && demand[..2] == [24, c.run],
            "source-requested SSTORE append has a different run/head/demand",
        )?;
        if key.1 == c.run && Some(key.2) == head[3].checked_add(1) && key.2 < demand[2] {
            let report = refresh_journal(program, names, p, l, Some(key.2))?;
            require(
                l.memory.contains_key(&key),
                "second journal provider omitted its requested cell",
            )?;
            l.audits.push(
                json!({"provider":"source-requested SSTORE second journal append",
                "key":[key.0,key.1,key.2],"clock":c.clock,"report":report}),
            );
            return Ok(true);
        }
    }
    materialize_provider(program, names, p, l, key)
}
// Provider direction is final histories IN, authenticated initial histories
// OUT. Never pass these frames through Ledger::apply as execution updates.
fn seed_initial(l: &mut Ledger, row: Vec<u64>) -> Result<()> {
    match resource_key(&row)? {
        ResourceKey::Memory {
            namespace,
            owner,
            index,
        } => {
            if let Some(old) = l.memory.get(&(namespace, owner, index)) {
                require(
                    old[4] != 0 || old == &row,
                    "conflicting generated initial RAM rows",
                )?;
            } else {
                l.memory.insert((namespace, owner, index), row);
            }
        }
        key @ ResourceKey::Kv { .. } => {
            if let Some(old) = l.kv.get(&key) {
                require(
                    old[10] != 0 || old == &row,
                    "conflicting generated initial KV rows",
                )?;
            } else {
                l.kv.insert(key, row);
            }
        }
    }
    Ok(())
}
fn aux_job(
    admission: &rcs::programs::evm::admitted_message::AdmittedMessage,
    l: &Ledger,
    selected: Option<&Value>,
) -> Result<Value> {
    let mut state = BTreeMap::new();
    for row in l.kv.values().filter(|row| matches!(row[1], 12..=14)) {
        require(
            row[5] == admission.generation,
            "auxiliary current history generation differs",
        )?;
        state.insert(
            resource_key(row)?,
            json!({"namespace":row[1],"owner":&row[2..5],
            "key":&row[6..10],"timestamp":row[10],"value":&row[11..15]}),
        );
    }
    if let Some(data) = selected {
        // Selection asks the actual declaration coordinator to cover these
        // keys. Only normalized admission101 can authorize an initially-warm
        // bit; a selected cold key is a deferred final0/t0 preview promise.
        // No initial row is inserted here: validated producer outputs below
        // are the sole source of the execution ledger's initial histories.
        let public = rcs::programs::evm::admitted_message::normalize(admission)?;
        let public_warm: BTreeSet<_> = public
            .auxiliary
            .iter()
            .filter(|packet| packet[1] == 1)
            .map(|packet| ResourceKey::Kv {
                kind: packet[2],
                owner: packet[5..8].try_into().unwrap(),
                scope: admission.generation,
                key: packet[8..12].try_into().unwrap(),
            })
            .collect();
        let mut select = |kind, owner, key| {
            let resource = ResourceKey::Kv {
                kind,
                owner,
                scope: admission.generation,
                key,
            };
            let initially_warm = u64::from(public_warm.contains(&resource));
            state.entry(resource).or_insert_with(|| {
                json!({"namespace":kind,"owner":owner,
                "key":key,"timestamp":0,"value":[initially_warm,0,0,0]})
            });
        };
        let accounts = data["accounts"]
            .as_object()
            .ok_or_else(|| invalid("selected auxiliary account map missing"))?;
        let owner = |address: &str| -> Result<[u64; 3]> {
            let value = limbs(&json!(address))?;
            require(
                value[2] <= u64::from(u32::MAX) && value[3] == 0,
                "selected auxiliary account address exceeds160bits",
            )?;
            Ok(value[..3].try_into().unwrap())
        };
        for address in accounts.keys() {
            select(14, owner(address)?, [0; 4]);
        }
        for (address, slots) in data["storage"]
            .as_object()
            .ok_or_else(|| invalid("selected auxiliary storage map missing"))?
        {
            require(
                accounts.contains_key(address),
                "selected storage owner has no checked account",
            )?;
            let owner = owner(address)?;
            for (encoded, slot) in slots
                .as_object()
                .ok_or_else(|| invalid("selected auxiliary slot map malformed"))?
            {
                let key: [u64; 4] = serde_json::from_value(slot["key_limbs"].clone())?;
                require(
                    key == limbs(&json!(encoded))?,
                    "selected auxiliary slot key views differ",
                )?;
                select(13, owner, key);
            }
        }
    }
    let state: Vec<_> = state.into_values().collect();
    let input_timestamps = l
        .memory
        .values()
        .filter(|r| r[1] == 2 && r[2] == admission.input.owner)
        .map(|r| json!({"index":r[3],"timestamp":r[4]}))
        .collect::<Vec<_>>();
    let history_timestamps =
        l.kv.values()
            .filter(|r| matches!(r[1], 18 | 19))
            .map(|r| json!({"namespace":r[1],"index":&r[6..10],"timestamp":r[10]}))
            .collect::<Vec<_>>();
    let environment_timestamps = [
        0x32, 0x3a, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x48, 0x4a, 0x49,
    ]
    .into_iter()
    .map(|key| Ok(l.read(6, admission.run, key)?[4]))
    .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({"admission":admission,"state":state,"input_timestamps":input_timestamps,
        "history_timestamps":history_timestamps,"environment_timestamps":environment_timestamps}),
    )
}
fn install_initial_providers(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    l: &mut Ledger,
    data: &Value,
) -> Result<Value> {
    let (old_key, new_key) = match data["schema_version"].as_u64() {
        Some(1) => ("P0", "Q0"),
        Some(2) => ("prepared_message", "message_result"),
        _ => return Err(invalid("unsupported trie-provider input schema")),
    };
    let old_root = limbs(&data["roots"][old_key])?;
    let new_root = limbs(&data["roots"][new_key])?;
    let identity = |state: &Value| -> Result<(u64, u64)> {
        let digest = limbs(&state["code_hash"])?;
        if digest
            == [
                0x7bfad8045d85a470,
                0xe500b653ca82273b,
                0x927e7db2dcc703c0,
                0xc5d2460186f7233c,
            ]
        {
            return Ok((0, 0));
        }
        let handle = *p
            .code_handles
            .get(&digest)
            .ok_or_else(|| invalid("account code has no GENERATED catalogue identity"))?;
        let hash = state["code_hash"]
            .as_str()
            .ok_or_else(|| invalid("account code digest missing"))?;
        Ok((handle, num(&data["codes"][hash]["length"])?))
    };
    let mut accounts = vec![];
    for (address, account) in data["accounts"]
        .as_object()
        .ok_or_else(|| invalid("checked accounts missing"))?
    {
        let owner = limbs(&json!(address))?;
        let owner: [u64; 3] = owner[..3].try_into().unwrap();
        let before = &account["before"];
        let after = &account["after"];
        require(
            before["exists"] == true
                && after["exists"] == true
                && before["code_hash"] == after["code_hash"],
            "this actual fragment has no account creation/deletion/code replacement adapter",
        )?;
        let (handle, size) = identity(after)?;
        let initial = identity(before)?;
        let metadata = [num(&after["limb_views"]["nonce"])?, handle, size, 1];
        let mut fields = json!({});
        for (key, name, value) in [
            (0, "balance", after["limb_views"]["balance"].clone()),
            (1, "code_hash", after["limb_views"]["code_hash"].clone()),
            (2, "metadata", json!(metadata)),
        ] {
            let expected: Vec<u64> = serde_json::from_value(value.clone())?;
            let current = l.lookup(&ResourceKey::Kv {
                kind: 16,
                owner,
                scope: p.admission.generation,
                key: [key, 0, 0, 0],
            })?;
            let stamp = current
                .as_ref()
                .filter(|r| r[11..15] == expected)
                .map_or(0, |r| r[10]);
            // A zero here is a DEFERRED final-Q promise, never an initial row
            // lookup or current execution authority. Full closure must replace it.
            fields[name] = json!({"timestamp":stamp,"value":value});
        }
        let mut slots = vec![];
        if let Some(table) = data["storage"][address].as_object() {
            for slot in table.values() {
                require(
                    slot["initial_current"]["value_limbs"] == slot["original_value_limbs"],
                    "prepayment changed storage unexpectedly",
                )?;
                slots.push(json!({"slot":slot["key_limbs"],"current_value":slot["final_current"]["value_limbs"],
                    "original_value":slot["original_value_limbs"],"current_timestamp":0,"original_timestamp":0}));
            }
        }
        accounts.push(json!({"address":owner,"fields":fields,"initial_code":{"handle":initial.0,"size":initial.1},
            "lifecycle":[{"timestamp":0,"value":0},{"timestamp":0,"value":0},{"timestamp":0,"value":0},{"timestamp":0,"value":0}],"slots":slots}));
    }
    let nodes = data["nodes"]
        .as_object()
        .ok_or_else(|| invalid("checked node pool missing"))?
        .iter()
        .map(|(digest, node)| {
            Ok(json!({"digest":limbs(&json!(digest))?,"bytes":hex(&node["rlp"])?}))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut manifests = vec![];
    for (digest, handle) in &p.code_handles {
        let code = data["codes"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(hash, _)| limbs(&json!(hash)).ok() == Some(*digest))
            .ok_or_else(|| invalid("generated code identity absent from checked inventory"))?;
        let size = num(&code.1["length"])?;
        let row = l.read(7, *handle, size)?;
        require(
            row[5..9] == *digest,
            "generated manifest digest differs from checked account code",
        )?;
        manifests.push(json!({"handle":handle,"size":size,"timestamp":row[4],"digest":digest}));
    }
    let before = l
        .owned
        .get(&27)
        .ok_or_else(|| invalid("no generated allocator before trie provider"))?
        .clone();
    let job = json!({"run":p.admission.run,"scope_owner":[0,0,0],"generation":p.admission.generation,
        "next_owner":before[1],"old_root":old_root,"new_root":new_root,
        "nodes":nodes,"accounts":accounts,"manifests":manifests});
    let trie = trie_accounts::execute(program, names, serde_json::from_value(job.clone())?)?;
    trie.validate(program)?;
    require(
        trie.report.allocator_before == before,
        "trie provider did not consume actual owned allocator",
    )?;
    for row in trie
        .report
        .initial_account
        .iter()
        .chain(&trie.report.initial_lifecycle)
    {
        seed_initial(l, row.to_tuple())?;
    }
    for row in trie
        .report
        .initial_current
        .iter()
        .chain(&trie.report.initial_original)
    {
        seed_initial(l, row.to_tuple())?;
    }
    for (before, after) in trie
        .report
        .manifest_before
        .iter()
        .zip(&trie.report.manifest_after)
    {
        require(
            l.read(7, before.handle, before.size)? == before.to_tuple(),
            "trie manifest before is not the generated current row",
        )?;
        l.memory
            .insert((7, after.handle, after.size), after.to_tuple());
    }
    l.owned.insert(27, trie.report.allocator_after.clone());
    p.next_owner = trie.report.allocator_after[1];
    p.steps.push(json!({"replacement_key":"tx0:trie-provider","operation":{"kind":"trie_accounts","job":job}}));
    let mut args = vec![p.admission.run, p.admission.generation];
    args.extend(old_root);
    args.extend(new_root);
    args.extend(&trie.report.work[12..21]);
    let selector = json!({"replacement_key":null,"operation":{"kind":"kernel","component":"root_state_selected","inputs":args}});
    execute_step(program, names, selector.clone())?;
    p.steps.push(selector);
    let auxiliary = aux_job(&p.admission, l, Some(data))?;
    let aux = root_auxiliary::execute(program, names, serde_json::from_value(auxiliary.clone())?)?;
    aux.validate(program)?;
    for row in &aux.report.histories_before {
        seed_initial(l, row.clone())?;
    }
    // One authoritative public provider replaces the earlier standalone pieces.
    p.steps.retain(|s| {
        s["replacement_key"] != "tx0:environment"
            && !s["replacement_key"]
                .as_str()
                .is_some_and(|k| k.starts_with("tx0:input:"))
    });
    p.steps.push(json!({"replacement_key":"tx0:root-auxiliary","operation":{"kind":"root_auxiliary","job":auxiliary}}));
    Ok(
        json!({"scope":"validated PREVIEW reports used only to seed initial resources; retained recipe final timestamps are refreshed afterward; final-Q promises remain OPEN",
        "accounts":data["accounts"].as_object().unwrap().len(),"trie_report":trie.report,"auxiliary_report":aux.report}),
    )
}
fn kv_word(l: &Ledger, kind: u64, owner: [u64; 3], scope: u64, key: u64) -> Result<Vec<u64>> {
    l.lookup(&ResourceKey::Kv {
        kind,
        owner,
        scope,
        key: [key, 0, 0, 0],
    })?
    .ok_or_else(|| {
        invalid(format!(
            "missing actual generated KV{kind} owner{owner:?} scope{scope} key{key}"
        ))
    })
}
fn phase_kernel(
    program: &Program,
    names: &[String],
    name: &str,
    inputs: Vec<u64>,
) -> Result<(Value, Frames, validate::WordMessages)> {
    let step = json!({"replacement_key":null,"operation":{"kind":"kernel","component":name,"inputs":inputs}});
    let frames = execute_step(program, names, step.clone())?;
    let messages = validate::word_messages(&program.source, &frames)?;
    Ok((step, frames, messages))
}

/// Existing distinct-account transfer entries append exactly two records.
/// Authenticate their cleared triples under the actual root demand24; the
/// existing-recipient metadata append remains an exact inactive third pair.
fn transfer_journal_stamps(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    l: &mut Ledger,
    head: &[u64],
    clock: u64,
) -> Result<[u64; 2]> {
    require(
        head.len() == 4
            && head[0] == 21
            && head[1] == p.admission.run
            && l.owned
                .get(&21)
                .is_some_and(|current| current.as_slice() == head)
            && l.journal_demand.len() == 4
            && l.journal_demand[..2] == [24, head[1]],
        "transfer journal lacks its actual head/demand",
    )?;
    let mut stamps = [0; 2];
    for (offset, stamp) in stamps.iter_mut().enumerate() {
        let index = head[3]
            .checked_add(offset as u64)
            .ok_or_else(|| invalid("transfer journal index overflow"))?;
        require(
            index < l.journal_demand[2],
            "transfer exceeds journal declaration limit",
        )?;
        if !l.memory.contains_key(&(8, head[1], index)) {
            refresh_journal(program, names, p, l, Some(index))?;
        }
        *stamp = l.read(8, head[1], index)?[4];
        require(
            *stamp < clock,
            "transfer journal history is not earlier than entry",
        )?;
        for namespace in 8..=10 {
            let row = l.read(namespace, head[1], index)?;
            require(
                row[4] == *stamp && row[5..9] == [0; 4],
                "transfer needs coupled genuinely cleared journal triples",
            )?;
        }
    }
    Ok(stamps)
}

/// A no-opcode ordinary child is completed by the actual empty-transfer
/// kernel. It does not acquire a circuit frame, lease25, halt16 or copy job.
fn complete_empty_transfer(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    l: &mut Ledger,
    observed: &Value,
    parent_step: &Value,
    next_step: &Value,
    resolved: &[u64],
) -> Result<(Vec<Value>, Frames, Value)> {
    let parent = ExecutionControl::from_tuple(&l.control)?;
    let completed = &observed["observed_child_completion"];
    require(
        next_step["host_frame_id"] == parent_step["host_frame_id"]
            && completed["parent_host_frame_id"] == parent_step["host_frame_id"]
            && completed["host_frame_id"] == observed["observed_child_host_frame"]
            && completed["result"] == "Stop"
            && num(&completed["gas_out"])?
                == num(&observed["observed_child_gas_unbound_until_entry"])?
            && num(&completed["returndata_blob"]["bytes"])? == 0
            && completed["returndata_blob"]["sha256"] == sha(&[])
            && resolved[29] == 0
            && resolved[31] == 0,
        "empty transfer needs the actual no-opcode empty-input/output successful child observation",
    )?;
    let head = l
        .owned
        .get(&21)
        .ok_or_else(|| invalid("empty transfer lacks its actual journal head"))?
        .clone();
    let second = head[3]
        .checked_add(1)
        .ok_or_else(|| invalid("empty transfer journal index overflow"))?;
    for key in message_empty_transfer::required_resources(resolved, &head)? {
        if l.lookup(&key)?.is_some() {
            continue;
        }
        match key {
            ResourceKey::Memory {
                namespace,
                owner,
                index,
            } if (8..=10).contains(&namespace) => {
                // This entry appends exactly two records. Do not broaden the
                // generic one-append scratch path to authorize arbitrary tails.
                require(
                    owner == parent.run
                        && (index == head[3] || index == second)
                        && l.journal_demand.len() == 4
                        && l.journal_demand[..2] == [24, parent.run]
                        && index < l.journal_demand[2],
                    "empty transfer journal words exceed the actual demand/two-append domain",
                )?;
                refresh_journal(program, names, p, l, Some(index))?;
            }
            ResourceKey::Memory {
                namespace,
                owner,
                index,
            } => require(
                materialize_provider(program, names, p, l, (namespace, owner, index))?,
                "empty transfer lacks an actual bounded scratch provider",
            )?,
            ResourceKey::Kv { .. } => {
                return Err(invalid(
                    "empty transfer lacks a genuine current account provider",
                ));
            }
        }
    }
    let allocator = l.owned.get(&27).cloned();
    let leases = l.child_leases.clone();
    let fragment =
        message_empty_transfer::execute(program, names, resolved, &head, |key| l.lookup(key))?;
    for row in &fragment.initial_resources {
        require(
            l.lookup(&resource_key(row)?)?.as_ref() == Some(row),
            "empty entry substituted a current resource",
        )?;
    }
    let messages = validate::word_messages(&program.source, &fragment.frames)?;
    require(
        messages
            .receives
            .iter()
            .all(|row| !matches!(row.first(), Some(16 | 17 | 25 | 27)))
            && messages
                .sends
                .iter()
                .all(|row| !matches!(row.first(), Some(7 | 6 | 16 | 17 | 25 | 27))),
        "empty entry fabricated a child/lease/allocator/halt/copy phase",
    )?;
    l.apply(&messages, message_empty_transfer::COMPONENT, 2)?;
    require(
        l.control == fragment.control
            && l.owned.get(&21) == Some(&fragment.final_head)
            && l.owned.get(&27).cloned() == allocator
            && l.child_leases == leases,
        "empty entry changed a different owned continuation",
    )?;
    for row in &fragment.final_resources {
        require(
            l.lookup(&resource_key(row)?)?.as_ref() == Some(row),
            "empty entry resource result differs from the actual applied history",
        )?;
    }
    let after = ExecutionControl::from_tuple(&l.control)?;
    require(
        after.frame == parent.frame && after.code == parent.code,
        "empty entry resumed a different circuit parent",
    )?;
    control_matches(&after, next_step)?;
    l.check_stack(&after, &next_step["top17_stack"])?;
    Ok((
        fragment.steps,
        fragment.frames,
        json!({
        "phase":"empty_transfer_completed","parent_frame":parent.frame,
        "observed_child_host_frame":observed["observed_child_host_frame"],
        "observed_child_completion":completed,"actual_parent_control":l.control,
        "empty_transfer":fragment.report,"no_child_frame_lease_halt_or_copy":true}),
    ))
}

/// Execute the actual owned native30 and return through the existing child25
/// join in this same host CALL step. Candidate bytes are advice, not recovery
/// authority; the emitted typed public receipt must be checked independently.
fn complete_native_call(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    l: &mut Ledger,
    observed: &Value,
    parent_step: &Value,
    next_step: &Value,
    resources: &Value,
) -> Result<(Vec<Value>, Frames, Value)> {
    let parent = ExecutionControl::from_tuple(&l.control)?;
    let packet = l
        .pending
        .clone()
        .ok_or_else(|| invalid("native entry has no actual owned30"))?;
    let raw = native_control(&packet)?;
    let lease = l
        .child_leases
        .get(&raw[2])
        .ok_or_else(|| invalid("native entry has no retained actual child25"))?
        .clone();
    let completed = &observed["observed_child_completion"];
    require(
        lease == [25, raw[1], raw[2]]
            && raw[1] == parent.run
            && num(&observed["observed_child_gas_unbound_until_entry"])? == raw[7]
            && next_step["host_frame_id"] == parent_step["host_frame_id"]
            && completed["result"] == "Return"
            && completed["parent_host_frame_id"] == parent_step["host_frame_id"]
            && completed["host_frame_id"] == observed["observed_child_host_frame"],
        "native completion differs from actual parent/child routing, lease or entry gas",
    )?;
    let context = &observed["expected_child_context"];
    for (field, name) in [
        (0x30, "storage_address"),
        (0x33, "caller"),
        (0x34, "apparent_value"),
    ] {
        let expected: [u64; 4] = serde_json::from_value(context[name].clone())?;
        require(
            l.read(4, raw[2], field)?[5..9] == expected,
            "native child context differs from the actual entry cold records",
        )?;
    }
    require(
        context["static"].as_bool() == Some(l.read(4, raw[2], 0x102)?[8] & (1u64 << 32) != 0),
        "native child static context differs",
    )?;
    for key in message_native_fragment::required_resources(&packet, |key| l.lookup(key))? {
        if l.lookup(&key)?.is_none() {
            let ResourceKey::Memory {
                namespace,
                owner,
                index,
            } = key
            else {
                return Err(invalid("native preflight requested a non-RAM resource"));
            };
            require(
                materialize_provider(program, names, p, l, (namespace, owner, index))?,
                "native worker lacks an actual bounded RAM declaration",
            )?;
        }
    }
    let digest = completed["returndata_blob"]["sha256"]
        .as_str()
        .ok_or_else(|| invalid("native candidate output blob missing"))?;
    let output = hex(&resources["blobs"][digest])?;
    require(
        output.len() == 32
            && num(&completed["returndata_blob"]["bytes"])? == 32
            && sha(&output) == digest,
        "native candidate needs exact captured32-byte output advice",
    )?;
    let candidate = limbs(&resources["blobs"][digest])?;
    let native =
        message_native_fragment::execute(program, names, &packet, candidate, |key| l.lookup(key))?;
    for row in &native.initial_resources {
        require(
            l.lookup(&resource_key(row)?)?.as_ref() == Some(row),
            "native worker substituted a current resource",
        )?;
    }
    let worker_messages = validate::word_messages(&program.source, &native.frames)?;
    require(
        worker_messages
            .sends
            .iter()
            .filter(|row| **row == native.receipt.to_tuple())
            .count()
            == 1
            && native.receipt.input_bytes().len()
                == num(&observed["source_input_bytes_checked"])? as usize
            && sha(&native.receipt.input_bytes()) == observed["calldata_sha256"]
            && native.receipt.output_bytes().as_slice() == output.as_slice()
            && native.receipt.gas_out == num(&completed["gas_out"])?
            && unique(&worker_messages.sends, 16)? == native.halt,
        "actual native receipt/halt bytes or gas differ from bound source/observed result",
    )?;
    l.apply(
        &worker_messages,
        "native_ecrecover_success_aligned128_v1",
        16,
    )?;
    for row in &native.final_resources {
        require(
            l.lookup(&resource_key(row)?)?.as_ref() == Some(row),
            "native worker result differs from actual applied RAM history",
        )?;
    }
    for key in tx0_return_fragment::required_return_words(&native.halt, |key| {
        Ok(l.memory.get(&key).cloned())
    })? {
        if !l.memory.contains_key(&key) {
            require(
                materialize_provider(program, names, p, l, key)?,
                "native return lacks an actual owned resource declaration",
            )?;
        }
    }
    let returned = tx0_return_fragment::execute(program, names, &native.halt, &lease, |key| {
        Ok(l.memory.get(&key).cloned())
    })?;
    let return_messages = validate::word_messages(&program.source, &returned.frames)?;
    require(
        unique(&return_messages.receives, 25)? == lease
            && return_messages
                .sends
                .iter()
                .all(|row| row.first() != Some(&25)),
        "native return must consume the retained25 exactly once",
    )?;
    l.apply(&return_messages, "native child success return/copy", 2)?;
    require(
        l.child_leases.remove(&raw[2]) == Some(lease.clone()),
        "native return lost its actual child lease",
    )?;
    let after = ExecutionControl::from_tuple(&l.control)?;
    require(
        after.frame == parent.frame
            && after.code == parent.code
            && after.clock == num(&returned.report["copy"]["copy"]["completion"][3])?,
        "native return restored a different parent/actual copy clock",
    )?;
    control_matches(&after, next_step)?;
    l.check_stack(&after, &next_step["top17_stack"])?;
    let mut frames = native.frames;
    append(&mut frames, returned.frames)?;
    let combined = validate::word_messages(&program.source, &frames)?;
    let mut internal = BTreeMap::<Vec<u64>, i64>::new();
    for (rows, sign) in [(&combined.sends, 1), (&combined.receives, -1)] {
        for row in rows
            .iter()
            .filter(|row| matches!(row.first(), Some(16 | 17 | 7 | 6)))
        {
            *internal.entry(row.clone()).or_default() += sign;
        }
    }
    require(
        internal.values().all(|count| *count == 0),
        "native halt/return/copy service packets failed internal closure",
    )?;
    let mut steps = native.steps;
    steps.extend(returned.steps);
    Ok((
        steps,
        frames,
        json!({"phase":"native_return_completed",
        "observed_child_host_frame":observed["observed_child_host_frame"],
        "native_child":raw[2],"native_control":packet,"native":native.report,
        "native_receipt":native.receipt,"return":returned.report,"consumed_child_lease":lease,
        "actual_parent_control":l.control,"pending_native_checks":1,"native_crypto_checked":false}),
    ))
}

fn resolve_and_enter_call(
    program: &Program,
    names: &[String],
    p: &mut RootPrelude,
    l: &mut Ledger,
    observed: &Value,
    parent_step: &Value,
    next_step: &Value,
    resources: &Value,
) -> Result<(Vec<Value>, Frames, Value)> {
    let prepared = l
        .pending
        .clone()
        .ok_or_else(|| invalid("no actual owned CALL packet"))?;
    require(
        prepared.len() == 33
            && prepared[0] == 28
            && matches!(prepared[4], 0xf1 | 0xf4 | 0xfa)
            && (prepared[24..28] == [0; 4] || prepared[4] == 0xf1),
        "this scheduler phase handles actual successful CALL/DELEGATECALL/STATICCALL only",
    )?;
    let parent = ExecutionControl::from_tuple(&l.control)?;
    let owner: [u64; 3] = prepared[17..20].try_into().unwrap();
    let scope = (prepared[15] >> 32) | (prepared[16] << 32);
    require(
        scope == p.admission.generation,
        "CALL context generation changed",
    )?;
    let balance = kv_word(l, 16, owner, scope, 0)?;
    let metadata = kv_word(l, 16, owner, scope, 2)?;
    let warm = kv_word(l, 14, owner, scope, 0)?;
    require(
        warm[11] <= 1 && warm[12..15] == [0; 3] && metadata[14] == 1,
        "CALL-family phase requires genuine Boolean warmth and existing target metadata",
    )?;
    let empty = metadata[13] == 0;
    let has_value = prepared[24..28] != [0; 4];
    // Candidate routing only: the actual resolver must emit native1 below.
    let native_candidate = owner == [1, 0, 0] && empty && !has_value;
    if empty && !has_value && !native_candidate {
        return Ok((
            vec![],
            vec![vec![]; names.len()],
            json!({
            "phase":"unsupported_call_entry","prepared_packet":prepared,
            "target_metadata":metadata,"reason":"zero-value empty-code entry is not installed",
            "child_launched":false}),
        ));
    }
    let properties = if empty {
        require(
            metadata[12] == 0,
            "authenticated empty account has a noncanonical code handle",
        )?;
        // With the reviewed size-gated resolver, this port is an exact
        // inactive pair. This placeholder is NOT inserted into the ledger;
        // Ledger::apply must prove cancellation or reject the missing row.
        vec![1, 7, 0, 0, 0, 0, 0, 0, 0]
    } else {
        l.read(7, metadata[12], 0)?.to_vec()
    };
    require(
        properties[5..9] == [0; 4],
        "delegated-code resolver phase is not installed",
    )?;
    if !l.memory.contains_key(&(4, parent.frame, 0x101)) {
        require(
            materialize_provider(program, names, p, l, (4, parent.frame, 0x101))?,
            "no actual fresh return-descriptor provider",
        )?;
    }
    if !l.memory.contains_key(&(4, parent.frame, 0x3d)) {
        require(
            materialize_provider(program, names, p, l, (4, parent.frame, 0x3d))?,
            "no actual fresh return-size provider",
        )?;
    }
    let descriptor = l.read(4, parent.frame, 0x101)?.to_vec();
    let return_size = l.read(4, parent.frame, 0x3d)?.to_vec();
    let head = l
        .owned
        .get(&21)
        .ok_or_else(|| invalid("no generated journal frontier"))?
        .clone();
    require(
        head.len() == 4 && head[1] == parent.run,
        "actual journal head shape/run",
    )?;
    let journal_stamp = if warm[11] == 0 {
        let key = (8, parent.run, head[3]);
        if !l.memory.contains_key(&key) {
            require(
                materialize_provider(program, names, p, l, key)?,
                "cold account resolution lacks an actual journal declaration",
            )?;
        }
        let stamp = l.read(key.0, key.1, key.2)?[4];
        for namespace in 8..=10 {
            let row = l.read(namespace, parent.run, head[3])?;
            require(
                row[4] == stamp && row[5..9] == [0; 4] && stamp < prepared[3],
                "cold account resolution needs genuinely cleared coupled journal cells",
            )?;
        }
        stamp
    } else {
        0 // Inactive literal advice; all three unknown pairs must cancel.
    };
    let mut args = prepared[1..].to_vec();
    args.extend(&balance[11..15]);
    args.extend(&metadata[11..15]);
    args.extend(&properties[5..9]);
    args.extend([0; 12]);
    args.extend(&descriptor[5..9]);
    args.extend(&return_size[5..9]);
    // Cold access uses the actual declared triple; warm access leaves exact
    // inactive pairs. The resolver itself computes access price and undo data.
    args.extend([
        balance[10],
        metadata[10],
        properties[4],
        journal_stamp,
        warm[10],
        descriptor[4],
        return_size[4],
        warm[11],
        head[3],
        head[2],
    ]);
    require(args.len() == 74, "resolver raw ABI length")?;
    let (resolve_step, resolve_frames, resolve_messages) =
        phase_kernel(program, names, "call_resolve_target", args)?;
    l.apply(&resolve_messages, "call_resolve_target", 29)?;
    require(
        l.owned.get(&21)
            == Some(&vec![
                21,
                parent.run,
                prepared[3] + 1,
                head[3]
                    .checked_add(u64::from(warm[11] == 0))
                    .ok_or_else(|| invalid("cold account journal top overflow"))?,
            ])
            && kv_word(l, 14, owner, scope, 0)?[10..15] == [prepared[3], 1, 0, 0, 0],
        "resolver did not produce the actual warmed history and journal frontier",
    )?;
    let resolved = l.pending.clone().unwrap();
    require(
        resolved.len() == 43
            && resolved[0] == 29
            && resolved[32] == 0
            && resolved[35] == u64::from(native_candidate)
            && resolved[33] == metadata[12]
            && resolved[34] == metadata[13],
        "actual resolver did not select the authenticated ordinary/native code identity",
    )?;
    let native = resolved[35] == 1;
    if empty && !native {
        let (entry_steps, entry_frames, entry_report) = complete_empty_transfer(
            program,
            names,
            p,
            l,
            observed,
            parent_step,
            next_step,
            &resolved,
        )?;
        let mut frames = resolve_frames;
        append(&mut frames, entry_frames)?;
        let mut steps = vec![resolve_step];
        steps.extend(entry_steps);
        return Ok((steps, frames, entry_report));
    }
    if !l.memory.contains_key(&(4, parent.frame, 0x104)) {
        require(
            materialize_provider(program, names, p, l, (4, parent.frame, 0x104))?,
            "no actual fresh parent-depth provider",
        )?;
    }
    let depth = l.read(4, parent.frame, 0x104)?.to_vec();
    require(
        depth[6..9] == [0; 3],
        "parent circuit depth is not a scalar",
    )?;
    let context = &resolved[13..17];
    let context_owner = [context[0], context[1], context[2] & u64::from(u32::MAX)];
    let sender_balance = kv_word(l, 16, context_owner, scope, 0)?;
    let caller = l.read(4, parent.frame, 0x33)?.to_vec();
    let value = l.read(4, parent.frame, 0x34)?.to_vec();
    let allocator = l
        .owned
        .get(&27)
        .ok_or_else(|| invalid("no actual allocator for child"))?
        .clone();
    require(
        allocator.len() == 2 && allocator[1] < p.admission.input.owner,
        "child allocator aliases reserved input owner",
    )?;
    let child = allocator[1];
    let ram_demand = l
        .demands
        .get(&(0, parent.frame))
        .ok_or_else(|| invalid("no actual parent RAM declaration profile"))?
        .clone();
    let stack_demand = l
        .demands
        .get(&(3, parent.frame))
        .ok_or_else(|| invalid("no actual parent stack declaration profile"))?
        .clone();
    require(
        ram_demand[5] == stack_demand[5],
        "parent declaration clocks disagree",
    )?;
    let code = if native {
        // Native execution has no ROM view. This ABI advice is never seeded;
        // the entry's exact inactive pair must cancel in Ledger::apply.
        vec![1, 5, resolved[33], 0, 0, 0, 0, 0, 0]
    } else {
        l.read(5, resolved[33], 0)?.to_vec()
    };
    let head = l.owned.get(&21).unwrap().clone();
    let transfer = if has_value {
        require(
            prepared[4] == 0xf1 && context_owner != owner && resolved[42] == 1,
            "positive nonempty entry supports distinct existing CALL recipients only",
        )?;
        let target_balance = kv_word(l, 16, owner, scope, 0)?;
        let target_metadata = kv_word(l, 16, owner, scope, 2)?;
        require(
            target_metadata[11..15] == resolved[39..43],
            "transfer entry metadata differs from actual resolver packet",
        )?;
        let stamps = transfer_journal_stamps(program, names, p, l, &head, resolved[3])?;
        Some((target_balance, target_metadata, stamps))
    } else {
        None
    };
    let mut args = resolved[1..].to_vec();
    args.extend([depth[5], depth[4]]);
    args.extend(&sender_balance[11..15]);
    args.push(sender_balance[10]);
    args.extend(&caller[5..9]);
    args.push(caller[4]);
    args.extend(&value[5..9]);
    args.push(value[4]);
    args.extend([child, ram_demand[4], stack_demand[4], ram_demand[5]]);
    args.extend(&code[5..9]);
    args.extend([code[4], 0, head[3]]);
    args.extend([0; 49]);
    args.push(head[2]);
    if let Some((balance, metadata, stamps)) = &transfer {
        args[70..74].copy_from_slice(&balance[11..15]);
        args[74] = balance[10];
        args[75] = metadata[10];
        args[112..114].copy_from_slice(stamps);
    }
    let entry_name = if has_value {
        "helper_CALL_0xF1_entry_transfer"
    } else {
        "call_entry_plain"
    };
    require(args.len() == 120, "nonempty entry raw ABI length")?;
    let (entry_step, entry_frames, entry_messages) =
        phase_kernel(program, names, entry_name, args)?;
    require(
        unique(&entry_messages.receives, 29)? == resolved
            && unique(&entry_messages.receives, 27)? == allocator,
        "entry did not consume actual phase and fresh owner packets",
    )?;
    // The kernel itself owns these fresh declarations. Only its actual demand
    // packets may authorize initial child fields, before applying the writes.
    for demand in entry_messages
        .sends
        .iter()
        .filter(|r| r.len() == 6 && r[0] == 5 && matches!(r[1], 0 | 3 | 4))
    {
        require(
            demand[2] == parent.run
                && demand[3] == child
                && l.demands
                    .insert((demand[1], child), demand.clone())
                    .is_none(),
            "entry emitted a nonfresh or wrong-run declaration demand",
        )?;
    }
    for row in entry_messages
        .receives
        .iter()
        .filter(|r| r.len() == 9 && r[0] == 1 && r[1] == 4 && r[2] == child)
    {
        require(
            row[4..9] == [0; 5],
            "child cold input is not genuine fresh zero",
        )?;
        require(
            materialize_provider(program, names, p, l, (4, child, row[3]))?,
            "child initial field lacks actual emitted declaration authority",
        )?;
    }
    l.apply(&entry_messages, entry_name, if native { 30 } else { 2 })?;
    require(
        l.owned.get(&21)
            == Some(&vec![
                21,
                parent.run,
                resolved[3] + 1,
                head[3]
                    .checked_add(if has_value { 2 } else { 0 })
                    .ok_or_else(|| invalid("entry journal top overflow"))?,
            ]),
        "nonempty entry advanced a different journal frontier/top",
    )?;
    let lease = unique(&entry_messages.sends, 25)?;
    require(
        lease == [25, parent.run, child] && l.child_leases.insert(child, lease.clone()).is_none(),
        "entry emitted a repeated or different child lease",
    )?;
    if native {
        let (mut native_steps, native_frames, report) = complete_native_call(
            program,
            names,
            p,
            l,
            observed,
            parent_step,
            next_step,
            resources,
        )?;
        let mut frames = resolve_frames;
        append(&mut frames, entry_frames)?;
        append(&mut frames, native_frames)?;
        let mut steps = vec![resolve_step, entry_step];
        steps.append(&mut native_steps);
        return Ok((steps, frames, report));
    }
    let entered = ExecutionControl::from_tuple(&l.control)?;
    require(
        entered.frame == child
            && entered.code == resolved[33]
            && u64::from(entered.gas) == num(&observed["observed_child_gas_unbound_until_entry"])?
            && entered.height == 0
            && entered.memory_words == 0,
        "actual child entry differs from observed call",
    )?;
    control_matches(&entered, next_step)?;
    l.check_stack(&entered, &next_step["top17_stack"])?;
    let saved = l.read(4, child, 0x111)?;
    require(
        saved[5] == num(&parent_step["gas_remaining_after_opcode"])?
            && saved[6] == resolved[9]
            && saved[7] == resolved[11],
        "saved parent gas/memory/reserved-result height differs from actual continuation",
    )?;
    let mut frames = resolve_frames;
    append(&mut frames, entry_frames)?;
    Ok((
        vec![resolve_step, entry_step],
        frames,
        json!({"phase":"child_entered","parent_frame":parent.frame,
        "child_host_frame":next_step["host_frame_id"],"child_circuit_frame":child,"child_control":l.control,
        "resolved_packet":resolved,"saved_parent":saved,"child_lease":lease,"child_gas_bound":true,
        "entry_component":entry_name,"value_transfer":has_value,
        "source":"actual resolver/entry and emitted cold declarations; no host allocator/history authority"}),
    ))
}
/// Complete the checked final root frontier with original kernels only. Every
/// private completion boundary must already have its actual producer here.
fn finish_root(
    program: &Program,
    names: &[String],
    circuits: &[(usize, NamedCircuit)],
    p: &mut RootPrelude,
    l: &mut Ledger,
    boundaries: &Value,
    terminal: &Value,
    resources: &Value,
    transaction_index: usize,
    indexed: bool,
) -> Result<(Vec<Value>, Frames, Value)> {
    let c = ExecutionControl::from_tuple(&l.control)?;
    require(
        matches!(c.dispatch, 0 | 0xf3)
            && l.pending.is_none()
            && l.child_leases.is_empty()
            && terminal["host_frame_id"] == 0
            && matches!(
                (
                    terminal["opcode"].as_str(),
                    terminal["instruction_result"].as_str()
                ),
                (Some("0x00"), Some("Stop")) | (Some("0xf3"), Some("Return"))
            ),
        "root completion needs an actual mapped successful final STOP/RETURN control",
    )?;
    let mut selected = None;
    let mut diagnostics = vec![];
    for (_, circuit) in circuits
        .iter()
        .filter(|(_, circuit)| candidate(circuit, c.dispatch))
    {
        let gathered = match component_inputs::gather(circuit, &c, |key| l.lookup(key)) {
            Ok(GatherOutcome::Ready(gathered)) => gathered,
            Ok(GatherOutcome::Unresolved(unresolved)) => {
                diagnostics.push(json!({"name":circuit.name,"reasons":unresolved.reasons,
                    "unresolved_raw_bits":unresolved.raw_input_bits.len()}));
                continue;
            }
            Err(error) => {
                diagnostics.push(json!({"name":circuit.name,"gather_error":error.to_string()}));
                continue;
            }
        };
        let (step, frames, messages) =
            match phase_kernel(program, names, &circuit.name, gathered.inputs.clone()) {
                Ok(execution) => execution,
                Err(error) => {
                    diagnostics.push(json!({"name":circuit.name,"kernel_error":error.to_string()}));
                    continue;
                }
            };
        audit_gathered(&gathered, &messages)?;
        selected = Some((circuit, gathered, step, frames, messages));
        break;
    }
    let Some((circuit, gathered, terminal_step, mut frames, messages)) = selected else {
        return Err(invalid(format!(
            "actual root terminal inputs/conformation unresolved: {diagnostics:?}"
        )));
    };
    let halt = unique(&messages.sends, 16)?;
    require(
        halt.len() == 9
            && halt[..3] == [16, c.run, c.frame]
            && halt[4] == 0
            && halt[5] == num(&terminal["gas_remaining_after_opcode"])?
            && messages.sends.iter().all(|row| row.first() != Some(&2)),
        "actual successful root halt context/gas differs",
    )?;
    if c.dispatch == 0 {
        require(
            halt[3] == c.clock && halt[6..9] == [0; 3],
            "actual root STOP must emit its same-clock empty halt",
        )?;
    } else {
        require(
            Some(halt[3]) == c.clock.checked_add(1)
                && ((halt[8] == 0 && halt[6..8] == [0; 2]) || (halt[8] != 0 && halt[6] == c.frame)),
            "actual root RETURN must emit its next-clock canonical borrowed RAM view",
        )?;
    }
    l.apply(&messages, &circuit.name, 16)?;
    let completed: Vec<_> = resources["records"]
        .as_array()
        .ok_or_else(|| invalid("root terminal resource records missing"))?
        .iter()
        .filter(|record| record["event"] == "call_end" && record["host_frame_id"] == 0)
        .collect();
    require(
        completed.len() == 1,
        "root terminal has no unique captured completion",
    )?;
    let completed = completed[0];
    let digest = completed["returndata_blob"]["sha256"]
        .as_str()
        .ok_or_else(|| invalid("root terminal output digest missing"))?;
    let output = hex(&resources["blobs"][digest])?;
    require(
        completed["parent_host_frame_id"].is_null()
            && completed["origin"].is_null()
            && completed["result"] == terminal["instruction_result"]
            && num(&completed["gas_out"])? == halt[5]
            && num(&completed["returndata_blob"]["bytes"])? == halt[8]
            && output.len() as u64 == halt[8]
            && sha(&output) == digest,
        "actual root completion output/gas/context differs from source halt",
    )?;
    for (index, expected) in output.iter().enumerate() {
        let address = halt[7]
            .checked_add(index as u64)
            .ok_or_else(|| invalid("root output view address overflow"))?;
        let key = (0, halt[6], address / 32);
        if !l.memory.contains_key(&key) {
            require(
                materialize_provider(program, names, p, l, key)?,
                "root output word lacks an actual owned scratch provider",
            )?;
        }
        let row = l.read(key.0, key.1, key.2)?;
        let offset = address % 32;
        let actual = (row[5 + (3 - offset / 8) as usize] >> (8 * (7 - offset % 8))) as u8;
        require(
            actual == *expected,
            "root output differs from genuine generated RAM",
        )?;
    }
    if !l.memory.contains_key(&(4, c.frame, 0x103)) {
        require(
            materialize_provider(program, names, p, l, (4, c.frame, 0x103))?,
            "root refund lacks its actual owned cold declaration",
        )?;
    }
    let lease = l
        .owned
        .get(&72)
        .ok_or_else(|| invalid("no retained actual root lease72"))?
        .clone();
    let head = l
        .owned
        .get(&21)
        .ok_or_else(|| invalid("no actual final journal head21"))?
        .clone();
    let allocator = l
        .owned
        .get(&27)
        .ok_or_else(|| invalid("no actual surviving allocator27"))?
        .clone();
    let completion = tx0_root_completion::execute(
        program,
        names,
        &halt,
        &lease,
        &head,
        if indexed {
            message_claim::public_claims(boundaries, transaction_index)?
        } else {
            tx0_message_claim::public_claims(boundaries)?
        },
        |key| Ok(l.memory.get(&key).cloned()),
        |kind, owner, scope, key| {
            l.lookup(&ResourceKey::Kv {
                kind,
                owner,
                scope,
                key,
            })
        },
    )?;
    let mut initial = BTreeSet::new();
    for row in &completion.initial_boundary {
        require(
            initial.insert(row.clone()),
            "repeated root completion initial boundary",
        )?;
        match row.first() {
            Some(16) => require(
                l.pending.as_ref() == Some(row),
                "root completion substituted the actual halt",
            )?,
            Some(21 | 72) => require(
                l.owned.get(&row[0]) == Some(row),
                "root completion substituted an owned lease/head",
            )?,
            Some(1) => require(
                l.lookup(&resource_key(row)?)?.as_ref() == Some(row),
                "root completion substituted a current private resource",
            )?,
            _ => {
                return Err(invalid(
                    "unexpected private root completion initial boundary",
                ));
            }
        }
    }
    let mut before = BTreeMap::new();
    for row in &completion.initial_memory {
        let key = ram_key(row)?;
        require(
            l.memory.get(&key) == Some(row) && before.insert(key, row).is_none(),
            "root completion initial RAM differs or repeats",
        )?;
    }
    let mut after = BTreeMap::new();
    for row in &completion.final_memory {
        let key = ram_key(row)?;
        let old = before
            .get(&key)
            .ok_or_else(|| invalid("root completion added an unowned RAM endpoint"))?;
        require(
            row[4] > old[4] && row[5..9] == old[5..9] && after.insert(key, row.clone()).is_none(),
            "root completion changed readonly data or failed strict history advance",
        )?;
    }
    require(
        before.len() == after.len(),
        "root completion final RAM coverage differs",
    )?;
    require(
        completion.retired_owned.len() == 2 && completion.retired_kv.len() == 1,
        "root completion retirement domain differs",
    )?;
    let mut retired = BTreeSet::new();
    for row in &completion.retired_owned {
        require(
            matches!(row.first(), Some(21 | 72))
                && retired.insert(row[0])
                && l.owned.remove(&row[0]) == Some(row.clone()),
            "root completion did not retire the exact actual lease/head once",
        )?;
    }
    for row in &completion.retired_kv {
        require(
            row.len() == 15
                && row[0] == 1
                && row[1] == 17
                && l.kv.remove(&resource_key(row)?) == Some(row.clone()),
            "root completion did not retire the exact actual log count17 once",
        )?;
    }
    require(
        l.pending.take() == Some(halt.clone()) && l.owned.get(&27) == Some(&allocator),
        "root completion lost its halt or changed the surviving allocator",
    )?;
    l.memory.extend(after);
    let report = json!({"scope":"actual root completion; full retained MessageClaim validation follows",
        "stop_component":if c.dispatch == 0 {Some(&circuit.name)}else{None},
        "stop_inputs":if c.dispatch == 0 {Some(&gathered.inputs)}else{None},
        "terminal_component":circuit.name,"terminal_inputs":gathered.inputs,
        "terminal_opcode":terminal["opcode"],"terminal_result":terminal["instruction_result"],
        "output_sha256":digest,"output_bytes":output.len(),"actual_halt":halt,
        "completion":completion.report,"retired_owned":completion.retired_owned,"retired_kv":completion.retired_kv,
        "public_outputs":completion.public_outputs,"final_boundary":completion.final_boundary,
        "last_hot_context_is_diagnostic_only":true,"allocator_preserved":allocator});
    append(&mut frames, completion.frames)?;
    let mut steps = vec![terminal_step];
    steps.extend(completion.steps);
    Ok((steps, frames, report))
}

fn finalize_providers(steps: &mut [Value], l: &Ledger) -> Result<Vec<Value>> {
    let mut replacements = vec![];
    for step in steps {
        let key = step["replacement_key"].as_str().map(str::to_owned);
        let Some(key) = key else {
            continue;
        };
        let operation = step.get_mut("operation").unwrap();
        if key.starts_with("tx0:code-scan:") {
            let args = operation["inputs"]
                .as_array_mut()
                .ok_or_else(|| invalid("scanner input shape"))?;
            require(args.len() == 16, "scanner ABI length")?;
            let code = num(&args[3])?;
            let index = num(&args[5])?;
            args[12] = json!(l.read(5, code, index)?[4]);
            args[13] = json!(l.read(1, code, index)?[4]);
            if index == 0 {
                args[14] = json!(l.read(7, code, 0)?[4]);
            }
        } else if key.starts_with("tx0:code-tail:") {
            let args = operation["inputs"]
                .as_array_mut()
                .ok_or_else(|| invalid("tail input shape"))?;
            require(args.len() == 11, "tail ABI length")?;
            let code = num(&args[3])?;
            let code_size = num(&args[4])?;
            let q = code_size / 32;
            if code_size % 32 == 0 {
                args[9] = json!(l.read(5, code, q)?[4]);
            }
            args[10] = json!(l.read(5, code, q + 1)?[4]);
        } else if key.starts_with("tx0:code-manifest:") {
            let args = operation["inputs"]
                .as_array_mut()
                .ok_or_else(|| invalid("manifest input shape"))?;
            require(args.len() == 11, "manifest ABI length")?;
            let code = num(&args[2])?;
            let code_size = num(&args[3])?;
            args[10] = json!(l.read(7, code, code_size)?[4]);
        } else if key == "tx0:environment" {
            let args = operation["inputs"]
                .as_array_mut()
                .ok_or_else(|| invalid("environment input shape"))?;
            require(args.len() == 56, "environment ABI length")?;
            let c = ExecutionControl::from_tuple(&l.control)?;
            for (i, field) in [
                0x32, 0x3a, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x48, 0x4a, 0x49,
            ]
            .iter()
            .enumerate()
            {
                args[45 + i] = json!(l.read(6, c.run, *field)?[4]);
            }
        } else if key == STACK_KEY
            || key == COLD_KEY
            || key == MEMORY_KEY
            || key.starts_with("tx0:frame-scratch:")
            || key.starts_with("tx0:log-metadata-declarations:")
        {
            let namespace = num(&operation["job"]["namespace"])?;
            let owner = num(&operation["job"]["owner"])?;
            operation["job"]["words"] = json!(
                l.memory
                    .iter()
                    .filter(|(k, _)| k.0 == namespace && k.1 == owner)
                    .map(|(k, r)| json!({"index":k.2,"timestamp":r[4],"value":&r[5..9]}))
                    .collect::<Vec<_>>()
            );
        } else if key.starts_with("tx0:input:") {
            let a = operation["inputs"]
                .as_array_mut()
                .ok_or_else(|| invalid("input provider ABI"))?;
            require(a.len() == 8, "input provider ABI length")?;
            a[7] = json!(l.read(2, num(&a[1])?, num(&a[2])?)?[4]);
        } else if key.starts_with(JOURNAL_KEY) {
            // The complete coupled recipe was regenerated together before
            // this per-step finalizer. Never modify just one triple or anchor.
            require(
                operation["kind"] == "kernel"
                    && operation["component"]
                        .as_str()
                        .is_some_and(|name| name.starts_with("declare_journal_")),
                "journal provider replacement has an unexpected operation",
            )?;
        } else if key == "tx0:root-auxiliary" {
            let admission = serde_json::from_value(operation["job"]["admission"].clone())?;
            operation["job"] = aux_job(&admission, l, None)?;
        } else if key == "tx0:trie-provider" {
            let generation = num(&operation["job"]["generation"])?;
            for account in operation["job"]["accounts"]
                .as_array_mut()
                .ok_or_else(|| invalid("trie promise account shape"))?
            {
                let owner: [u64; 3] = serde_json::from_value(account["address"].clone())?;
                for (index, name) in [(0, "balance"), (1, "code_hash"), (2, "metadata")] {
                    let expected: Vec<u64> =
                        serde_json::from_value(account["fields"][name]["value"].clone())?;
                    let row = l.lookup(&ResourceKey::Kv {
                        kind: 16,
                        owner,
                        scope: generation,
                        key: [index, 0, 0, 0],
                    })?;
                    account["fields"][name]["timestamp"] = json!(
                        row.as_ref()
                            .filter(|r| r[11..15] == expected)
                            .map_or(0, |r| r[10])
                    );
                }
                for (index, endpoint) in account["lifecycle"]
                    .as_array_mut()
                    .ok_or_else(|| invalid("trie lifecycle promise shape"))?
                    .iter_mut()
                    .enumerate()
                {
                    let value = [num(&endpoint["value"])?, 0, 0, 0];
                    let row = l.lookup(&ResourceKey::Kv {
                        kind: 22,
                        owner,
                        scope: generation,
                        key: [index as u64, 0, 0, 0],
                    })?;
                    endpoint["timestamp"] = json!(
                        row.as_ref()
                            .filter(|r| r[11..15] == value)
                            .map_or(0, |r| r[10])
                    );
                }
                for slot in account["slots"]
                    .as_array_mut()
                    .ok_or_else(|| invalid("trie slot promise shape"))?
                {
                    let key: [u64; 4] = serde_json::from_value(slot["slot"].clone())?;
                    for (kind, value_field, time_field) in [
                        (11, "current_value", "current_timestamp"),
                        (15, "original_value", "original_timestamp"),
                    ] {
                        let value: Vec<u64> = serde_json::from_value(slot[value_field].clone())?;
                        let row = l.lookup(&ResourceKey::Kv {
                            kind,
                            owner,
                            scope: generation,
                            key,
                        })?;
                        slot[time_field] = json!(
                            row.as_ref()
                                .filter(|r| r[11..15] == value)
                                .map_or(0, |r| r[10])
                        );
                    }
                }
            }
        } else {
            return Err(invalid(format!("unreviewed provider replacement {key}")));
        }
        replacements.push(step.clone());
    }
    Ok(replacements)
}

/// Generate this exact real prefix. Trace values are checked against outputs;
/// they do not replace private RAM rows or become a MessageClaim boundary.
pub fn generate(
    program: &Program,
    names: &[String],
    circuits: &[(usize, NamedCircuit)],
    pure_callees: &BTreeMap<String, NamedCircuit>,
    bundle: &Value,
    facts: &Value,
    boundaries: &Value,
    host: &Value,
    resources: &Value,
    trie_data: Option<&Value>,
    transaction_index: usize,
    initial_next_owner: u64,
    indexed: bool,
) -> Result<(Frames, Vec<Value>, Value)> {
    require(
        indexed || (transaction_index == 0 && initial_next_owner == 1),
        "legacy mode is pinned to transaction0 and initial allocator1",
    )?;
    if indexed
        && host["trace"]["steps"]
            .as_array()
            .is_some_and(Vec::is_empty)
    {
        let transaction = &bundle["transactions"][transaction_index]["original_transaction"];
        require(
            num(&host["trace"]["steps_total"])? == 0
                && host["index"] == transaction_index
                && host["hash"] == transaction["hash"]
                && resources["transaction_index"] == transaction_index
                && resources["transaction_hash"] == transaction["hash"]
                && resources["bundle_sha256"] == tx0_root_prelude::BUNDLE_SHA
                && resources["complete"] == true
                && resources["error"].is_null()
                && facts["bundle_sha256"] == tx0_root_prelude::BUNDLE_SHA
                && facts["parent_state_root"] == bundle["parent_header"]["stateRoot"],
            "zero-trace indexed input identity/completeness",
        )?;
        let records = resources["records"]
            .as_array()
            .ok_or_else(|| invalid("zero-trace root resource records missing"))?;
        require(
            records.len() == 2
                && records[0]["event"] == "call_start"
                && records[1]["event"] == "call_end"
                && records.iter().all(|row| {
                    row["host_frame_id"] == 0 && row["parent_host_frame_id"].is_null()
                })
                && records[0]["scheme"] == "Call"
                && records[0]["is_static"] == false
                && records[0]["caller"] == transaction["from"]
                && records[0]["code_address"] == transaction["to"]
                && records[0]["storage_address"] == transaction["to"]
                && records[0]["value"] == transaction["value"],
            "zero-trace actual root context",
        )?;
        for descriptor in ["calldata_blob", "returndata_blob"] {
            let record = &records[usize::from(descriptor == "returndata_blob")];
            let digest = record[descriptor]["sha256"]
                .as_str()
                .ok_or_else(|| invalid("zero-trace root blob digest missing"))?;
            let bytes = hex(&resources["blobs"][digest])?;
            require(
                bytes.is_empty()
                    && sha(&bytes) == digest
                    && num(&record[descriptor]["bytes"])? == 0,
                "zero-trace actual root input/output bytes",
            )?;
        }
        let checked_data = trie_data
            .ok_or_else(|| invalid("zero-trace root needs checked indexed P/Q providers"))?;
        require(
            checked_data["candidate_message"]
                == boundaries["transactions"][transaction_index]["candidate_message"],
            "zero-trace selected candidate claim differs from independent phase",
        )?;
        let empty = message_empty_root::execute(
            program,
            names,
            boundaries,
            checked_data,
            transaction_index,
            &[27, initial_next_owner],
        )?;
        require(
            num(&records[0]["gas_in"])? == empty.witness.claim.admission.gas
                && num(&records[1]["gas_out"])? == empty.witness.claim.expected.summary.unused_gas
                && num(&records[1]["refund_counter_before_cap"])? == empty.witness.claim.expected.summary.refund_bits,
            "zero-trace source result differs from observed root gas/refund",
        )?;
        let steps: Vec<Value> = serde_json::from_value(empty.plan["steps"].clone())?;
        let counts: Vec<_> = empty.witness.frames.iter().map(Vec::len).collect();
        let mut report = json!({
            "scope":"CLOSED actual empty-root original-component admitted-message witness; no proof or full transaction-validity claim",
            "transaction_hash":transaction["hash"],"transaction_index":transaction_index,"indexed_mode":true,
            "source_components":names.len(),"initial_next_owner":empty.initial_allocator[1],
            "counts":counts,"visits":empty.validation.total_visits,
            "active_components":counts.iter().filter(|count|**count>0).count(),
            "body_visits":0,"trace_sequence_next":0,"completed_non_call_opcode_steps":0,
            "closed_message":true,"open_packets":[],"open_packet_rows":0,
            "message_claim":&empty.witness.claim,"message_validation":&empty.validation,
            "empty_root":empty.metadata});
        report.as_object_mut().unwrap().extend(json!({
            "root_phase_recipe_steps":steps.len(),"root_terminal_generated":true,"trie_witness_validated":true,
            "locally_valid":true,"private_endpoints_used_as_claim_authority":false,
            "proof_generated":false,"full_transaction_validity":false,"trie_authenticated":false,
            "native_receipts":[],"pending_native_checks":0,"native_crypto_checked":false,
            "initial_control":null,"final_control":null,"current_frontier":null,
            "compiled_pure_setup":{"status":"not_required","scope":"explicit source empty-root recipe; no opcode gather"}
        }).as_object().unwrap().clone());
        return Ok((empty.witness.frames, steps, report));
    }
    let reference_prefix = !indexed;
    // Names locate roots only; all purity/ABI evidence comes from this Program.
    let pure_roots = [
        "memory_grow",
        "memory_grow_one",
        "integer_divrem256_bucket_4",
        "integer_divrem256_bucket_3",
        "integer_divrem256_bucket_2",
        "integer_divrem256_bucket_1",
        "integer_mul256_low",
        "helper_MULMOD_0x09_integer_256",
    ]
    .into_iter()
    .map(|name| {
        names
            .iter()
            .position(|n| n == name)
            .map(|id| id as u32)
            .ok_or_else(|| invalid(format!("compiled-pure SETUP missing root {name}")))
    })
    .collect::<Result<Vec<_>>>()?;
    let compiled = component_inputs::CompiledPureDirectory::new(program, names, &pure_roots)
        .map_err(|e| {
            invalid(format!(
                "compiled-pure SETUP certification failed before execution: {e}"
            ))
        })?;
    // Exact borrowed immutable analysis only. Construction defers malformed
    // unused-candidate errors; each gather still creates fresh solver state,
    // resource bindings/cancellations and certified pure-reply caches.
    let gather_templates: BTreeMap<_, _> = circuits
        .iter()
        .map(|(id, circuit)| {
            (
                *id,
                component_inputs::GatherTemplate::new(circuit, pure_callees, &compiled),
            )
        })
        .collect();
    let mut images = vec![];
    if let Some(data) = trie_data {
        let schema = if indexed { 2 } else { 1 };
        require(
            data["schema_version"] == schema
                && data["transaction_index"] == transaction_index
                && data["bundle_sha256"] == tx0_root_prelude::BUNDLE_SHA
                && data["transaction_hash"]
                    == bundle["transactions"][transaction_index]["original_transaction"]["hash"]
                && data["roots"][if indexed { "prepared_message" } else { "P0" }]
                    == boundaries["transactions"][transaction_index]["prepared_root"]
                && data["roots"][if indexed { "message_result" } else { "Q0" }]
                    == boundaries["transactions"][transaction_index]["message_root"],
            "checked indexed trie/code input identity",
        )?;
        for (digest, code) in data["codes"]
            .as_object()
            .ok_or_else(|| invalid("actual code inventory missing"))?
        {
            let encoded = code["bytes"]
                .as_str()
                .ok_or_else(|| invalid("actual code bytes missing"))?;
            let image = tx0_root_prelude::CodeImage::from_hex(digest, encoded)?;
            require(
                image.bytes.len() as u64 == num(&code["length"])?,
                "actual code image length mismatch",
            )?;
            images.push(image);
        }
    }
    let mut p = if indexed {
        message_root_prelude::generate(
            program,
            names,
            bundle,
            facts,
            boundaries,
            trie_data.ok_or_else(|| invalid("indexed mode requires checked trie/code inputs"))?,
            transaction_index,
            initial_next_owner,
        )?
    } else if trie_data.is_some() {
        tx0_root_prelude::generate_with_code_images(
            program, names, bundle, facts, boundaries, &images,
        )?
    } else {
        tx0_root_prelude::generate(program, names, bundle, facts, boundaries)?
    };
    if let Some(data) = trie_data {
        require(
            data["candidate_message"]["admission"] == serde_json::to_value(&p.admission)?,
            "trie/code input admission differs from generated root admission",
        )?;
    }
    let transaction = &bundle["transactions"][transaction_index]["original_transaction"];
    require(
        host["index"] == transaction_index
            && host["hash"] == transaction["hash"]
            && resources["transaction_index"] == transaction_index
            && resources["transaction_hash"] == transaction["hash"]
            && resources["bundle_sha256"] == tx0_root_prelude::BUNDLE_SHA
            && resources["complete"] == true
            && resources["error"].is_null(),
        "trace/advice identity or completeness",
    )?;
    let calls = resources["records"]
        .as_array()
        .ok_or_else(|| invalid("resource records missing"))?;
    let starts: Vec<_> = calls
        .iter()
        .filter(|r| r["event"] == "call_start" && r["host_frame_id"] == 0)
        .collect();
    require(starts.len() == 1, "missing root host call record")?;
    let root = starts[0];
    require(
        root["parent_host_frame_id"].is_null()
            && root["scheme"] == "Call"
            && root["is_static"] == false
            && root["caller"] == transaction["from"]
            && root["code_address"] == transaction["to"]
            && root["storage_address"] == transaction["to"]
            && root["value"] == transaction["value"]
            && num(&root["gas_in"])? == p.admission.gas,
        "root call context join failed",
    )?;
    let blob_name = root["calldata_blob"]["sha256"]
        .as_str()
        .ok_or_else(|| invalid("root calldata blob missing"))?;
    let bytes = hex(&resources["blobs"][blob_name])?;
    require(
        sha(&bytes) == blob_name
            && bytes == p.admission.input.bytes
            && bytes.len() as u64 == num(&root["calldata_blob"]["bytes"])?,
        "root calldata bytes differ",
    )?;
    let trace = host["trace"]["steps"]
        .as_array()
        .ok_or_else(|| invalid("full actual step trace missing"))?;
    require(
        !trace.is_empty() && (!reference_prefix || trace.len() >= 7),
        "actual trace is incomplete",
    )?;
    for (i, (_, pc, opcode)) in PREFIX.iter().filter(|_| reference_prefix).enumerate() {
        let s = &trace[i];
        require(
            num(&s["sequence"])? == i as u64
                && num(&s["host_frame_id"])? == 0
                && num(&s["depth"])? == 1
                && num(&s["pc"])? == *pc
                && limbs(&s["opcode"])? == [*opcode, 0, 0, 0]
                && s["instruction_result"] == "Continue"
                && s["caller"] == transaction["from"]
                && s["code_address"] == transaction["to"]
                && s["storage_address"] == transaction["to"]
                && s["call_value"] == transaction["value"]
                && s["is_static"] == false,
            format!("actual tx0 prefix identity differs at step {i}"),
        )?;
    }
    let initial_control = p.control.clone();
    let provisional = if reference_prefix {
        Some(scratch_provider(
            &p,
            3,
            (0..2)
                .map(|index| json!({"index":index,"timestamp":0,"value":[0,0,0,0]}))
                .collect(),
        )?)
    } else {
        None
    };
    let declarations = if let Some(step) = &provisional {
        execute_step(program, names, step.clone())?
    } else {
        vec![vec![]; names.len()]
    };
    let provider_messages = validate::word_messages(&program.source, &declarations)?;
    let mut kv = BTreeMap::<ResourceKey, Vec<u64>>::new();
    let mut owned = BTreeMap::new();
    let mut demands = BTreeMap::new();
    let mut journal_demand = None;
    for (row, count) in p.balance.iter().filter(|(_, count)| **count > 0) {
        if row.len() == 15 && row[0] == 1 {
            require(*count == 1, "generated KV endpoint duplicated")?;
            let key = resource_key(row)?;
            if let Some(old) = kv.get(&key) {
                require(
                    resource_clock(old) != resource_clock(row) || old == row,
                    "generated KV histories disagree at one clock",
                )?;
                if resource_clock(old) > resource_clock(row) {
                    continue;
                }
            }
            kv.insert(key, row.clone());
        }
        if row.len() == 6 && row[0] == 5 && matches!(row[1], 0 | 3 | 4 | 21) {
            require(
                *count == 1 && demands.insert((row[1], row[3]), row.clone()).is_none(),
                "duplicate generated scratch demand",
            )?;
        }
        if matches!(row.first(), Some(21 | 27 | 72)) {
            require(
                *count == 1 && owned.insert(row[0], row.clone()).is_none(),
                "generated journal/allocator frontier is not unique",
            )?;
        }
        if row.first() == Some(&24) {
            require(
                *count == 1
                    && row.len() == 4
                    && row[1] == p.admission.run
                    && journal_demand.replace(row.clone()).is_none(),
                "root journal declaration demand is not unique",
            )?;
        }
    }
    let mut l = Ledger {
        memory: p.memory.clone(),
        kv,
        owned,
        demands,
        journal_demand: journal_demand
            .ok_or_else(|| invalid("no actual root journal declaration demand24"))?,
        child_leases: BTreeMap::new(),
        control: p.control.clone(),
        pending: None,
        audits: vec![],
    };
    for row in provider_messages
        .sends
        .iter()
        .filter(|r| r.len() == 9 && r[0] == 1)
    {
        let key = ram_key(row)?;
        require(
            key.0 == 3 && key.1 == tx0_root_prelude::FRAME && key.2 < 2 && row[4..9] == [0; 5],
            "unexpected initial stack provider output",
        )?;
        require(
            l.memory.insert(key, row.clone()).is_none(),
            "stack was already privately initialized",
        )?;
    }
    require(
        !reference_prefix
            || (l.memory.contains_key(&(3, tx0_root_prelude::FRAME, 0))
                && l.memory.contains_key(&(3, tx0_root_prelude::FRAME, 1))),
        "stack provider omitted a live slot",
    )?;
    append(&mut p.frames, declarations)?;
    if let Some(step) = provisional {
        p.steps.push(step);
    }
    let provider_reports = if let Some(data) = trie_data {
        Some(install_initial_providers(
            program, names, &mut p, &mut l, data,
        )?)
    } else {
        None
    };
    let mut body_frames = vec![vec![]; names.len()];
    let mut body_steps = vec![];
    let mut gather_audits = vec![];
    let mut materialized = vec![];
    let mut stopped = Value::Null;
    let mut child_entry = Value::Null;
    let mut child_entries = vec![];
    let mut empty_transfers = vec![];
    let mut native_completions = vec![];
    let mut native_receipts = Vec::<NativeReceiptV1>::new();
    let mut frame_map =
        BTreeMap::from([(0u64, ExecutionControl::from_tuple(&initial_control)?.frame)]);
    let mut immediate_count = 0usize;
    let mut call_phase_count = 0usize;
    let mut return_phase_count = 0usize;
    let mut root_phase_count = 0usize;
    let mut root_completion = None;
    let mut returned_frames = vec![];
    let mut index = 0;
    while index + 1 < trace.len() {
        let step = &trace[index];
        let host_frame = num(&step["host_frame_id"])?;
        let c = ExecutionControl::from_tuple(&l.control)?;
        let preparing_call = step["instruction_result"] == "CallOrCreate"
            && matches!(step["opcode"].as_str(), Some("0xf1" | "0xf4" | "0xfa"));
        let returning_child = host_frame != 0
            && matches!(
                (step["opcode"].as_str(), step["instruction_result"].as_str()),
                (Some("0xf3"), Some("Return")) | (Some("0x00"), Some("Stop"))
            )
            && l.child_leases.contains_key(&c.frame);
        if frame_map.get(&host_frame) != Some(&c.frame)
            || (step["instruction_result"] != "Continue" && !preparing_call && !returning_child)
        {
            stopped = json!({"sequence":index,"trace":step,"reason":"requires an actual unimplemented frame/terminal phase coordinator"});
            break;
        }
        require(
            num(&step["sequence"])? == index as u64,
            "host trace sequence gap",
        )?;
        control_matches(&c, step)?;
        l.check_stack(&c, &step["top17_stack"])?;
        execution_context(&c, &l, step, &p, trie_data)?;
        let selected = loop {
            let mut chosen = None;
            let mut diagnostics = vec![];
            let mut missing = BTreeSet::new();
            for (id, circuit) in circuits.iter().filter(|(id, circuit)| {
                candidate(circuit, c.dispatch)
                    && (!reference_prefix || index >= PREFIX.len() || *id == PREFIX[index].0)
            }) {
                let mut pure_advice = vec![];
                let proposal = if circuit.name == tx0_exp_power_two::COMPONENT {
                    tx0_exp_power_two::propose(&c, |key| l.lookup(key))?
                } else {
                    None
                };
                let proposal_used = proposal.is_some();
                let proposed_or_gathered = if let Some(inputs) = proposal {
                    Ok(GatherOutcome::Ready(inputs))
                } else {
                    gather_templates[id].gather_with_owned(
                        &c,
                        |key| l.lookup(key),
                        |flag| Ok(l.owned.get(&flag).cloned()),
                        |target, arguments| {
                            let name = names.get(target as usize).ok_or_else(|| {
                                invalid("certified pure callback ID outside program")
                            })?;
                            require(
                                compiled
                                    .entry(name)
                                    .is_some_and(|entry| entry.component == target),
                                "pure callback target lacks exact program certificate",
                            )?;
                            let execution = compiled.program().run(
                                target,
                                arguments,
                                |_, site, context, count| {
                                    integers::witness_advice(site, context, count)
                                },
                            )?;
                            validate::local_frames(&program.source, &execution.frames)?;
                            pure_advice
                                .push(json!({"component":target,"name":name,"arguments":arguments,
                            "outputs":execution.outputs,"recorded_as_extra_frames":false}));
                            // These are advice-only computations. The caller's
                            // actual execution emits its own nested helper frames.
                            Ok(execution.outputs)
                        },
                    )
                };
                let outcome = match proposed_or_gathered {
                    Ok(outcome) => outcome,
                    Err(error) => {
                        diagnostics.push(
                            json!({"id":id,"name":circuit.name,"gather_error":error.to_string()}),
                        );
                        continue;
                    }
                };
                let gathered = match outcome {
                    GatherOutcome::Ready(inputs) => inputs,
                    GatherOutcome::Unresolved(unresolved) => {
                        for blocked in &unresolved.blocked {
                            if let Some(ResourceKey::Memory {
                                namespace,
                                owner,
                                index,
                            }) = &blocked.key
                            {
                                missing.insert((*namespace, *owner, *index));
                            }
                        }
                        diagnostics.push(json!({"id":id,"name":circuit.name,"raw_input_bits":unresolved.raw_input_bits,
                            "blocked":unresolved.blocked.iter().map(|b|json!({"receive_index":b.receive_index,
                                "key":format!("{:?}",b.key),"reason":b.reason})).collect::<Vec<_>>(),
                            "canceled_pairs":unresolved.canceled_pairs.iter().map(|p|json!({"receive_index":p.receive_index,"send_index":p.send_index})).collect::<Vec<_>>(),
                            "owned_reads":unresolved.owned_reads.iter().map(|r|json!({"receive_index":r.receive_index,"flag":r.flag,"tuple":r.tuple})).collect::<Vec<_>>(),
                            "canonical_choices":unresolved.canonical_choices.iter().map(|c|json!({"bits":c.bits,"reason":c.reason})).collect::<Vec<_>>(),
                            "reasons":unresolved.reasons,"pure_callees":circuit.calls.iter().map(|call|&call.callee).collect::<Vec<_>>()}));
                        continue;
                    }
                };
                if reference_prefix && index < PREFIX.len() {
                    require(
                        gathered.inputs == inputs(index, &c, &l)?,
                        format!(
                            "generic inputs differ from the independently validated exact ABI at step {index}"
                        ),
                    )?;
                }
                let execution =
                    match program.run(*id as u32, &gathered.inputs, |_, site, context, count| {
                        integers::witness_advice(site, context, count)
                    }) {
                        Ok(execution) => execution,
                        Err(error) => {
                            diagnostics.push(
                            json!({"id":id,"name":circuit.name,"kernel_error":error.to_string()}),
                        );
                            continue;
                        }
                    };
                if let Err(error) = validate::local_frames(&program.source, &execution.frames) {
                    diagnostics.push(
                        json!({"id":id,"name":circuit.name,"local_guard_error":error.to_string()}),
                    );
                    continue;
                }
                let messages = validate::word_messages(&program.source, &execution.frames)?;
                audit_gathered(&gathered, &messages)?;
                chosen = Some((*id, gathered, execution.frames, pure_advice, proposal_used));
                break;
            }
            if chosen.is_some() {
                break chosen;
            }
            let mut added = false;
            for key in missing {
                if materialize_requested_provider(program, names, &mut p, &mut l, key, &c)? {
                    materialized.push(json!({"before_sequence":index,"key":[key.0,key.1,key.2]}));
                    added = true;
                    break;
                }
            }
            if added {
                continue;
            }
            stopped = json!({"sequence":index,"host_pc":step["pc"],"opcode":step["opcode"],
                "control":l.control,"reason":"no source candidate had complete owned inputs and valid local guards",
                "candidate_diagnostics":diagnostics});
            break None;
        };
        let Some((id, gathered, mut frames, pure_advice, proposal_used)) = selected else {
            break;
        };
        let name = &names[id];
        let messages = validate::word_messages(&program.source, &frames)?;
        if preparing_call {
            call_phase_count += 1;
            require(
                messages.sends.iter().all(|r| r.first() != Some(&2)),
                "CALL preparation fabricated a hot successor",
            )?;
            let packet = unique(&messages.sends, 28)?;
            let boundary = observed_call_boundary(
                program,
                names,
                &mut p,
                &packet,
                &c,
                index,
                step,
                resources,
                &mut l,
                &pure_advice,
            )
            .map_err(|error| {
                invalid(format!(
                    "CALL preparation observation at sequence {index}, pc {}: {error}",
                    step["pc"]
                ))
            })?;
            l.apply(&messages, name, 28)?;
            gather_audits.push(
                json!({"sequence":index,"component":id,"name":name,"phase":"prepare_only",
                "canceled_pairs":gathered.canceled_pairs.iter().map(|p|json!({"receive_index":p.receive_index,"send_index":p.send_index})).collect::<Vec<_>>(),
                "owned_reads":gathered.owned_reads.iter().map(|r|json!({"receive_index":r.receive_index,"flag":r.flag,"tuple":r.tuple})).collect::<Vec<_>>(),
                "canonical_choices":gathered.canonical_choices.iter().map(|c|json!({"bits":c.bits,"reason":c.reason})).collect::<Vec<_>>(),
                "pure_advice":pure_advice,"matched_reads":gathered.reads.iter().map(|r|
                    json!({"receive_index":r.receive_index,"tuple":r.tuple})).collect::<Vec<_>>()}),
            );
            body_steps.push(json!({"replacement_key":null,"operation":{"kind":"kernel","component":name,"inputs":gathered.inputs}}));
            append(&mut body_frames, frames)?;
            if trie_data.is_some() {
                let (phases, frames, entry) = resolve_and_enter_call(
                    program,
                    names,
                    &mut p,
                    &mut l,
                    &boundary,
                    step,
                    &trace[index + 1],
                    resources,
                )
                .map_err(|error| {
                    invalid(format!(
                        "CALL resolve/entry at sequence {index}, pc {}: {error}",
                        step["pc"]
                    ))
                })?;
                call_phase_count += phases.len();
                body_steps.extend(phases);
                append(&mut body_frames, frames)?;
                if entry["phase"] == "unsupported_call_entry" {
                    stopped = json!({"sequence":index,"host_pc":step["pc"],"opcode":step["opcode"],
                        "reason":"actual CALL preparation reached an unimplemented entry conformation",
                        "owned_phase":entry});
                    break;
                }
                if entry["phase"] == "empty_transfer_completed" {
                    require(
                        !frame_map.contains_key(&num(&boundary["observed_child_host_frame"])?),
                        "no-opcode child already had a circuit-frame mapping",
                    )?;
                    empty_transfers.push(entry);
                    index += 1;
                    continue;
                }
                if entry["phase"] == "native_return_completed" {
                    require(
                        !frame_map.contains_key(&num(&boundary["observed_child_host_frame"])?),
                        "no-opcode native child already had a circuit-frame mapping",
                    )?;
                    let receipt: NativeReceiptV1 =
                        serde_json::from_value(entry["native_receipt"].clone())?;
                    receipt.check_shape()?;
                    native_receipts.push(receipt);
                    native_completions.push(entry);
                    index += 1;
                    continue;
                }
                require(
                    entry["phase"] == "child_entered",
                    "unknown completed CALL phase",
                )?;
                child_entry = entry;
                child_entries.push(child_entry.clone());
                let host = num(&child_entry["child_host_frame"])?;
                let circuit = num(&child_entry["child_circuit_frame"])?;
                require(
                    frame_map.insert(host, circuit).is_none(),
                    "host child frame was already mapped",
                )?;
                index += 1;
                continue;
            } else {
                stopped = json!({"sequence":index,"host_pc":step["pc"],"opcode":step["opcode"],
                    "reason":"actual parent CALL prepared; resolver requires the recorded owned resource providers",
                    "owned_phase":boundary});
            }
            break;
        }
        if returning_child {
            require(
                messages.sends.iter().all(|r| r.first() != Some(&2)),
                "child terminal fabricated an immediate hot successor",
            )?;
            let halt = unique(&messages.sends, 16)?;
            require(
                halt.len() == 9
                    && halt[..3] == [16, c.run, c.frame]
                    && halt[4] == 0
                    && halt[5] == num(&step["gas_remaining_after_opcode"])?,
                "actual successful child halt differs from trace gas/context",
            )?;
            if step["instruction_result"] == "Stop" {
                require(
                    halt[3] == c.clock && halt[6..9] == [0; 3],
                    "actual STOP must emit its empty halt at the incoming hot clock",
                )?;
            }
            let lease = l
                .child_leases
                .get(&c.frame)
                .ok_or_else(|| invalid("child RETURN has no retained entry lease"))?
                .clone();
            for key in tx0_return_fragment::required_return_words(&halt, |key| {
                Ok(l.memory.get(&key).cloned())
            })? {
                if !l.memory.contains_key(&key) {
                    require(
                        materialize_provider(program, names, &mut p, &mut l, key)?,
                        "return join/copy lacks a genuine owned resource provider",
                    )?;
                }
            }
            // Host completion is a comparison target only. Returned bytes
            // come from the real generated child RAM view, never from advice.
            let completions: Vec<_> = calls
                .iter()
                .filter(|record| {
                    record["event"] == "call_end" && record["host_frame_id"] == host_frame
                })
                .collect();
            require(
                completions.len() == 1,
                "child terminal has no unique captured completion",
            )?;
            let completed = completions[0];
            let digest = completed["returndata_blob"]["sha256"]
                .as_str()
                .ok_or_else(|| invalid("captured child output blob missing"))?;
            let output = hex(&resources["blobs"][digest])?;
            require(
                completed["result"] == step["instruction_result"]
                    && num(&completed["gas_out"])? == halt[5]
                    && num(&completed["returndata_blob"]["bytes"])? == halt[8]
                    && output.len() as u64 == halt[8]
                    && sha(&output) == digest,
                "actual child terminal completion bytes/gas differ",
            )?;
            for (index, expected) in output.iter().enumerate() {
                let address = halt[7]
                    .checked_add(index as u64)
                    .ok_or_else(|| invalid("child output address overflow"))?;
                let row = l.read(0, halt[6], address / 32)?;
                let offset = address % 32;
                let actual = (row[5 + (3 - offset / 8) as usize] >> (8 * (7 - offset % 8))) as u8;
                require(
                    actual == *expected,
                    "child output differs from generated RAM",
                )?;
            }
            let fragment = tx0_return_fragment::execute(program, names, &halt, &lease, |key| {
                Ok(l.memory.get(&key).cloned())
            })?;
            return_phase_count += fragment.steps.len();
            append(&mut frames, fragment.frames)?;
            let combined = validate::word_messages(&program.source, &frames)?;
            let mut internal = BTreeMap::<Vec<u64>, i64>::new();
            for (rows, sign) in [(&combined.sends, 1), (&combined.receives, -1)] {
                for row in rows
                    .iter()
                    .filter(|row| matches!(row.first(), Some(16 | 17 | 7 | 6)))
                {
                    *internal.entry(row.clone()).or_default() += sign;
                }
            }
            require(
                internal.values().all(|count| *count == 0),
                "return halt/copy service packets did not cancel internally",
            )?;
            require(
                unique(&combined.receives, 25)? == lease
                    && combined.sends.iter().all(|row| row.first() != Some(&25)),
                "RETURN must consume the retained child lease once and emit none",
            )?;
            l.apply(&combined, name, 2)?;
            require(
                l.child_leases.remove(&c.frame) == Some(lease.clone()),
                "RETURN lost its exact retained entry lease",
            )?;
            let after = ExecutionControl::from_tuple(&l.control)?;
            let next_host = num(&trace[index + 1]["host_frame_id"])?;
            require(
                next_host != host_frame
                    && frame_map.get(&next_host) == Some(&after.frame)
                    && completed["parent_host_frame_id"] == next_host
                    && after.frame == num(&fragment.report["parent"])?
                    && after.clock == num(&fragment.report["copy"]["copy"]["completion"][3])?,
                "return resumed a different parent/frame/actual completion clock",
            )?;
            control_matches(&after, &trace[index + 1])?;
            l.check_stack(&after, &trace[index + 1]["top17_stack"])?;
            require(
                frame_map.remove(&host_frame) == Some(c.frame),
                "returned child frame mapping differs",
            )?;
            returned_frames.push(json!({"host_frame_id":host_frame,"circuit_frame":c.frame,
                "parent_host_frame_id":next_host,"parent_circuit_frame":after.frame,
                "terminal_opcode":step["opcode"],"terminal_result":step["instruction_result"],
                "halt":halt,"consumed_lease":lease,"restored_control":l.control}));
            gather_audits.push(json!({"sequence":index,"component":id,"name":name,
                "phase":"successful_child_return","return_fragment":fragment.report,
                "output_sha256":digest,"output_bytes":output.len(),"pure_advice":pure_advice,
                "matched_reads":gathered.reads.iter().map(|read|
                    json!({"receive_index":read.receive_index,"tuple":read.tuple})).collect::<Vec<_>>()}));
            body_steps.push(json!({"replacement_key":null,"operation":{
                "kind":"kernel","component":name,"inputs":gathered.inputs}}));
            body_steps.extend(fragment.steps);
            append(&mut body_frames, frames)?;
            immediate_count += 1;
            index += 1;
            continue;
        }
        let mut extra_steps = vec![];
        let mut hash_report = None;
        let mut copy_report = None;
        let mut exp_report = None;
        let has_hash_request = messages
            .sends
            .iter()
            .any(|r| matches!(r.first(), Some(32 | 35)));
        let has_copy_request = messages
            .sends
            .iter()
            .any(|r| matches!(r.first(), Some(17 | 7)));
        let has_exp_request = messages
            .sends
            .iter()
            .any(|row| matches!(row.first(), Some(103 | 104)));
        require(
            usize::from(has_hash_request)
                + usize::from(has_copy_request)
                + usize::from(has_exp_request)
                <= 1,
            "opcode emitted two independent service phases",
        )?;
        let expected_clock = if has_exp_request {
            let request = unique(&messages.sends, 103)?;
            let pending = unique(&messages.sends, 104)?;
            let fragment = message_exp_fragment::execute(program, names, &request, &pending)?;
            let clock = num(&fragment.report["resume_control"][3])?;
            extra_steps = fragment.steps;
            append(&mut frames, fragment.frames)?;
            let combined = validate::word_messages(&program.source, &frames)?;
            let mut internal = BTreeMap::<Vec<u64>, i64>::new();
            for (rows, sign) in [(&combined.sends, 1), (&combined.receives, -1)] {
                for row in rows
                    .iter()
                    .filter(|row| matches!(row.first(), Some(103 | 104 | 105 | 106)))
                {
                    *internal.entry(row.clone()).or_default() += sign;
                }
            }
            require(
                internal.values().all(|count| *count == 0),
                "EXP entry/job/result/saved packets failed internal closure",
            )?;
            exp_report = Some(fragment.report);
            clock
        } else if has_hash_request {
            let request = unique(&messages.sends, 32)?;
            let pending = unique(&messages.sends, 35)?;
            for key in tx0_hash_fragment::required_hash_words(&request)? {
                if !l.memory.contains_key(&key) {
                    require(
                        materialize_provider(program, names, &mut p, &mut l, key)?,
                        "hash source has no genuine demand/provider",
                    )?;
                }
            }
            let fragment = tx0_hash_fragment::execute(program, names, &request, &pending, |key| {
                Ok(l.memory.get(&key).cloned())
            })?;
            let clock = num(&fragment.report["hash"]["completion"][3])?
                .checked_add(1)
                .ok_or_else(|| invalid("hash resume clock overflow"))?;
            extra_steps = fragment.steps;
            append(&mut frames, fragment.frames)?;
            let combined = validate::word_messages(&program.source, &frames)?;
            let mut internal = BTreeMap::<Vec<u64>, i64>::new();
            for (rows, sign) in [(&combined.sends, 1), (&combined.receives, -1)] {
                for row in rows
                    .iter()
                    .filter(|r| matches!(r.first(), Some(32 | 34 | 35)))
                {
                    *internal.entry(row.clone()).or_default() += sign;
                }
            }
            require(
                internal.values().all(|n| *n == 0),
                "hash request/pending/completion did not cancel internally",
            )?;
            hash_report = Some(fragment.report);
            clock
        } else if has_copy_request {
            let request = unique(&messages.sends, 17)?;
            let pending = unique(&messages.sends, 7)?;
            // LOG allocates its snapshot through an actual source-emitted
            // demand. Neither the trace nor the copy engine grants fresh RAM.
            for demand in messages.sends.iter().filter(|r| r.first() == Some(&5)) {
                require(
                    demand.len() == 6
                        && demand[1] == 0
                        && demand[2] == c.run
                        && request.len() == 12
                        && demand[3] == request[7]
                        && l.demands
                            .insert((demand[1], demand[3]), demand.clone())
                            .is_none(),
                    "copy snapshot demand is malformed, repeated or unrelated to its actual target",
                )?;
            }
            for key in tx0_copy_fragment::required_copy_words(&request)? {
                if !l.memory.contains_key(&key) {
                    require(
                        materialize_provider(program, names, &mut p, &mut l, key)?,
                        "copy source/target has no genuine demand/provider",
                    )?;
                }
            }
            let fragment = tx0_copy_fragment::execute(program, names, &request, &pending, |key| {
                Ok(l.memory.get(&key).cloned())
            })?;
            let clock = num(&fragment.report["copy"]["completion"][3])?;
            extra_steps = fragment.steps;
            append(&mut frames, fragment.frames)?;
            let combined = validate::word_messages(&program.source, &frames)?;
            let mut internal = BTreeMap::<Vec<u64>, i64>::new();
            for (rows, sign) in [(&combined.sends, 1), (&combined.receives, -1)] {
                for row in rows
                    .iter()
                    .filter(|r| matches!(r.first(), Some(17 | 7 | 6)))
                {
                    *internal.entry(row.clone()).or_default() += sign;
                }
            }
            require(
                internal.values().all(|n| *n == 0),
                "copy request/pending/completion did not cancel internally",
            )?;
            copy_report = Some(fragment.report);
            clock
        } else {
            c.clock
                .checked_add(1)
                .ok_or_else(|| invalid("component clock overflow"))?
        };
        let messages = validate::word_messages(&program.source, &frames)?;
        if messages
            .sends
            .iter()
            .filter(|r| r.first() == Some(&2))
            .count()
            != 1
        {
            stopped = json!({"sequence":index,"host_pc":step["pc"],"opcode":step["opcode"],
                "reason":"ready source requires a terminal/helper completion coordinator","component":name});
            break;
        }
        l.apply(&messages, name, 2)?;
        let after = ExecutionControl::from_tuple(&l.control)?;
        require(
            after.clock == expected_clock
                && after.run == c.run
                && after.frame == c.frame
                && after.code == c.code
                && after.code_size == c.code_size
                && u64::from(after.gas) == num(&step["gas_remaining_after_opcode"])?
                && u64::from(after.height) == num(&step["stack_height_after_opcode"])?
                && u64::from(after.memory_words) * 32 == num(&step["memory_bytes_after_opcode"])?,
            "generated immediate result differs from actual trace",
        )?;
        control_matches(&after, &trace[index + 1])?;
        l.check_stack(&after, &step["top17_stack_after_opcode"])?;
        if reference_prefix && index + 1 == PREFIX.len() {
            require(
                after.dispatch == 0x36
                    && after.pc == 60
                    && after.gas == 126_795
                    && after.height == 0
                    && after.memory_words == 0,
                "validated six-step reference changed",
            )?;
        }
        gather_audits.push(json!({"sequence":index,"component":id,"name":name,
            "input_proposal":if proposal_used {Some("checked power_two EXP source advice")}else{None},
            "canceled_pairs":gathered.canceled_pairs.iter().map(|p|json!({"receive_index":p.receive_index,"send_index":p.send_index})).collect::<Vec<_>>(),
            "owned_reads":gathered.owned_reads.iter().map(|r|json!({"receive_index":r.receive_index,"flag":r.flag,"tuple":r.tuple})).collect::<Vec<_>>(),
            "canonical_choices":gathered.canonical_choices.iter().map(|c|json!({"bits":c.bits,"reason":c.reason})).collect::<Vec<_>>(),
            "exp_fragment":exp_report,"hash_fragment":hash_report,"copy_fragment":copy_report,"pure_advice":pure_advice,"canonical_zero_bits":gathered.canonical_zero_bits,"matched_reads":gathered.reads.iter().map(|r|
                json!({"receive_index":r.receive_index,"key":format!("{:?}",r.key),"tuple":r.tuple})).collect::<Vec<_>>()}));
        body_steps.push(json!({"replacement_key":null,"operation":{"kind":"kernel","component":name,"inputs":gathered.inputs}}));
        body_steps.extend(extra_steps);
        append(&mut body_frames, frames)?;
        immediate_count += 1;
        index += 1;
    }
    if stopped.is_null() && index < trace.len() {
        let terminal = &trace[index];
        let c = ExecutionControl::from_tuple(&l.control)?;
        require(
            index + 1 == trace.len()
                && terminal["host_frame_id"] == 0
                && matches!(
                    (
                        terminal["opcode"].as_str(),
                        terminal["instruction_result"].as_str()
                    ),
                    (Some("0x00"), Some("Stop")) | (Some("0xf3"), Some("Return"))
                )
                && frame_map.get(&0) == Some(&c.frame)
                && frame_map.len() == 1
                && l.child_leases.is_empty(),
            "final trace row is not the actual mapped successful root STOP/RETURN",
        )?;
        control_matches(&c, terminal)?;
        l.check_stack(&c, &terminal["top17_stack"])?;
        execution_context(&c, &l, terminal, &p, trie_data)?;
        let (steps, frames, report) = finish_root(
            program,
            names,
            circuits,
            &mut p,
            &mut l,
            boundaries,
            terminal,
            resources,
            transaction_index,
            indexed,
        )?;
        root_phase_count = steps.len() - 1; // The terminal is one actual opcode body.
        body_steps.extend(steps);
        append(&mut body_frames, frames)?;
        root_completion = Some(report);
        immediate_count += 1;
        index += 1;
    }
    require(
        !reference_prefix || index >= PREFIX.len(),
        "generic gatherer did not preserve all six validated entry steps",
    )?;
    if root_completion.is_some() {
        // An entered native frame can leave its stack entirely unused. Its
        // real declaration demand still needs the existing zero-cell anchor;
        // no initial/final RAM row is invented for that empty footprint.
        for (&(namespace, owner), demand) in &l.demands {
            let already_declared = p.steps.iter().any(|step| {
                step["operation"]["kind"] == "scratch_declarations"
                    && step["operation"]["job"]["namespace"] == namespace
                    && step["operation"]["job"]["owner"] == owner
            });
            if !already_declared
                && !l.memory.keys().any(|key| key.0 == namespace && key.1 == owner)
            {
                require(
                    demand.len() == 6
                        && demand[..4] == [5, namespace, p.admission.run, owner],
                    "unused scratch anchor requires its actual generated demand",
                )?;
                p.steps.push(scratch_demand_step(demand, vec![])?);
            }
        }
    }
    let body_count = body_steps.len();
    let journal_provider = if p.steps.iter().any(|step| {
        step["replacement_key"]
            .as_str()
            .is_some_and(|key| key.starts_with(JOURNAL_KEY))
    }) {
        Some(refresh_journal(program, names, &mut p, &mut l, None)?)
    } else {
        None
    };
    p.steps.extend(body_steps);
    let replacements = finalize_providers(&mut p.steps, &l)?;
    // Replay only the retained recipes; no private fragment boundary is passed
    // to message_plan::execute/MessageClaim or to any proof constructor.
    let mut frames = vec![vec![]; names.len()];
    let mut replayed_body = vec![vec![]; names.len()];
    let mut replacement_keys = BTreeSet::new();
    let body_start = p.steps.len() - body_count;
    for (index, step) in p.steps.iter().enumerate() {
        if let Some(key) = step["replacement_key"].as_str() {
            require(
                replacement_keys.insert(key.to_owned()),
                "duplicate retained replacement provider",
            )?;
        }
        let produced = execute_step(program, names, step.clone())?;
        if index >= body_start {
            append(&mut replayed_body, produced.clone())?;
        }
        append(&mut frames, produced)?;
    }
    require(
        replayed_body == body_frames,
        "provider replacement changed actual body frames",
    )?;
    validate::local_frames(&program.source, &frames)?;
    let packets = validate::word_messages(&program.source, &frames)?;
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    for (rows, sign) in [(&packets.sends, 1), (&packets.receives, -1)] {
        for row in rows {
            *balance.entry(row.clone()).or_default() += sign;
        }
    }
    if journal_provider.is_some() {
        require(
            balance.get(&l.journal_demand).copied().unwrap_or(0) == 0,
            "retained coupled journal provider did not consume the actual demand24 once",
        )?;
    }
    for returned in &returned_frames {
        let lease: Vec<u64> = serde_json::from_value(returned["consumed_lease"].clone())?;
        require(
            balance.get(&lease).copied().unwrap_or(0) == 0,
            "returned child lease did not close against its retained entry producer",
        )?;
    }
    // This raw balance is diagnostic. Only the typed claim below may supply
    // external boundary rows, and its complete padded check is mandatory.
    let raw_packet_balance: Vec<_> = balance
        .iter()
        .filter(|(_, n)| **n != 0)
        .map(|(tuple, n)| json!({"tuple":tuple,"sends_minus_receives":n}))
        .collect();
    let (message_claim, message_validation) = if root_completion.is_some() {
        let starting: Vec<_> = balance
            .iter()
            .filter(|(row, count)| row.first() == Some(&27) && **count < 0)
            .collect();
        require(
            starting.len() == 1
                && *starting[0].1 == -1
                && starting[0].0.as_slice() == [27, initial_next_owner],
            "replayed message does not consume the explicitly selected initial allocator27",
        )?;
        let surviving: Vec<_> = balance
            .iter()
            .filter(|(row, count)| row.first() == Some(&27) && **count > 0)
            .collect();
        require(
            surviving.len() == 1
                && *surviving[0].1 == 1
                && l.owned.get(&27) == Some(surviving[0].0),
            "replayed message has no unique actual surviving allocator27",
        )?;
        let claim = if indexed {
            message_claim::assemble(
                boundaries,
                transaction_index,
                p.admission,
                starting[0].0,
                surviving[0].0,
                native_receipts.clone(),
            )?
        } else {
            require(
                native_receipts.is_empty(),
                "native receipts require indexed typed-claim mode",
            )?;
            tx0_message_claim::assemble(boundaries, p.admission, surviving[0].0)?
        };
        let validation = message_witness::validate(program, names, &claim, &frames)?;
        (Some(claim), Some(validation))
    } else {
        (None, None)
    };
    let closed = message_validation.is_some();
    let open = if closed {
        vec![]
    } else {
        raw_packet_balance.clone()
    };
    let frontier = if closed {
        None
    } else {
        Some(l.pending.as_ref().unwrap_or(&l.control))
    };
    if let Some(frontier) = frontier {
        require(
            balance.get(frontier) == Some(&1),
            "current frontier is not an actual open generated sender",
        )?;
    }
    if closed || l.pending.is_some() {
        require(
            balance.get(&l.control).copied().unwrap_or(0) == 0,
            "retired hot control was not consumed exactly once",
        )?;
    }
    let frame_map = frame_map
        .into_iter()
        .map(|(host, circuit)| json!({"host_frame_id":host,"circuit_frame":circuit}))
        .collect::<Vec<_>>();
    let counts: Vec<_> = frames.iter().map(Vec::len).collect();
    let mut report = json!({"scope":if closed {"CLOSED actual original-component admitted-message witness; no proof or full transaction-validity claim"}
        else {"OPEN actual original-component entry fragment; no global message validation/proof"},
        "transaction_hash":transaction["hash"],"host_frame_to_circuit_frame":frame_map,"child_entry":child_entry,"child_entries":child_entries,
        "compiled_pure_setup":{"status":"passed","scope":"structural certificate over this exact Program before trace execution",
            "prepared_gather_templates":gather_templates.len(),"dynamic_solver_and_replies_cached":false},
        "compiled_pure_roots":pure_roots.iter().map(|id|{let entry=compiled.entry(&names[*id as usize]).unwrap();
            json!({"id":id,"name":names[*id as usize],"arguments":entry.arguments,"results":entry.results})}).collect::<Vec<_>>(),
        "code_handles":p.code_handles.iter().map(|(digest,handle)|json!({"digest":digest,"handle":handle})).collect::<Vec<_>>(),
        "source_components":names.len(),"body_visits":body_count,"six_explicit_abis_matched":reference_prefix,
        "returned_frames":returned_frames,"retained_child_leases":l.child_leases.values().collect::<Vec<_>>(),
        "return_phase_recipe_steps":return_phase_count});
    report["empty_transfers"] = json!(empty_transfers);
    report["native_completions"] = json!(native_completions);
    report["native_receipts"] = json!(native_receipts);
    report["pending_native_checks"] = json!(native_receipts.len());
    report["native_crypto_checked"] = json!(false);
    // Keep metadata construction below the json! macro recursion limit without
    // changing the report schema or any witness-generation operation.
    for fields in [
        json!({
        "stopped_before":stopped,"gather_audits":gather_audits,"materialized_providers":materialized,"initial_control":initial_control,
        "final_control":if !closed && l.pending.is_none(){Some(&l.control)}else{None},"last_hot_context":l.control,
        "trace_sequence_next":index,"completed_non_call_opcode_steps":immediate_count,
        "completed_immediate_steps":immediate_count,"completed_immediate_steps_note":"compatibility alias of completed_non_call_opcode_steps; includes completed hash/copy service-resume opcodes",
        "call_phase_recipe_steps":call_phase_count,"additional_phase_recipe_steps":body_count-immediate_count,"pending_phase":l.pending,"provider_reports":provider_reports,
        "journal_provider":journal_provider}),
        json!({
        "current_frontier":frontier,"kv":l.kv.values().collect::<Vec<_>>(),"owned_packets":l.owned.values().collect::<Vec<_>>(),"audits":l.audits,"memory":l.memory.values().collect::<Vec<_>>(),"provider_replacements":replacements,
        "counts":counts,"visits":counts.iter().sum::<usize>(),"active_components":counts.iter().filter(|n|**n>0).count(),
        "open_packets":open,"open_packet_rows":open.len(),"locally_valid":true,
        "closed_message":closed,"trie_authenticated":false,"full_transaction_validity":false,
        "private_endpoints_used_as_claim_authority":false,"body_frames_sha256":sha(&serde_json::to_vec(&body_frames)?)}),
        json!({"root_phase_recipe_steps":root_phase_count,"root_completion":root_completion,
            "transaction_index":transaction_index,"indexed_mode":indexed,"initial_next_owner":initial_next_owner,
            "root_terminal_generated":root_completion.is_some(),"trie_witness_validated":closed,
            "message_claim":message_claim,"message_validation":message_validation,
            "raw_packet_balance":raw_packet_balance,
            "proof_generated":false,"validation_kind":"actual source local constraints and complete typed public/permutation witness boundary"}),
    ] {
        let Value::Object(fields) = fields else {
            unreachable!()
        };
        report.as_object_mut().unwrap().extend(fields);
    }
    Ok((frames, p.steps, report))
}

fn load(path: &Path) -> std::result::Result<(Vec<u8>, Value), Box<dyn std::error::Error>> {
    let bytes = std::fs::read(path)?;
    let value = serde_json::from_slice(&bytes)?;
    Ok((bytes, value))
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let mut raw_args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let source_pin = if raw_args
        .first()
        .is_some_and(|arg| arg.to_str() == Some("--source-sha256"))
    {
        require(
            raw_args.len() >= 2,
            "--source-sha256 requires an explicit reviewed source hash",
        )?;
        let pin = raw_args[1]
            .to_str()
            .ok_or_else(|| invalid("source SHA must be ASCII"))?
            .to_owned();
        require(
            pin.len() == 64
                && pin
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "source SHA must be 64 lowercase hexadecimal digits",
        )?;
        raw_args.drain(..2);
        pin
    } else {
        SOURCE_SHA.to_owned()
    };
    let appended_worker = if raw_args
        .first()
        .is_some_and(|arg| arg.to_str() == Some("--appended-worker"))
    {
        require(
            raw_args.len() >= 3,
            "--appended-worker requires JSON_PATH SHA256",
        )?;
        let path = raw_args[1].clone();
        let pin = raw_args[2]
            .to_str()
            .ok_or_else(|| invalid("worker SHA must be ASCII"))?
            .to_owned();
        require(
            pin.len() == 64
                && pin
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "worker SHA must be64 lowercase hexadecimal digits",
        )?;
        raw_args.drain(..3);
        Some((path, pin))
    } else {
        None
    };
    let indexed = raw_args
        .first()
        .is_some_and(|arg| arg.to_str() == Some("--indexed"));
    let (transaction_index, initial_next_owner, args) = if indexed {
        require(
            raw_args.len() == 11,
            "usage: --indexed TRANSACTION_INDEX INITIAL_NEXT_OWNER SOURCE BUNDLE FACTS BOUNDARIES HOST RESOURCES FRESH_OUTPUT CHECKED_INPUTS",
        )?;
        let index = raw_args[1]
            .to_str()
            .ok_or_else(|| invalid("transaction index must be ASCII"))?
            .parse::<usize>()
            .map_err(|_| invalid("invalid transaction index"))?;
        let initial = raw_args[2]
            .to_str()
            .ok_or_else(|| invalid("initial allocator must be ASCII"))?
            .parse::<u64>()
            .map_err(|_| invalid("invalid initial allocator"))?;
        require(initial > 0, "initial allocator must be nonzero")?;
        (index, initial, raw_args[3..].to_vec())
    } else {
        (0, 1, raw_args)
    };
    require(
        matches!(args.len(), 7 | 8),
        "usage: tx0-entry-prefix SOURCE BUNDLE FACTS BOUNDARIES HOST_TX0 RESOURCES_TX0 FRESH_OUTPUT [CHECKED_TRIE_INPUTS]",
    )?;
    require(!args[6].exists(), "fresh fragment output required")?;
    let source = std::fs::read_to_string(&args[0])?;
    require(
        sha(source.as_bytes()) == source_pin,
        "explicit/default maintained source SHA mismatch",
    )?;
    let (bundle_bytes, bundle) = load(&args[1])?;
    require(
        transaction_index
            < bundle["transactions"]
                .as_array()
                .ok_or_else(|| invalid("bundle transactions missing"))?
                .len(),
        "selected transaction is outside the pinned block",
    )?;
    let (facts_bytes, facts) = load(&args[2])?;
    let (boundary_bytes, boundaries) = load(&args[3])?;
    let (host_bytes, host) = load(&args[4])?;
    let (resource_bytes, resources) = load(&args[5])?;
    let (trie_data, trie_input_sha256) = if args.len() == 8 {
        let (bytes, data) = load(&args[7])?;
        require(
            indexed || sha(&bytes) == TRIE_INPUTS_SHA,
            "checked legacy tx0 trie/code data SHA mismatch",
        )?;
        if indexed {
            for (name, bytes) in [
                ("bundle", &bundle_bytes),
                ("facts", &facts_bytes),
                ("phases", &boundary_bytes),
                ("trace", &host_bytes),
                ("resources", &resource_bytes),
            ] {
                require(
                    data["provenance"][name]["sha256"] == sha(bytes),
                    format!("indexed input provenance hash differs for {name}"),
                )?;
            }
        }
        (Some(data), Some(sha(&bytes)))
    } else {
        (None, None)
    };

    require(
        sha(&bundle_bytes) == tx0_root_prelude::BUNDLE_SHA
            && (indexed || sha(&host_bytes) == STEPS_SHA),
        "pinned actual input SHA mismatch",
    )?;
    // Retain exact original descriptors only for attempted opcode bodies and
    // verifiably pure callees. No helper metadata is inferred from host code.
    let mut circuits = vec![];
    let mut pure_callees = BTreeMap::new();
    for (id, circuit) in serde_json::from_str::<Vec<NamedCircuit>>(&source)?
        .into_iter()
        .enumerate()
    {
        if circuit.receives.is_empty() && circuit.sends.is_empty() {
            require(
                pure_callees.insert(circuit.name.clone(), circuit).is_none(),
                "duplicate raw pure callee",
            )?;
        } else if circuit.name.starts_with("opcode_") {
            circuits.push((id, circuit));
        }
    }
    let (program, names) = if let Some((path, pin)) = &appended_worker {
        let workers = std::fs::read_to_string(path)?;
        require(
            sha(workers.as_bytes()) == *pin,
            "appended worker JSON SHA mismatch",
        )?;
        let descriptors: Vec<NamedCircuit> = serde_json::from_str(&workers)?;
        require(
            descriptors.len() == 1
                && descriptors[0].name == rcs::programs::evm::ecrecover::SUCCESS_COMPONENT,
            "explicit worker file must contain the single reviewed ECRECOVER worker",
        )?;
        rcs::programs::evm::circuit::compile_with_appended_workers(&source, 0, &workers)?
    } else {
        rcs::programs::evm::circuit::compile(&source, 0)?
    };
    require(
        names.len() == 897 + usize::from(appended_worker.is_some())
            && (appended_worker.is_none()
                || names[897] == rcs::programs::evm::ecrecover::SUCCESS_COMPONENT),
        "maintained original component inventory changed",
    )?;
    let generated = generate(
        &program,
        &names,
        &circuits,
        &pure_callees,
        &bundle,
        &facts,
        &boundaries,
        &host,
        &resources,
        trie_data.as_ref(),
        transaction_index,
        initial_next_owner,
        indexed,
    );
    let (frames, steps, mut report) = match generated {
        Ok(value) => value,
        Err(error) => {
            std::fs::create_dir(&args[6])?;
            let setup = error.detail().starts_with("compiled-pure SETUP");
            std::fs::write(
                args[6].join("failure.json"),
                serde_json::to_vec_pretty(&json!({
                "phase":if setup {"compiled_pure_setup"}else{"generation"},"trace_not_started":setup,
                "error":error.to_string(),"actual_trace_frontier":Value::Null,"completed":false}))?,
            )?;
            return Err(error.into());
        }
    };
    std::fs::create_dir(&args[6])?;
    for (name, value) in [
        ("frames.json", serde_json::to_value(&frames)?),
        ("steps.json", serde_json::to_value(&steps)?),
    ] {
        std::fs::write(args[6].join(name), serde_json::to_vec(&value)?)?;
    }
    report["checked_trie_input_sha256"] = json!(trie_input_sha256);
    report["input_sha256"] = json!({"source":source_pin,"bundle":sha(&bundle_bytes),"facts":sha(&facts_bytes),
        "boundaries":sha(&boundary_bytes),"host_trace":sha(&host_bytes),"resources":sha(&resource_bytes)});
    report["appended_worker_sha256"] = json!(appended_worker.as_ref().map(|(_, pin)| pin));
    std::fs::write(
        args[6].join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    if report["closed_message"] == true {
        let claim: message_witness::MessageClaim =
            serde_json::from_value(report["message_claim"].clone())?;
        std::fs::write(
            args[6].join("message-plan.json"),
            serde_json::to_vec(&json!({"claim":&claim,"steps":&steps}))?,
        )?;
        let witness = message_witness::MessageWitness { claim, frames };
        serde_json::to_writer(
            std::fs::File::create(args[6].join("message-witness.json"))?,
            &witness,
        )?;
    }
    println!(
        "{}",
        json!({"complete_open_fragment":report["closed_message"]!=true,"closed_message":report["closed_message"],
            "body_visits":report["body_visits"],"visits":report["visits"],"output":args[6]})
    );
    Ok(())
}
