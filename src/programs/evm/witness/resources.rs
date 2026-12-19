//! Current generated RAM/KV histories and owned protocol frontiers.
//! This ledger is witness-generation bookkeeping, not proof authority. The
//! caller runs/checks actual component frames and validates complete closure.
//! Exact dormant pairs cancel before reads; no unknown key receives zero.
use super::inputs::GatheredInputs;
use crate::programs::evm::{control::ExecutionControl, validate};
use crate::{Error, ErrorPath, ErrorType, Result};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub type MemoryKey = (u64, u64, u64);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResourceKey {
    Memory {
        namespace: u64,
        owner: u64,
        index: u64,
    },
    Kv {
        kind: u64,
        owner: [u64; 3],
        scope: u64,
        key: [u64; 4],
    },
}

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, detail.into())
}
fn require(ok: bool, detail: impl Into<String>) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid(detail)) }
}

pub fn ram_key(row: &[u64]) -> Result<MemoryKey> {
    require(
        row.len() == 9 && row[0] == 1,
        "expected exact nine-word RAM record",
    )?;
    Ok((row[1], row[2], row[3]))
}
pub fn resource_key(row: &[u64]) -> Result<ResourceKey> {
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
pub fn resource_clock(row: &[u64]) -> u64 {
    row[if row.len() == 9 { 4 } else { 10 }]
}
// Complete service fragments may contain a chain of same-tag cursors. Only
// exact send/receive pairs cancel; select the positive residual on this side.
// The reverse selection and full message closure retain opposite-side checks.
pub(crate) fn frontier(selected: &[Vec<u64>], opposite: &[Vec<u64>], tag: u64) -> Result<Vec<u64>> {
    let mut counts = BTreeMap::<Vec<u64>, i64>::new();
    for (rows, sign) in [(selected, 1), (opposite, -1)] {
        for row in rows.iter().filter(|row| row.first() == Some(&tag)) {
            *counts.entry(row.clone()).or_default() += sign;
        }
    }
    let mut external = counts.into_iter().filter(|(_, count)| *count > 0);
    let (row, count) = external
        .next()
        .ok_or_else(|| invalid(format!("missing external generated tag {tag}")))?;
    require(
        count == 1 && external.next().is_none(),
        format!("nonunique external generated tag {tag}"),
    )?;
    Ok(row)
}

pub fn unique(rows: &[Vec<u64>], tag: u64) -> Result<Vec<u64>> {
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
pub fn native_control(packet: &[u64]) -> Result<[u64; 11]> {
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
pub struct Ledger {
    pub(crate) memory: BTreeMap<MemoryKey, Vec<u64>>,
    pub(crate) kv: BTreeMap<ResourceKey, Vec<u64>>,
    /// These are actual generated journal21/allocator27 packets, not counters.
    pub(crate) owned: BTreeMap<u64, Vec<u64>>,
    pub(crate) demands: BTreeMap<(u64, u64), Vec<u64>>,
    /// The actual root-issued demand24, consumed once by a grouped provider.
    pub(crate) journal_demand: Vec<u64>,
    /// Exact child25 packets emitted by completed entries, not host frame IDs.
    pub(crate) child_leases: BTreeMap<u64, Vec<u64>>,
    pub(crate) control: Vec<u64>,
    /// An actual owned phase packet replaces consumed hot control during CALL.
    pub(crate) pending: Option<Vec<u64>>,
    pub(crate) audits: Vec<Value>,
}
impl Ledger {
    /// Move actual generated histories/frontiers into a fresh message ledger.
    /// No missing RAM/KV word is materialized, and no owner/clock is inferred.
    /// The caller still checks producer provenance and complete message closure.
    pub fn new(
        memory: BTreeMap<MemoryKey, Vec<u64>>,
        kv: BTreeMap<ResourceKey, Vec<u64>>,
        owned: BTreeMap<u64, Vec<u64>>,
        demands: BTreeMap<(u64, u64), Vec<u64>>,
        journal_demand: Vec<u64>,
        control: Vec<u64>,
    ) -> Self {
        Self {
            memory,
            kv,
            owned,
            demands,
            journal_demand,
            child_leases: BTreeMap::new(),
            control,
            pending: None,
            audits: vec![],
        }
    }

    pub fn lookup(&self, key: &ResourceKey) -> Result<Option<Vec<u64>>> {
        Ok(match key {
            ResourceKey::Memory {
                namespace,
                owner,
                index,
            } => self.memory.get(&(*namespace, *owner, *index)).cloned(),
            ResourceKey::Kv { .. } => self.kv.get(key).cloned(),
        })
    }
    pub fn read(&self, ns: u64, owner: u64, index: u64) -> Result<&[u64]> {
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
    pub fn stack(&self, c: &ExecutionControl, index: u64) -> Result<&[u64]> {
        self.read(3, c.frame, index)
    }
    pub fn check_stack(&self, c: &ExecutionControl, top: &[[u64; 4]]) -> Result<()> {
        require(
            top.len() == usize::from(c.height).min(17),
            "top17 live height mismatch",
        )?;
        for (i, value) in top.iter().enumerate() {
            let row = self.stack(c, u64::from(c.height) - 1 - i as u64)?;
            require(
                row[5..9] == *value,
                format!("generated live stack differs at top offset {i}"),
            )?;
        }
        Ok(())
    }
    // Exact cancellation removes dormant resource ports before enforcing one
    // current history per actual read. No unknown key receives a zero default.
    pub fn apply(
        &mut self,
        messages: &validate::WordMessages,
        label: &str,
        next_tag: u64,
    ) -> Result<()> {
        let incoming = self.pending.as_ref().unwrap_or(&self.control);
        let received = frontier(&messages.receives, &messages.sends, incoming[0])?;
        require(
            if incoming[0] == 30 {
                native_control(&received)? == native_control(incoming)?
            } else {
                received == *incoming
            },
            "kernel consumes a different owned control/phase record",
        )?;
        let outgoing = frontier(&messages.sends, &messages.receives, next_tag)?;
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
        if incoming.len() != outputs.len() {
            let without_output: Vec<_> = incoming
                .iter()
                .filter(|(key, _)| !outputs.contains_key(*key))
                .map(|(key, row)| (key, resource_clock(row)))
                .collect();
            let without_input: Vec<_> = outputs
                .iter()
                .filter(|(key, _)| !incoming.contains_key(*key))
                .map(|(key, row)| (key, resource_clock(row)))
                .collect();
            return Err(invalid(format!(
                "unpaired generated RAM history in {label}; control={:?}; incoming_without_output={without_output:?}; output_without_input={without_input:?}",
                self.pending.as_ref().unwrap_or(&self.control),
            )));
        }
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

pub fn audit_gathered(gathered: &GatheredInputs, messages: &validate::WordMessages) -> Result<()> {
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

// Provider direction is final histories IN, authenticated initial histories
// OUT. Never pass these frames through Ledger::apply as execution updates.
pub fn seed_initial(l: &mut Ledger, row: Vec<u64>) -> Result<()> {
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
