//! Paired committed-storage traversal using the concrete PermCS components.
//! Host inspection chooses a route and cache-closing advice. Actual parser,
//! codec, native hash and resource frames plus one complete permutation
//! boundary validate it; no host value is an authentication oracle.
use super::trie_traversal::{self, ChildWork, Engine, Terminal, order, packet, prepare_key};
use crate::dsl::Program;
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageNodePreimage {
    pub digest: [u64; 4],
    pub bytes: Vec<u8>,
}

/// Read-only node advice. Implementations need not be trusted: every opened
/// hash node is still checked by the actual parser/hash component execution.
/// The borrowed interface avoids copying unused nodes into traversal jobs.
pub trait NodePreimageSource {
    fn get(&self, digest: &[u64; 4]) -> Option<&[u8]>;
}
impl NodePreimageSource for BTreeMap<[u64; 4], Vec<u8>> {
    fn get(&self, digest: &[u64; 4]) -> Option<&[u8]> {
        BTreeMap::get(self, digest).map(Vec::as_slice)
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StorageSlotEndpoint {
    pub slot: [u64; 4],
    pub current_value: [u64; 4],
    pub original_value: [u64; 4],
    pub current_timestamp: u64,
    pub original_timestamp: u64,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageMode {
    #[default]
    Commit,
    /// Requires an externally owned role2 capability from account removal.
    Discard,
}
impl StorageMode {
    fn role(self) -> u64 {
        if matches!(self, Self::Discard) { 2 } else { 0 }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageTraversalJob {
    #[serde(default)]
    pub mode: StorageMode,
    pub run: u64,
    pub owner: [u64; 3],
    pub generation: u64,
    pub next_owner: u64,
    pub old_root: [u64; 4],
    pub new_root: [u64; 4],
    pub nodes: Vec<StorageNodePreimage>,
    pub slots: Vec<StorageSlotEndpoint>,
}

#[derive(Clone, Serialize)]
pub struct StorageRecord {
    pub namespace: u64,
    pub owner: [u64; 3],
    pub generation: u64,
    pub slot: [u64; 4],
    pub timestamp: u64,
    pub value: [u64; 4],
}
impl StorageRecord {
    pub fn to_tuple(&self) -> Vec<u64> {
        let mut tuple = vec![1, self.namespace];
        tuple.extend(self.owner);
        tuple.push(self.generation);
        tuple.extend(self.slot);
        tuple.push(self.timestamp);
        tuple.extend(self.value);
        tuple
    }
}

pub use super::trie_traversal::TrieViewReport as StorageViewReport;
#[derive(Serialize)]
pub struct StorageTraversalReport {
    pub work: Vec<u64>,
    pub allocator_before: Vec<u64>,
    pub allocator_after: Vec<u64>,
    pub final_current: Vec<StorageRecord>,
    pub final_original: Vec<StorageRecord>,
    pub initial_current: Vec<StorageRecord>,
    pub initial_original: Vec<StorageRecord>,
    pub views: Vec<StorageViewReport>,
    pub component_visits: BTreeMap<String, usize>,
}
impl StorageTraversalReport {
    pub fn initial_boundary(&self) -> Vec<Vec<u64>> {
        let mut rows = vec![self.work.clone(), self.allocator_before.clone()];
        rows.extend(self.final_current.iter().map(StorageRecord::to_tuple));
        rows.extend(self.final_original.iter().map(StorageRecord::to_tuple));
        rows
    }
    pub fn final_boundary(&self) -> Vec<Vec<u64>> {
        let mut rows = vec![self.allocator_after.clone()];
        rows.extend(self.initial_current.iter().map(StorageRecord::to_tuple));
        rows.extend(self.initial_original.iter().map(StorageRecord::to_tuple));
        rows
    }
}
pub struct StorageTraversalExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: StorageTraversalReport,
}
fn invalid(message: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, message)
}
impl StorageTraversalExecution {
    pub fn validate(&self, program: &Program) -> Result<()> {
        if self.report.work.len() != 37
            || self.report.work[0] != 81
            || !matches!(self.report.work[2], 0 | 2)
            || self.report.work[7] != 0
            || self.report.work[8..12] != [0; 4]
        {
            return Err(invalid("storage report root-work profile"));
        }
        let count =
            usize::try_from(self.report.work[12]).map_err(|_| invalid("storage report count"))?;
        let mut key_sets = vec![];
        for (rows, space, initial) in [
            (&self.report.final_current, 11, false),
            (&self.report.final_original, 15, false),
            (&self.report.initial_current, 11, true),
            (&self.report.initial_original, 15, true),
        ] {
            let mut keys = BTreeSet::new();
            for row in rows {
                if row.namespace != space
                    || row.owner.as_slice() != &self.report.work[3..6]
                    || row.generation != self.report.work[6]
                    || (initial && row.timestamp != 0)
                    || !keys.insert(row.slot)
                {
                    return Err(invalid("storage report KV identity/uniqueness"));
                }
            }
            if rows.len() != count {
                return Err(invalid("storage report KV count differs from root work"));
            }
            key_sets.push(keys);
        }
        if key_sets.windows(2).any(|pair| pair[0] != pair[1]) {
            return Err(invalid("storage report has different endpoint key sets"));
        }
        trie_traversal::validate_boundary(
            program,
            &self.frames,
            self.report.initial_boundary(),
            self.report.final_boundary(),
            &self.report.views,
        )?;
        Ok(())
    }
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}

pub(crate) fn bind_storage(
    engine: &mut Engine<'_>,
    work: &[u64],
    key_index: usize,
    endpoint: &StorageSlotEndpoint,
) -> Result<(Vec<StorageRecord>, Vec<StorageRecord>)> {
    let mut initial_current = vec![];
    let mut initial_original = vec![];
    let old = &work[21..29];
    let new = &work[29..37];
    if !matches!(old[0], 0 | 5) || !matches!(new[0], 0 | 5) {
        return Err(invalid("storage terminal is not empty/leaf"));
    }
    let mut args = vec![work[1]];
    args.extend(&work[3..6]);
    args.push(work[6]);
    args.extend(endpoint.slot);
    args.extend(&work[8..12]);
    args.extend([endpoint.current_timestamp, endpoint.original_timestamp]);
    if work[2] == 2 {
        if old != new {
            return Err(invalid(
                "discard terminal requires one shared initial cursor",
            ));
        }
        args.extend(endpoint.current_value);
    }
    let mut views = vec![];
    if old[0] == 5 {
        views.push(old[1]);
    }
    if new[0] == 5 && (old[0] == 0 || new[1] != old[1]) {
        views.push(new[1]);
    }
    for view in views {
        let leaf = engine.leaf(view)?;
        let s = &leaf.summary;
        args.extend([s[3], s[2], s[4], s[5], s[6], s[8]]);
        args.extend(&s[9..19]);
        args.extend(&leaf.values[1..5]);
    }
    let suffix = if old[0] == 0 {
        if new[0] == 0 {
            "empty_empty"
        } else {
            "empty_leaf"
        }
    } else if new[0] == 0 {
        "leaf_empty"
    } else if old[1] == new[1] {
        "shared_leaf_leaf"
    } else {
        "distinct_leaf_leaf"
    };
    let name = if work[2] == 2 {
        if old[0] == 0 {
            "trie_storage_discard_empty".to_owned()
        } else {
            "trie_storage_discard_leaf".to_owned()
        }
    } else {
        format!("trie_storage_value_{suffix}")
    };
    let messages = engine.invoke_cached(&name, &args, key_index)?;
    for row in messages
        .sends
        .iter()
        .filter(|t| t.len() == 15 && t[0] == 1 && matches!(t[1], 11 | 15))
    {
        let record = StorageRecord {
            namespace: row[1],
            owner: row[2..5].try_into().unwrap(),
            generation: row[5],
            slot: row[6..10].try_into().unwrap(),
            timestamp: row[10],
            value: row[11..15].try_into().unwrap(),
        };
        if row[1] == 11 {
            initial_current.push(record)
        } else {
            initial_original.push(record)
        }
    }
    Ok((initial_current, initial_original))
}
struct StorageTerminal {
    endpoints: Vec<StorageSlotEndpoint>,
    initial_current: Vec<StorageRecord>,
    initial_original: Vec<StorageRecord>,
}
impl Terminal for StorageTerminal {
    fn bind(
        &mut self,
        engine: &mut Engine<'_>,
        work: &[u64],
        key: usize,
    ) -> Result<Vec<ChildWork>> {
        let (current, original) = bind_storage(engine, work, key, &self.endpoints[key])?;
        self.initial_current.extend(current);
        self.initial_original.extend(original);
        Ok(vec![])
    }
}
/// Authenticate exactly the supplied storage-slot endpoints under the two
/// opaque root claims. Root/account admission and the EVM endpoint-producing
/// execution are external callers. Duplicate raw/secure keys are rejected.
pub fn execute(
    program: &Program,
    names: &[String],
    job: StorageTraversalJob,
) -> Result<StorageTraversalExecution> {
    if job.owner[2] > u64::from(u32::MAX)
        || job.next_owner == 0
        || job.next_owner == u64::MAX
        || job.slots.len() > u32::MAX as usize
    {
        return Err(invalid(
            "storage traversal admitted owner/count/allocator bounds",
        ));
    }
    if matches!(job.mode, StorageMode::Discard) && job.old_root != job.new_root {
        return Err(invalid(
            "discard traversal cannot propose a distinct persisted new root",
        ));
    }
    let mut raw_keys = BTreeSet::new();
    let mut routed = vec![];
    for endpoint in job.slots {
        if !raw_keys.insert(endpoint.slot) {
            return Err(invalid("duplicate raw storage slot"));
        }
        let key = prepare_key(program, names, "trie_hash_slot", endpoint.slot.to_vec())?;
        routed.push((key, endpoint));
    }
    routed.sort_by_key(|(key, _)| order(key.digest));
    if routed.windows(2).any(|w| w[0].0.digest == w[1].0.digest) {
        return Err(invalid(
            "distinct storage slots have a secure-key collision",
        ));
    }
    let mut preimages = BTreeMap::new();
    for node in job.nodes {
        if let Some(previous) = preimages.insert(node.digest, node.bytes.clone()) {
            if previous != node.bytes {
                return Err(invalid("ambiguous preimages for one storage-node digest"));
            }
        }
    }
    let secure_keys: Vec<_> = routed.iter().map(|(key, _)| key.digest).collect();
    let (keys, endpoints): (Vec<_>, Vec<_>) = routed.into_iter().unzip();
    let context = {
        let mut c = vec![job.run, job.mode.role()];
        c.extend(job.owner);
        c.extend([job.generation, 0]);
        c.extend([0; 4]);
        c.push(endpoints.len() as u64);
        c.extend(secure_keys.first().copied().unwrap_or([0; 4]));
        c.extend(secure_keys.last().copied().unwrap_or([0; 4]));
        c
    };
    let root = |hash: [u64; 4]| {
        let mut c = vec![1, 0, 0, 2];
        c.extend(hash);
        c
    };
    let work = packet(&context, &root(job.old_root), &root(job.new_root));
    let final_records = |space: u64| {
        endpoints
            .iter()
            .map(|e| StorageRecord {
                namespace: space,
                owner: job.owner,
                generation: job.generation,
                slot: e.slot,
                timestamp: if space == 11 {
                    e.current_timestamp
                } else {
                    e.original_timestamp
                },
                value: if space == 11 {
                    e.current_value
                } else {
                    e.original_value
                },
            })
            .collect::<Vec<_>>()
    };
    let final_current = final_records(11);
    let final_original = final_records(15);
    let mut coordinator = Engine::new(program, names, job.run, job.next_owner, &preimages, keys);
    let selected: Vec<_> = (0..endpoints.len()).collect();
    let mut terminal = StorageTerminal {
        endpoints,
        initial_current: vec![],
        initial_original: vec![],
    };
    coordinator.run_work(work.clone(), &selected, &mut terminal)?;
    if coordinator.keys.iter().any(|key| key.call.is_some()) {
        return Err(invalid(
            "selected slot hash was not consumed by a real terminal",
        ));
    }
    let views = coordinator.close_views()?;
    let component_visits = names
        .iter()
        .zip(&coordinator.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    let execution = StorageTraversalExecution {
        frames: coordinator.frames,
        report: StorageTraversalReport {
            work,
            allocator_before: vec![27, job.next_owner],
            allocator_after: vec![27, coordinator.next_owner],
            final_current,
            final_original,
            initial_current: terminal.initial_current,
            initial_original: terminal.initial_original,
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
) -> Result<StorageTraversalExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
