//! The block-input coordinator for the existing component witness generator.
//! Native execution supplies advice; each returned message must close against
//! the original component program. Transaction/system proof binding is a
//! separate completion requirement, never inferred from a successful replay.
use crate::{
    admission::{AdmissionBlock, MessageIdentity},
    execution::{ExecutionProfile, execute_for_witness},
    input::{self, BlockInput, LinkedHistory},
    native,
};
use alloy_consensus::{Block, TxEnvelope};
use anyhow::{Context, Result, ensure};
use rcs::programs::evm::{
    circuit, message_batch,
    witness::{
        message,
        root::{RootEntryJob, RootLimits},
    },
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufWriter, Write},
    path::Path,
};

fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut file = BufWriter::new(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?,
    );
    serde_json::to_writer(&mut file, value)?;
    file.write_all(b"\n")?;
    file.flush()?;
    Ok(())
}

/// Produce fresh native advice and feed it to the component generator. The
/// caller supplies one canonical block input and a pinned component library;
/// block-specific source code or a retained message plan is never an input.
pub fn generate(
    block_input: &BlockInput,
    block: Block<TxEnvelope>,
    history: LinkedHistory,
    input_sha256: &str,
    source_path: &str,
    source_sha256: &str,
    out: &Path,
    extra_history: Option<(&str, &str)>,
) -> Result<Value> {
    ensure!(!out.exists(), "fresh component output required");
    fs::create_dir(out)?;
    let advice = out.join("advice");
    execute_for_witness(
        ExecutionProfile::MainnetOsaka,
        block.clone(),
        &block_input.execution_witness,
        history.clone(),
        &advice,
        input_sha256,
        extra_history,
    )?;
    generate_from_advice(
        block_input,
        &block,
        &history,
        input_sha256,
        source_path,
        source_sha256,
        &advice,
        &out.join("messages"),
    )
}

/// Internal reusable stage, also allowing functional gates to reuse the exact
/// previously emitted native data. This does not accept saved component plans
/// or witnesses, and does not treat native result flags as proof authority.
#[allow(clippy::too_many_arguments)]
pub fn generate_from_advice(
    block_input: &BlockInput,
    block: &Block<TxEnvelope>,
    history: &LinkedHistory,
    input_sha256: &str,
    source_path: &str,
    source_sha256: &str,
    advice: &Path,
    out: &Path,
) -> Result<Value> {
    ensure!(!out.exists(), "fresh message output required");
    let native_report: Value = serde_json::from_slice(&fs::read(advice.join("report.json"))?)?;
    ensure!(
        native_report["block_input_sha256"] == input_sha256
            && native_report["block_hash"] == format!("{:#x}", block.header.hash_slow())
            && native_report["native_header_comparisons_passed"] == true,
        "native advice belongs to another or unfinished block"
    );
    let pool_info = &native_report["phase_node_pool"];
    ensure!(
        pool_info["file"] == "state-node-preimages.json",
        "unexpected shared pool file"
    );
    let pool_bytes = input::pinned(
        advice
            .join("state-node-preimages.json")
            .to_str()
            .context("node pool path")?,
        pool_info["sha256"].as_str().context("node pool hash")?,
        3 << 30,
    )?;
    let pool: Value = serde_json::from_slice(&pool_bytes)?;
    ensure!(
        pool["schema_version"] == 1 && pool["block_input_sha256"] == input_sha256,
        "shared node pool input binding differs"
    );
    let admissions = AdmissionBlock::new(
        block,
        &block_input.execution_witness,
        history,
        input_sha256,
        &pool,
    )?;
    let source = String::from_utf8(input::pinned(source_path, source_sha256, 2 << 30)?)?;
    let (program, names) = circuit::compile(&source, 0)?;
    let generator = message::Generator::new(&program, &names, &source)?;
    drop(source);
    fs::create_dir(out)?;
    let mut next_owner = u64::try_from(block.body.transactions.len())?
        .checked_add(1)
        .context("reserved input owner overflow")?;
    let mut claims = Vec::new();
    let mut total_visits = BTreeMap::<String, u64>::new();
    for index in 0..block.body.transactions.len() {
        let row: Value = serde_json::from_slice(&fs::read(
            advice.join(format!("transaction-{index:02}.json")),
        )?)?;
        let resource_path = advice.join(format!("resource-advice-{index:02}.json"));
        let resource: Option<Value> = if resource_path.exists() {
            Some(serde_json::from_slice(&fs::read(resource_path)?)?)
        } else {
            None
        };
        let result = generate_message(
            &generator,
            &admissions,
            index,
            next_owner,
            &row,
            resource.as_ref(),
        );
        let execution = match result {
            Ok(execution) => execution,
            Err(error) => {
                write(
                    &out.join("failure.json"),
                    &json!({
                        "transaction_index":index,"reason":error.to_string(),
                        "complete_message_witnesses":claims.len(),"rcs_block_witness_complete":false,
                        "rcs_proof_verified":false,"full_block_accepted":false,
                    }),
                )?;
                return Err(error.into());
            }
        };
        next_owner = execution.witness.claim.final_next_owner;
        for (name, count) in &execution.report.component_visits {
            let total = total_visits.entry(name.clone()).or_default();
            *total = total
                .checked_add(u64::try_from(*count)?)
                .context("component visit sum overflow")?;
        }
        let folder = out.join(format!("message-{index:04}"));
        fs::create_dir(&folder)?;
        write(&folder.join("claim.json"), &execution.witness.claim)?;
        write(&folder.join("message-witness.json"), &execution.witness)?;
        write(&folder.join("report.json"), &execution.report)?;
        claims.push(execution.witness.claim);
        eprintln!(
            "component message {index}/{} closed",
            block.body.transactions.len()
        );
    }
    if !claims.is_empty() {
        message_batch::boundaries_many(&claims)?;
    }
    write(&out.join("claims.json"), &claims)?;
    let report = json!({"schema_version":1,"block_input_sha256":input_sha256,
        "component_source_sha256":source_sha256,"transactions":claims.len(),
        "reference_block_gas_used":block.header.gas_used,
        "reference_block_number":block.header.number,
        "reference_block_hash":format!("{:#x}",block.header.hash_slow()),
        "all_user_message_witnesses_complete":true,"component_visits":total_visits,
        "backend":"single-tiling-rs64","rcs_block_witness_complete":false,
        "remaining":"transaction admission/settlement and ordered system-message proof binding",
        "rcs_proof_verified":false,"full_block_accepted":false});
    write(&out.join("report.json"), &report)?;
    Ok(report)
}

