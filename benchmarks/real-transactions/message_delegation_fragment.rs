//! One-hop code-delegation glue for the original Boolean RCS.
//!
//! Consume only actual root91/delegate-stage or child31 packets. Current KV
//! histories and cleared journal triples must already have genuine providers;
//! preflight lists their keys and never allocates or declares anything. Code
//! handles/properties must come from the caller's real catalogue/hash jobs.
//! This helper does not process authorization lists, follow a second hop or
//! authenticate admission. The caller must apply the complete owned ledger
//! cut and validate the full message under a separately reviewed source/key.
//! Historical b97 guards remain incompatible with these delegation visits.
use crate::component_inputs::ResourceKey;
use rcs::programs::evm::{ecrecover, validate};
use rcs::{Error, ErrorPath, ErrorType, Result, dsl::Program};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const ROOT_COMPONENT: &str = "root_call_resolve_delegate";
pub const CHILD_COMPONENT: &str = "call_resolve_delegate";
type Frames = Vec<Vec<Vec<u64>>>;
type Resources = BTreeMap<ResourceKey, Vec<u64>>;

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

fn kv(kind: u64, owner: [u64; 3], scope: u64, key: u64) -> ResourceKey {
    ResourceKey::Kv {
        kind,
        owner,
        scope,
        key: [key, 0, 0, 0],
    }
}

fn ram(namespace: u64, run: u64, index: u64) -> ResourceKey {
    ResourceKey::Memory {
        namespace,
        owner: run,
        index,
    }
}

fn key(row: &[u64]) -> Result<ResourceKey> {
    require(
        row.first() == Some(&1),
        "delegation received a non-resource row",
    )?;
    match row.len() {
        9 => Ok(ram(row[1], row[2], row[3])),
        15 => Ok(ResourceKey::Kv {
            kind: row[1],
            owner: row[2..5].try_into().unwrap(),
            scope: row[5],
            key: row[6..10].try_into().unwrap(),
        }),
        _ => Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "delegation resource has a different schema",
        )),
    }
}

fn stamp(row: &[u64]) -> u64 {
    row[if row.len() == 9 { 4 } else { 10 }]
}
fn value(row: &[u64]) -> &[u64] {
    let first = if row.len() == 9 { 5 } else { 11 };
    &row[first..]
}

fn updated(row: &[u64], clock: u64, payload: [u64; 4]) -> Vec<u64> {
    let mut next = row.to_vec();
    let first = if row.len() == 9 { 4 } else { 10 };
    next[first] = clock;
    next[first + 1..].copy_from_slice(&payload);
    next
}

fn read(
    wanted: &ResourceKey,
    clock: u64,
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let row = lookup(wanted)?;
    require(
        row.is_some(),
        "delegation needs a genuine current resource provider",
    )?;
    let row = row.unwrap();
    require(
        key(&row)? == *wanted && stamp(&row) < clock,
        "delegation callback supplied a different or non-prior history",
    )?;
    Ok(row)
}

fn native(address: [u64; 3]) -> bool {
    address[1] == 0 && address[2] == 0 && ((1..=17).contains(&address[0]) || address[0] == 256)
}

/// The interface is fixed to the original897 plus the appended c56 worker.
/// Identity/hash/key pinning is the caller's obligation, not this shape check.
fn run(
    program: &Program,
    names: &[String],
    component: &str,
    inputs: &[u64],
) -> Result<(Frames, validate::WordMessages)> {
    require(
        names.len() == 898
            && program.source.components.len() == names.len()
            && names[897] == ecrecover::SUCCESS_COMPONENT,
        "delegation requires the reviewed original directory plus worker897",
    )?;
    let ids: Vec<_> = names
        .iter()
        .enumerate()
        .filter(|(_, name)| name.as_str() == component)
        .map(|(id, _)| id)
        .collect();
    require(
        ids.len() == 1,
        "missing or ambiguous original delegation kernel",
    )?;
    let execution = program.run(ids[0] as u32, inputs, |_, _, _, _| {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "unexpected delegation pure-call advice",
        ))
    })?;
    validate::local_frames(&program.source, &execution.frames)?;
    let messages = validate::word_messages(&program.source, &execution.frames)?;
    Ok((execution.frames, messages))
}

