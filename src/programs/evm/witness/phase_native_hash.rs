//! Native SHA256/RIPEMD scheduling over the existing checked streaming engine.
//! Every input/output history must already be genuinely provided. In particular,
//! the engine's RAM0 default never supplies a missing witness resource here.
use super::{NativeFragment, require};
use crate::{
    Error, ErrorPath, ErrorType, Result,
    dsl::Program,
    programs::evm::{
        copy::MemoryWord,
        hash_precompiles::{self, HashPrecompileJob},
        validate,
        witness::resources::{self, ResourceKey},
    },
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

type MemoryKey = (u64, u64, u64);

fn control(packet: &[u64]) -> Result<[u64; 11]> {
    let raw = resources::native_control(packet)?;
    require(
        matches!(raw[4], 2 | 3)
            && raw[5..7] == [0; 2]
            && raw[2] != 0
            && raw[3] != 0
            && raw[3].checked_add(1).is_some()
            && raw[7] <= u64::from(u32::MAX),
        "native hash requires actual address2/3, positive frame/clock and gas32",
    )?;
    Ok(raw)
}
fn read(
    key: MemoryKey,
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let row = lookup(&ResourceKey::Memory {
        namespace: key.0,
        owner: key.1,
        index: key.2,
    })?
    .ok_or_else(|| {
        Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            format!("native hash lacks a genuine current RAM history: {key:?}"),
        )
    })?;
    require(
        resources::ram_key(&row)? == key,
        "native hash lookup returned another key",
    )?;
    Ok(row)
}
fn descriptor(
    raw: &[u64; 11],
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let row = read((4, raw[2], 0x100), lookup)?;
    require(
        row[4] < raw[3]
            && matches!(row[8], 0 | 2)
            && (row[8] != 0 || row[5] != raw[2])
            && (row[7] == 0 || row[6].checked_add(row[7]).is_some()),
        "native hash descriptor is not an actual prior ordinary input view",
    )?;
    Ok(row)
}

// This mirrors the existing engine's quote only to choose which histories
// require preflight. Actual kernels determine all charged gas and result fields.
fn funded(raw: &[u64; 11], descriptor: &[u64]) -> bool {
    let words = u128::from(descriptor[7]).div_ceil(32);
    let price = if raw[4] == 2 {
        60 + 12 * words
    } else {
        600 + 120 * words
    };
    price <= u128::from(raw[7])
}
fn keys(raw: &[u64; 11], descriptor: &[u64]) -> Result<BTreeSet<MemoryKey>> {
    let mut keys = BTreeSet::from([(4, raw[2], 0x100)]);
    if funded(raw, descriptor) {
        keys.insert((0, raw[2], 0));
        if descriptor[7] != 0 {
            let end = descriptor[6]
                .checked_add(descriptor[7])
                .ok_or_else(|| {
                    Error::new(
                        ErrorPath::Witness,
                        ErrorType::ProofRejected,
                        "native hash source range overflow",
                    )
                })?;
            keys.extend(
                (descriptor[6] / 32..=(end - 1) / 32)
                    .map(|index| (descriptor[8], descriptor[5], index)),
            );
        }
    }
    Ok(keys)
}