/// Generate one complete message with the same path used by the block loop.
/// The index selects input data; allocator continuity across a batch remains
/// the caller's responsibility and is checked by the aggregate boundary.
pub fn generate_message(
    generator: &message::Generator<'_>,
    admissions: &AdmissionBlock<'_>,
    index: usize,
    initial_next_owner: u64,
    transaction: &Value,
    resources: Option<&Value>,
) -> Result<rcs::programs::evm::message_plan::MessageExecution> {
    let id = u64::try_from(index)?
        .checked_add(1)
        .context("message identity overflow")?;
    let prepared = admissions.extract(
        index,
        transaction,
        resources,
        MessageIdentity {
            run: id,
            generation: id,
            initial_clock: 1,
            input_owner: id,
            input_offset: 0,
        },
    )?;
    let job = RootEntryJob {
        admission: prepared.admission,
        initial_allocator: [27, initial_next_owner],
        old_root: prepared.provider_input.old_root,
        new_root: prepared.provider_input.new_root,
        code_images: prepared.code_images,
        // These are existing source bounds; only demanded cells are materialized.
        limits: RootLimits {
            ram_words: (1 << 21) - 1,
            stack_words: 1024,
            frame_final_clock: u64::MAX - 1,
            journal_entries: (1 << 33) - 1,
            journal_final_clock: u64::MAX - 1,
            log_words: (1 << 35) - 1,
        },
    };
    let execution = generator.generate_deferred_with_transient(
        job,
        prepared.expected,
        &prepared.provider_input,
        admissions.node_preimages(),
        native::output_v2,
        |owner, key| {
            prepared.final_auxiliary.lookup(12, owner, key)
                .map(|value| value.value)
                .map_err(|error| rcs::Error::new(
                    rcs::ErrorPath::Witness,
                    rcs::ErrorType::ProofRejected,
                    format!("final transient advice failed: {error:#}"),
                ))
        },
    )?;
    native::check_message_receipts(&execution.witness.claim)?;
    Ok(execution)
}