/// Check the whole local cut, including dormant resource pairs. Inactive data
/// and stamps are canonical zero advice and cancel; they are not declarations.
fn check_cut(
    messages: &validate::WordMessages,
    incoming: &[&[u64]],
    outgoing: &[&[u64]],
    before: &Resources,
    after: &Resources,
    inactive: &BTreeSet<ResourceKey>,
    width: usize,
) -> Result<()> {
    require(
        messages.receives.len() == width
            && messages.sends.len() == width
            && before.keys().eq(after.keys()),
        "delegation local cut width or resource keys differ",
    )?;
    for (rows, owned, resources, other) in [
        (&messages.receives, incoming, before, &messages.sends),
        (&messages.sends, outgoing, after, &messages.receives),
    ] {
        let nonresources: Vec<_> = rows.iter().filter(|row| row.first() != Some(&1)).collect();
        require(
            nonresources.len() == owned.len()
                && owned.iter().all(|expected| {
                    nonresources
                        .iter()
                        .filter(|row| row.as_slice() == *expected)
                        .count()
                        == 1
                }),
            "delegation consumed or produced a different owned packet",
        )?;
        for expected in resources.values() {
            require(
                rows.iter().filter(|row| *row == expected).count() == 1,
                "delegation did not bind an exact active current history",
            )?;
        }
        for row in rows.iter().filter(|row| row.first() == Some(&1)) {
            let k = key(row)?;
            if resources.get(&k) == Some(row) {
                continue;
            }
            require(
                inactive.contains(&k) && stamp(row) == 0 && value(row) == [0; 4],
                "delegation has an unprovided noncanceled resource or noncanonical inactive advice",
            )?;
            require(
                other.iter().filter(|other_row| *other_row == row).count() == 1,
                "inactive delegation resource did not cancel exactly",
            )?;
        }
    }
    Ok(())
}

pub struct DelegationFragment {
    pub steps: Vec<Value>,
    pub frames: Frames,
    pub report: Value,
    pub packet: Vec<u64>,
    /// None for root resolution; child resolution returns its actual head21.
    pub final_head: Option<Vec<u64>>,
    pub initial_resources: Vec<Vec<u64>>,
    pub final_resources: Vec<Vec<u64>>,
}

fn root_domain(packet: &[u64]) -> Result<([u64; 3], u64)> {
    require(
        packet.len() == 28
            && packet[0..2] == [91, 1]
            && packet[6] == 0
            && packet[24..27] == [0; 3]
            && packet[23] <= u64::from(u32::MAX)
            && packet[17] <= u64::from(u32::MAX)
            && packet[5] != 0
            && packet[5].checked_add(1).is_some(),
        "root delegation requires the actual canonical callDelegate91 packet",
    )?;
    Ok((packet[21..24].try_into().unwrap(), packet[5]))
}

/// Root selection needs an actual already-warm selected destination. The
/// native-as-empty metadata pair is inactive and requires no fabricated row.
pub fn required_root_resources(packet: &[u64]) -> Result<Vec<ResourceKey>> {
    let (address, _) = root_domain(packet)?;
    let mut keys = vec![kv(14, address, packet[3], 0)];
    if !native(address) {
        keys.push(kv(16, address, packet[3], 2));
    }
    keys.sort();
    Ok(keys)
}

