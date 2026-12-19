//! Owned native dispatch: existing checked finite engines and mandatory
//! external-receipt transports. The aligned address1 V1 conformation is retained.
//! Actual native30/descriptor/current RAM determine every identity and clock.
//! Candidate output is advice; actual public receipt recovery remains mandatory
//! outside this fragment. The caller owns child25 and the real return/copy join.
use super::super::resources::ResourceKey;
use crate::{Error, ErrorPath, ErrorType, Result};
use crate::{
    dsl::Program,
    programs::evm::{
        ecrecover,
        native_receipt::{NATIVE_RECEIPT_TAG, NativeOutputV2, NativeReceiptV1, NativeReceiptV2},
        validate,
    },
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Frames = Vec<Vec<Vec<u64>>>;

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
fn ram(owner: u64, index: u64, namespace: u64) -> ResourceKey {
    ResourceKey::Memory {
        namespace,
        owner,
        index,
    }
}

/// Native control is NOT ExecutionControl: only trailing literal zeros are
/// restored from the physical compact9 view. Nonzero omitted/raw suffix rejects.
fn native_control(packet: &[u64]) -> Result<[u64; 11]> {
    require(
        matches!(packet.len(), 9 | 11),
        "native success needs compact9 or raw11 control",
    )?;
    let mut raw = [0; 11];
    raw[..packet.len()].copy_from_slice(packet);
    require(
        raw[0] == 30
            && raw[2] != 0
            && raw[3] != 0
            && raw[4..7] == [1, 0, 0]
            && raw[7] >= 3000
            && raw[7] <= u64::from(u32::MAX)
            && raw[8..11] == [0; 3]
            && raw[3].checked_add(1).is_some(),
        "native control is outside bounded ECRECOVER success domain",
    )?;
    Ok(raw)
}

fn read(
    key: &ResourceKey,
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let row = lookup(key)?;
    require(
        row.is_some(),
        "native fragment needs a genuine current RAM provider",
    )?;
    let row = row.unwrap();
    let ResourceKey::Memory {
        namespace,
        owner,
        index,
    } = key
    else {
        unreachable!("native fragment requests only RAM");
    };
    require(
        row.len() == 9 && row[..4] == [1, *namespace, *owner, *index],
        "native fragment callback supplied a different RAM key/schema",
    )?;
    Ok(row)
}

fn descriptor(
    raw: &[u64; 11],
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<u64>> {
    let row = read(&ram(raw[2], 0x100, 4), lookup)?;
    require(
        row[4] < raw[3]
            && row[5] != 0
            && row[5] != raw[2]
            && row[6] % 32 == 0
            && row[6].checked_add(128).is_some_and(|end| end < 1 << 26)
            && row[7..9] == [128, 0],
        "native success requires an actual aligned suspended-parent 128-byte RAM view",
    )?;
    Ok(row)
}

fn resource_keys(raw: &[u64; 11], source: u64, offset: u64) -> Vec<ResourceKey> {
    let mut keys = BTreeSet::from([ram(raw[2], 0x100, 4), ram(raw[2], 0, 0)]);
    for index in 0..4 {
        keys.insert(ram(source, offset / 32 + index, 0));
    }
    keys.into_iter().collect()
}

pub struct NativeFragment {
    pub steps: Vec<Value>,
    pub frames: Frames,
    pub report: Value,
    pub receipt: Option<NativeReceiptV1>,
    pub native_receipt_v2: Option<NativeReceiptV2>,
    pub halt: Vec<u64>,
    pub initial_resources: Vec<Vec<u64>>,
    pub final_resources: Vec<Vec<u64>>,
}

fn execute_aligned(
    program: &Program,
    names: &[String],
    packet: &[u64],
    candidate_output: [u64; 4],
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<NativeFragment> {
    let raw = native_control(packet)?;
    require(
        names.len() == program.source.components.len()
            && names
                .iter()
                .filter(|name| name.as_str() == ecrecover::SUCCESS_COMPONENT)
                .count()
                == 1,
        "native success worker is missing or ambiguous in the actual program",
    )?;
    let initial_descriptor = descriptor(&raw, &mut lookup)?;
    let keys = resource_keys(&raw, initial_descriptor[5], initial_descriptor[6]);
    let mut before = BTreeMap::new();
    for key in keys {
        let row = read(&key, &mut lookup)?;
        require(
            row[4] < raw[3],
            "native fragment needs current strictly prior histories",
        )?;
        before.insert(key, row);
    }
    let descriptor = &before[&ram(raw[2], 0x100, 4)];
    // Recheck after preflight: the callback is read-only and must still return
    // this exact current descriptor; no source owner is retained from host data.
    require(
        descriptor == &initial_descriptor && before[&ram(raw[2], 0, 0)][5..9] == [0; 4],
        "native descriptor/output history changed or is uncleared",
    )?;
    let source = descriptor[5];
    let source_base = descriptor[6] / 32;
    require(
        (0..4).all(|index| before.contains_key(&ram(source, source_base + index, 0))),
        "native descriptor source changed during current-history lookup",
    )?;
    let mut input_words = [0; 16];
    let mut input_previous_clocks = [0; 4];
    for index in 0..4 {
        let row = &before[&ram(source, source_base + index as u64, 0)];
        input_words[4 * index..4 * index + 4].copy_from_slice(&row[5..9]);
        input_previous_clocks[index] = row[4];
    }
    let job = ecrecover::EcrecoverSuccessJob {
        run: raw[1],
        child: raw[2],
        start_clock: raw[3],
        gas_in: raw[7],
        source_owner: source,
        source_offset: descriptor[6],
        descriptor_previous_clock: descriptor[4],
        output_previous_clock: before[&ram(raw[2], 0, 0)][4],
        input_words,
        input_previous_clocks,
        output_words: candidate_output,
    };
    let mut inputs = vec![
        job.run,
        job.child,
        job.start_clock,
        job.gas_in,
        job.source_owner,
        job.source_offset,
        job.descriptor_previous_clock,
        job.output_previous_clock,
    ];
    inputs.extend(job.input_words);
    inputs.extend(job.input_previous_clocks);
    inputs.extend(job.output_words);
    require(inputs.len() == 32, "native success raw ABI differs")?;
    let execution = ecrecover::execute(program, names, job)?;
    let messages = validate::word_messages(&program.source, &execution.frames)?;
    require(
        messages.receives.len() == 7
            && messages.sends.len() == 8
            && messages
                .receives
                .iter()
                .filter(|row| row.first() == Some(&30))
                .count()
                == 1
            && messages
                .receives
                .iter()
                .all(|row| matches!(row.first(), Some(1 | 30)))
            && messages.sends.iter().all(|row| {
                matches!(row.first(), Some(1 | 16)) || row.first() == Some(&NATIVE_RECEIPT_TAG)
            }),
        "native success emitted an unexpected extra endpoint",
    )?;
    for row in messages
        .receives
        .iter()
        .filter(|row| row.first() == Some(&30))
    {
        require(
            native_control(row)? == raw,
            "native worker consumed a different actual control",
        )?;
    }
    let mut after = BTreeMap::new();
    for (key, old) in &before {
        require(
            messages.receives.iter().filter(|row| *row == old).count() == 1,
            "native worker received fabricated/stale current RAM",
        )?;
        let ResourceKey::Memory {
            namespace,
            owner,
            index,
        } = key
        else {
            unreachable!()
        };
        let rows: Vec<_> = messages
            .sends
            .iter()
            .filter(|row| row.len() == 9 && row[..4] == [1, *namespace, *owner, *index])
            .collect();
        require(
            rows.len() == 1 && rows[0][4] == raw[3],
            "native output RAM history key/time differs",
        )?;
        let expected = if key == &ram(raw[2], 0, 0) {
            candidate_output.as_slice()
        } else {
            &old[5..9]
        };
        require(
            &rows[0][5..9] == expected,
            "native worker changes the wrong RAM payload",
        )?;
        after.insert(key.clone(), rows[0].to_vec());
    }
    let receipts: Vec<_> = messages
        .sends
        .iter()
        .filter(|row| row.first() == Some(&NATIVE_RECEIPT_TAG))
        .collect();
    let receipt = execution.report.receipt.clone();
    require(
        receipts.len() == 1
            && *receipts[0] == receipt.to_tuple()
            && execution.report.pending_native_checks == 1,
        "native worker public receipt differs from its actual byte-bound result",
    )?;
    let halts: Vec<_> = messages
        .sends
        .iter()
        .filter(|row| row.first() == Some(&16))
        .collect();
    require(
        halts.len() == 1
            && halts[0].as_slice()
                == [
                    16,
                    raw[1],
                    raw[2],
                    raw[3] + 1,
                    0,
                    raw[7] - 3000,
                    raw[2],
                    0,
                    32,
                ],
        "native worker actual halt/gas/output view differs",
    )?;
    let halt = halts[0].to_vec();
    let report = json!({"native_control":packet,"raw_native_control":raw,
        "coordinator":execution.report,"halt":halt,"raw_inputs":inputs,
        "scope":"conditional aligned128 success only; candidate output is advice, actual public receipt recovery and full message closure remain mandatory",
        "no_generated_lease_allocator_or_return_join":true});
    let steps = vec![json!({"replacement_key":null,"operation":{"kind":"kernel",
        "component":ecrecover::SUCCESS_COMPONENT,"inputs":inputs}})];
    Ok(NativeFragment {
        steps,
        frames: execution.frames,
        report,
        receipt: Some(receipt),
        native_receipt_v2: None,
        halt,
        initial_resources: before.into_values().collect(),
        final_resources: after.into_values().collect(),
    })
}

/// Whether this native uses a mandatory external result receipt rather than an
/// existing checked finite engine. Request identity remains source-owned.
pub fn needs_output(packet: &[u64]) -> Result<bool> {
    let raw = super::super::resources::native_control(packet)?;
    require(
        raw[5..7] == [0; 2],
        "native address high limbs outside installed services",
    )?;
    match raw[4] {
        1 | 6 | 7 | 8 | 10 => Ok(true),
        2..=5 => Ok(false),
        _ => Err(crate::Error::new(
            crate::ErrorPath::Witness,
            crate::ErrorType::ProofRejected,
            "native service has no installed coordinator",
        )),
    }
}

pub fn required_resources(
    packet: &[u64],
    lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Vec<ResourceKey>> {
    let raw = super::super::resources::native_control(packet)?;
    require(
        raw[5..7] == [0; 2],
        "native address high limbs outside installed services",
    )?;
    match raw[4] {
        2 | 3 => super::phase_native_hash::required_resources(packet, lookup),
        4 => super::phase_native_identity::required_resources(packet, lookup),
        5 => super::phase_native_modexp::required_resources(packet, lookup),
        _ => super::phase_native_external::required_resources(packet, lookup),
    }
}

pub fn input(
    packet: &[u64],
    lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<([u64; 3], u64, Vec<u8>)> {
    super::phase_native_external::input(packet, lookup)
}
pub fn required_output_resources(
    packet: &[u64],
    output: &NativeOutputV2,
) -> Result<Vec<ResourceKey>> {
    super::phase_native_external::required_output_resources(packet, output)
}

/// Keep the existing aligned128 successful ECRECOVER worker as an optimized
/// conformation. Every other installed external-native I/O shape uses V2.
pub fn execute(
    program: &Program,
    names: &[String],
    packet: &[u64],
    output: Option<NativeOutputV2>,
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<NativeFragment> {
    let raw = super::super::resources::native_control(packet)?;
    require(
        raw[5..7] == [0; 2],
        "native address high limbs outside installed services",
    )?;
    match raw[4] {
        2 | 3 => return super::phase_native_hash::execute(program, names, packet, lookup),
        4 => return super::phase_native_identity::execute(program, names, packet, lookup),
        5 => return super::phase_native_modexp::execute(program, names, packet, lookup),
        _ => {}
    }
    let output = output.ok_or_else(|| {
        crate::Error::new(
            crate::ErrorPath::Witness,
            crate::ErrorType::ProofRejected,
            "external native result advice missing",
        )
    })?;
    let descriptor = read(&ram(raw[2], 0x100, 4), &mut lookup)?;
    let aligned = raw[4] == 1
        && raw[7] >= 3000
        && output.status == 1
        && output.output.len() == 32
        && output.gas_out == raw[7] - 3000
        && descriptor[5] != 0
        && descriptor[5] != raw[2]
        && descriptor[6] % 32 == 0
        && descriptor[6]
            .checked_add(128)
            .is_some_and(|end| end < 1 << 26)
        && descriptor[7..9] == [128, 0]
        && names
            .iter()
            .filter(|n| n.as_str() == ecrecover::SUCCESS_COMPONENT)
            .count()
            == 1;
    if aligned {
        let words = std::array::from_fn(|limb| {
            u64::from_be_bytes(
                output.output[8 * (3 - limb)..8 * (4 - limb)]
                    .try_into()
                    .unwrap(),
            )
        });
        return execute_aligned(program, names, packet, words, lookup);
    }
    super::phase_native_external::execute(program, names, packet, output, lookup)
}