pub fn required_resources(
    packet: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<ResourceKey>> {
    let raw = control(packet)?;
    let descriptor = descriptor(&raw, &mut lookup)?;
    Ok(keys(&raw, &descriptor)?
        .into_iter()
        .map(|(namespace, owner, index)| ResourceKey::Memory {
            namespace,
            owner,
            index,
        })
        .collect())
}

fn record(word: &MemoryWord) -> Vec<u64> {
    let mut row = vec![1, word.namespace, word.owner, word.index, word.timestamp];
    row.extend(word.value);
    row
}

pub fn execute(
    program: &Program,
    names: &[String],
    packet: &[u64],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<NativeFragment> {
    let raw = control(packet)?;
    require(
        names.len() == program.source.components.len()
            && names.iter().all(|name| !name.is_empty())
            && names.iter().collect::<BTreeSet<_>>().len() == names.len(),
        "native hash names differ from actual program",
    )?;
    let descriptor = descriptor(&raw, &mut lookup)?;
    let required = keys(&raw, &descriptor)?;
    let mut before = BTreeMap::new();
    for &key in &required {
        let row = read(key, &mut lookup)?;
        require(
            row[4] < raw[3],
            "native hash requires strictly prior current histories",
        )?;
        before.insert(key, row);
    }
    require(
        before[&(4, raw[2], 0x100)] == descriptor,
        "native hash descriptor changed during preflight",
    )?;
    let memory = before
        .iter()
        .filter(|(key, _)| **key != (4, raw[2], 0x100))
        .map(|(&(namespace, owner, index), row)| MemoryWord {
            namespace,
            owner,
            index,
            timestamp: row[4],
            value: row[5..9].try_into().unwrap(),
        })
        .collect();
    let job = HashPrecompileJob {
        run: raw[1],
        frame: raw[2],
        clock: raw[3],
        gas: raw[7],
        address: raw[4],
        source_namespace: descriptor[8],
        source_owner: descriptor[5],
        source_address: descriptor[6],
        byte_count: descriptor[7],
        descriptor_timestamp: descriptor[4],
        memory,
    };
    // The engine constructs its descriptor internally from this exact actual
    // history. Supplying the descriptor again in job.memory would duplicate it.
    let recipe = serde_json::to_value(&job)?;
    let execution = hash_precompiles::execute(program, names, job)?;
    require(
        resources::native_control(&execution.report.request)? == raw,
        "native hash engine consumed another request",
    )?;
    let messages = validate::word_messages(&program.source, &execution.frames)?;
    let received = resources::unique(&messages.receives, 30)?;
    let halt = resources::unique(&messages.sends, 16)?;
    require(
        resources::native_control(&received)? == raw
            && execution.report.completion == halt
            && halt.len() == 9
            && halt[1..3] == raw[1..3]
            && halt[3] > raw[3]
            && halt[5] <= raw[7]
            && if funded(&raw, &descriptor) {
                halt[4] == 0 && halt[6..9] == [raw[2], 0, 32]
            } else {
                halt[4] == 2 && halt[5..9] == [0; 4]
            },
        "native hash actual request/halt identity, clock or output view differs",
    )?;
    let mut seen = BTreeSet::new();
    for word in &execution.report.initial_memory {
        let row = record(word);
        let key = resources::ram_key(&row)?;
        require(
            before.get(&key) == Some(&row) && seen.insert(key),
            "native hash engine invented, changed or repeated an initial history",
        )?;
    }
    require(
        seen == required,
        "native hash engine initial coverage differs from exact preflight",
    )?;
    let mut after = BTreeMap::new();
    for word in &execution.report.final_memory {
        let row = record(word);
        let key = resources::ram_key(&row)?;
        let old = before.get(&key).ok_or_else(|| {
            Error::new(
                ErrorPath::Witness,
                ErrorType::ProofRejected,
                "native hash engine produced an unrequested final key",
            )
        })?;
        require(
            row[4] > old[4]
                && row[4] >= raw[3]
                && row[4] < halt[3]
                && (key == (0, raw[2], 0) || row[5..9] == old[5..9])
                && after.insert(key, row).is_none(),
            "native hash final history changes a source, clock, or repeats a key",
        )?;
    }
    require(
        after.keys().copied().collect::<BTreeSet<_>>() == required,
        "native hash engine lost a final history",
    )?;
    if funded(&raw, &descriptor) {
        let bytes = after[&(0, raw[2], 0)][5..9]
            .iter()
            .rev()
            .flat_map(|limb| limb.to_be_bytes())
            .collect::<Vec<_>>();
        require(
            bytes == execution.report.output,
            "native hash report output differs from actual final RAM",
        )?;
    } else {
        require(
            execution.report.output.is_empty(),
            "unfunded native hash reports output bytes",
        )?;
    }
    let report = json!({"native_control":packet,"raw_native_control":raw,
        "coordinator":execution.report,"halt":halt,
        "scope":"actual checked native hash engine; no output oracle or external receipt",
        "all_initial_histories_matched":true,"source_and_final_keysets_exact":true});
    Ok(NativeFragment {
        steps: vec![json!({"replacement_key":null,"operation":{
            "kind":"hash_precompile","job":recipe}})],
        frames: execution.frames,
        report,
        receipt: None,
        halt,
        initial_resources: before.into_values().collect(),
        final_resources: after.into_values().collect(),
    })
}