pub fn execute_root(
    program: &Program,
    names: &[String],
    packet: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<DelegationFragment> {
    let (address, clock) = root_domain(packet)?;
    let warm_key = kv(14, address, packet[3], 0);
    let metadata_key = kv(16, address, packet[3], 2);
    let mut before = Resources::new();
    for wanted in required_root_resources(packet)? {
        before.insert(wanted.clone(), read(&wanted, clock, &mut lookup)?);
    }
    let warm = &before[&warm_key];
    require(
        value(warm) == [1, 0, 0, 0],
        "root delegation requires genuine admission-prewarmed destination",
    )?;
    let mut inputs = vec![0; 33];
    inputs[..27].copy_from_slice(&packet[1..]);
    inputs[32] = stamp(warm);
    let mut expected = packet.to_vec();
    expected[1] = 2;
    expected[5] = clock + 1;
    let mut after = Resources::new();
    after.insert(warm_key, updated(warm, clock, [1, 0, 0, 0]));
    let mut inactive = BTreeSet::new();
    if let Some(metadata) = before.get(&metadata_key) {
        inputs[27..31].copy_from_slice(value(metadata));
        inputs[31] = stamp(metadata);
        expected[24..26].copy_from_slice(&value(metadata)[1..3]);
        after.insert(
            metadata_key,
            updated(metadata, clock, value(metadata).try_into().unwrap()),
        );
    } else {
        inactive.insert(metadata_key);
    }
    let (frames, messages) = run(program, names, ROOT_COMPONENT, &inputs)?;
    check_cut(
        &messages,
        &[packet],
        &[&expected],
        &before,
        &after,
        &inactive,
        3,
    )?;
    let report = json!({"component":ROOT_COMPONENT,"incoming":packet,"outgoing":expected,
        "raw_inputs":inputs,"native_destination_as_empty":native(address),
        "scope":"one actual root delegation hop; admission warmth and catalogue/state providers remain caller obligations",
        "no_allocation_journal_append_or_call_opcode_fee":true});
    let steps = vec![json!({"replacement_key":null,"operation":{
        "kind":"kernel","component":ROOT_COMPONENT,"inputs":inputs}})];
    Ok(DelegationFragment {
        steps,
        frames,
        report,
        packet: expected,
        final_head: None,
        initial_resources: before.into_values().collect(),
        final_resources: after.into_values().collect(),
    })
}

fn child_domain(packet: &[u64], head: &[u64]) -> Result<([u64; 3], u64, u64)> {
    require(
        packet.len() == 43
            && packet[0] == 31
            && matches!(packet[4], 0xf1 | 0xf2 | 0xf4 | 0xfa)
            && packet[32] == 0
            && packet[35] == 0
            && packet[38] <= u64::from(u32::MAX)
            && packet[16] >> 33 == 0
            && packet[8] <= u64::from(u32::MAX)
            && packet[3] != 0
            && packet[3].checked_add(1).is_some(),
        "child delegation requires the actual canonical delegated31 packet",
    )?;
    require(
        head.len() == 4 && head[0] == 21 && head[1] == packet[1] && head[2] <= packet[3],
        "child delegation needs the actual current journal head",
    )?;
    let scope = (packet[15] >> 32) | ((packet[16] & u64::from(u32::MAX)) << 32);
    Ok((packet[36..39].try_into().unwrap(), scope, packet[3]))
}

fn child_keys(packet: &[u64], head: &[u64], warm: bool) -> Result<Vec<ResourceKey>> {
    let (address, scope, _) = child_domain(packet, head)?;
    let performed = packet[8] >= if warm { 100 } else { 2600 };
    let mut keys = vec![kv(14, address, scope, 0)];
    if performed && !native(address) {
        keys.push(kv(16, address, scope, 2));
    }
    if performed && !warm {
        require(
            head[3].checked_add(1).is_some(),
            "delegated cold journal top overflow",
        )?;
        for namespace in 8..=10 {
            keys.push(ram(namespace, packet[1], head[3]));
        }
    }
    keys.sort();
    Ok(keys)
}

fn child_warm(row: &[u64]) -> Result<bool> {
    require(
        value(row)[0] <= 1 && value(row)[1..] == [0; 3],
        "delegation warmth has noncanonical value limbs",
    )?;
    Ok(value(row)[0] == 1)
}

/// Reads only the genuine selected warmth to determine active metadata/triples.
/// Missing triples must be declared by the caller under actual24/23 demands.
pub fn required_child_resources(
    packet: &[u64],
    head: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<ResourceKey>> {
    let (address, scope, clock) = child_domain(packet, head)?;
    let row = read(&kv(14, address, scope, 0), clock, &mut lookup)?;
    child_keys(packet, head, child_warm(&row)?)
}

pub fn execute_child(
    program: &Program,
    names: &[String],
    packet: &[u64],
    head: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<DelegationFragment> {
    let (address, scope, clock) = child_domain(packet, head)?;
    let warm_key = kv(14, address, scope, 0);
    let metadata_key = kv(16, address, scope, 2);
    let warm_row = read(&warm_key, clock, &mut lookup)?;
    let warm = child_warm(&warm_row)?;
    let price = if warm { 100 } else { 2600 };
    let performed = packet[8] >= price;
    let journal = performed && !warm;
    let mut before = BTreeMap::from([(warm_key.clone(), warm_row)]);
    for wanted in child_keys(packet, head, warm)? {
        if wanted != warm_key {
            before.insert(wanted.clone(), read(&wanted, clock, &mut lookup)?);
        }
    }
    // raw42 packet words, metadata4, three ignored reserved256-bit words,
    // metadata/journal/warm stamps, warm bit, top, full previous frontier.
    let mut inputs = vec![0; 64];
    inputs[..42].copy_from_slice(&packet[1..]);
    inputs[60..64].copy_from_slice(&[stamp(&before[&warm_key]), u64::from(warm), head[3], head[2]]);
    let mut expected = packet.to_vec();
    expected[0] = 29;
    expected[3] = clock + 1;
    expected[8] = if performed { packet[8] - price } else { 0 };
    expected[32] = u64::from(!performed);
    expected[33..39].fill(0);
    let final_head = vec![21, packet[1], clock + 1, head[3] + u64::from(journal)];
    let mut after = Resources::new();
    after.insert(
        warm_key.clone(),
        updated(
            &before[&warm_key],
            clock,
            [u64::from(performed || warm), 0, 0, 0],
        ),
    );
    let mut inactive = BTreeSet::new();
    if let Some(metadata) = before.get(&metadata_key) {
        inputs[42..46].copy_from_slice(value(metadata));
        inputs[58] = stamp(metadata);
        expected[33..35].copy_from_slice(&value(metadata)[1..3]);
        after.insert(
            metadata_key,
            updated(metadata, clock, value(metadata).try_into().unwrap()),
        );
    } else {
        inactive.insert(metadata_key);
    }
    if journal {
        let common = stamp(&before[&ram(8, packet[1], head[3])]);
        inputs[59] = common;
        for namespace in 8..=10 {
            let wanted = ram(namespace, packet[1], head[3]);
            let row = &before[&wanted];
            require(
                stamp(row) == common && value(row) == [0; 4],
                "delegated cold append needs genuine coupled cleared journal triples",
            )?;
            let payload = if namespace == 8 {
                [address[0], address[1], address[2] | (14u64 << 32), scope]
            } else {
                [0; 4]
            };
            after.insert(wanted, updated(row, clock, payload));
        }
    } else {
        for namespace in 8..=10 {
            inactive.insert(ram(namespace, packet[1], head[3]));
        }
    }
    let (frames, messages) = run(program, names, CHILD_COMPONENT, &inputs)?;
    check_cut(
        &messages,
        &[packet, head],
        &[&expected, &final_head],
        &before,
        &after,
        &inactive,
        7,
    )?;
    let report = json!({"component":CHILD_COMPONENT,"incoming":packet,"outgoing":expected,
        "head_before":head,"head_after":final_head,"raw_inputs":inputs,
        "access_price":price,"performed":performed,"journal_append":journal,
        "native_destination_as_empty":native(address),
        "scope":"one actual child delegation hop; catalogue/state providers and complete owned ledger cut remain caller obligations",
        "no_allocation_or_second_property_lookup":true});
    let steps = vec![json!({"replacement_key":null,"operation":{
        "kind":"kernel","component":CHILD_COMPONENT,"inputs":inputs}})];
    Ok(DelegationFragment {
        steps,
        frames,
        report,
        packet: expected,
        final_head: Some(final_head),
        initial_resources: before.into_values().collect(),
        final_resources: after.into_values().collect(),
    })
}
