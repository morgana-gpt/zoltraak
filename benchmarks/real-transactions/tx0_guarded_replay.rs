//! Regenerate the saved closed actual tx0 recipe under the guarded898 source.
//! No interpreter/regather, key construction, proof or native recovery runs here.
use rcs::programs::evm::circuit::{Gate, NamedCircuit};
use rcs::programs::evm::{
    circuit, ecrecover, message_plan, message_proof,
    message_witness::{self, MessageClaim, MessageWitness},
    restricted_shanghai, validate,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

const ORIGINAL_SHA: &str = "7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd";
const GUARDED_SHA: &str = "4d4e74b5cec637619254891e5859ab799300b9a2214a165d6dde1378c56dcb4e";
const WORKER_SHA: &str = "c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff";
const PLAN_SHA: &str = "aec66ffe114c130193002a03c6354c5000a06e529f9c7086e99882d046a477b4";
const WITNESS_SHA: &str = "9e7d78e136c478ff7d9ecab6319b527e1e2dbb2573922916cae3acfcc7ef8987";

type AnyResult<T> = Result<T, Box<dyn std::error::Error>>;
fn require(condition: bool, message: &str) -> AnyResult<()> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn read(path: &PathBuf, expected: &str) -> AnyResult<Vec<u8>> {
    let bytes = fs::read(path)?;
    require(
        digest(&bytes) == expected,
        &format!("pinned input hash mismatch: {}", path.display()),
    )?;
    Ok(bytes)
}
fn returns(record: &NamedCircuit) -> usize {
    record
        .returns
        .unwrap_or(if record.sends.is_empty() && record.receives.is_empty() {
            record.circuit.outputs.len() / 64
        } else {
            0
        })
}

/// This rechecks raw ABI/prefix preservation. The previously checked full
/// compiled row/port correspondence belongs to these exact pinned source hashes.
fn check_raw_abis(original: &[u8], guarded: &[u8]) -> AnyResult<Value> {
    // Typed gates avoid two very large generic JSON object trees.
    let old: Vec<NamedCircuit> = serde_json::from_slice(original)?;
    let new: Vec<NamedCircuit> = serde_json::from_slice(guarded)?;
    require(
        old.len() == 855 && new.len() == 855,
        "guarded raw population is not855",
    )?;
    let mut added_guard_outputs = 0usize;
    for (a, b) in old.iter().zip(&new) {
        require(
            a.name == b.name
                && a.zero_inputs == b.zero_inputs
                && a.sends == b.sends
                && a.receives == b.receives
                && a.circuit.input_bits == b.circuit.input_bits,
            "raw name/input/zero-input/port interface changed",
        )?;
        require(
            a.circuit.gates.len() <= b.circuit.gates.len(),
            "original raw gate prefix shortened",
        )?;
        for (left, right) in a.circuit.gates.iter().zip(&b.circuit.gates) {
            let same = match (left, right) {
                (Gate::Constant { value: a }, Gate::Constant { value: b }) => a == b,
                (Gate::Xor { left: a, right: b }, Gate::Xor { left: c, right: d })
                | (Gate::And { left: a, right: b }, Gate::And { left: c, right: d }) => {
                    a == c && b == d
                }
                _ => false,
            };
            require(same, "original raw gate changed")?;
        }
        require(
            b.circuit.outputs.starts_with(&a.circuit.outputs),
            "original raw output prefix changed",
        )?;
        require(a.calls.len() == b.calls.len(), "raw call count changed")?;
        for (left, right) in a.calls.iter().zip(&b.calls) {
            require(
                left.callee == right.callee
                    && left.arguments == right.arguments
                    && left.results == right.results,
                "raw pure call ABI changed",
            )?;
        }
        let (old_zero, new_zero) = (&a.zero_outputs, &b.zero_outputs);
        require(
            new_zero.starts_with(old_zero),
            "original zero-output prefix changed",
        )?;
        let old_outputs = a.circuit.outputs.len();
        let new_outputs = b.circuit.outputs.len();
        for &bit in &new_zero[old_zero.len()..] {
            require(
                bit >= old_outputs && bit < new_outputs && bit % 64 == 0,
                "new zero constraint is not an appended guard output",
            )?;
        }
        require(
            returns(a) == returns(b),
            "pure logical return prefix changed",
        )?;
        added_guard_outputs += new_zero.len() - old_zero.len();
    }
    Ok(
        json!({"raw_records":855,"raw_input_gate_output_zero_port_call_return_prefixes_preserved":true,
        "added_guard_output_bits":added_guard_outputs,
        "compiled_correspondence_scope":"reuse hash-pinned checked source certificate; no new compiled-coordinate equality claim"}),
    )
}

fn main() -> AnyResult<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    require(
        args.len() == 6,
        "ORIGINAL_JSON GUARDED_JSON WORKER_JSON RAW_PLAN CLOSED_OLD_WITNESS FRESH_OUTPUT",
    )?;
    let output = &args[5];
    require(!output.exists(), "guarded replay output must be fresh")?;
    let original = read(&args[0], ORIGINAL_SHA)?;
    let guarded = read(&args[1], GUARDED_SHA)?;
    let worker = read(&args[2], WORKER_SHA)?;
    let plan_bytes = read(&args[3], PLAN_SHA)?;
    let witness_bytes = read(&args[4], WITNESS_SHA)?;
    let raw_abi = check_raw_abis(&original, &guarded)?;
    let plan: message_plan::MessagePlan = serde_json::from_slice(&plan_bytes)?;
    require(
        plan.claim.native_receipts.is_empty(),
        "actual tx0 plan must contain no native receipts",
    )?;
    let reference: MessageWitness = serde_json::from_slice(&witness_bytes)?;
    let reference_claim = serde_json::to_value(&reference.claim)?;
    require(
        serde_json::to_value(&plan.claim)? == reference_claim,
        "saved plan/closed witness claims differ",
    )?;
    let reference_counts: Vec<_> = reference.frames.iter().map(Vec::len).collect();

    eprintln!("stage: compile pinned original and guarded898 with appended worker");
    let (old, old_names) = circuit::compile(std::str::from_utf8(&original)?, 0)?;
    let (program, names) = circuit::compile_with_appended_workers(
        std::str::from_utf8(&guarded)?,
        0,
        std::str::from_utf8(&worker)?,
    )?;
    require(
        old_names.len() == 897
            && names.len() == 898
            && old_names.as_slice() == &names[..897]
            && names[897] == ecrecover::SUCCESS_COMPONENT,
        "original IDs/names or appended worker placement changed",
    )?;
    for id in 855..897 {
        require(
            old.source.components[id] == program.source.components[id],
            "original Rust tail changed",
        )?;
    }
    let tail = restricted_shanghai::audit_rust_tail(&program.source, &names)?;
    let reference_validation =
        message_witness::validate(&old, &old_names, &reference.claim, &reference.frames)?;
    require(
        reference_validation.pending_native_checks == 0,
        "original tx0 witness claims native checks",
    )?;
    let reference_messages = validate::word_messages(&old.source, &reference.frames)?;
    drop(reference);
    drop(old);
    drop(original);
    drop(guarded);
    drop(worker);

    eprintln!("stage: replay unchanged saved raw recipe, validate complete guarded message");
    let execution = message_plan::execute(&program, &names, plan)?;
    require(
        execution.report.pending_native_checks == 0
            && execution.witness.claim.native_receipts.is_empty()
            && execution.witness.frames[897].is_empty(),
        "tx0 replay invented a native visit/receipt",
    )?;
    require(
        serde_json::to_value(&execution.witness.claim)? == reference_claim,
        "guarded replay changed the independent typed claim",
    )?;
    let counts: Vec<_> = execution.witness.frames.iter().map(Vec::len).collect();
    require(
        &counts[..897] == reference_counts.as_slice() && counts[897] == 0,
        "guarded replay changed original visit counts",
    )?;
    let messages = validate::word_messages(&program.source, &execution.witness.frames)?;
    require(
        messages.sends == reference_messages.sends
            && messages.receives == reference_messages.receives,
        "guarded replay changed original resource/call tuples or their instance order",
    )?;
    drop(messages);
    drop(reference_messages);

    // Actual validator rejections, not false-proof or native-crypto claims.
    let mut bad = reference_claim.clone();
    bad["expected"]["summary"]["unused_gas"] =
        json!(execution.witness.claim.expected.summary.unused_gas ^ 1);
    let bad: MessageClaim = serde_json::from_value(bad)?;
    require(
        message_witness::validate(&program, &names, &bad, &execution.witness.frames).is_err(),
        "changed unused-gas claim was accepted",
    )?;
    let mut bad = reference_claim.clone();
    let hash = bad["expected"]["events"][0]["data_hash"][0]
        .as_u64()
        .ok_or("missing actual first event hash")?;
    bad["expected"]["events"][0]["data_hash"][0] = json!(hash ^ 1);
    let bad: MessageClaim = serde_json::from_value(bad)?;
    require(
        message_witness::validate(&program, &names, &bad, &execution.witness.frames).is_err(),
        "changed log hash claim was accepted",
    )?;

    let compiled_source_sha = digest(&serde_json::to_vec(&program.source)?);
    let full_witness = serde_json::to_vec(&execution.witness)?;
    let original_report = execution.report;
    let prepared = message_proof::prepare(program, &names, execution.witness)?;
    require(
        prepared.bridge.original_components() == 898
            && prepared.bridge.source().components.len() == 912
            && prepared
                .bridge
                .transport_names()
                .any(|name| name == "native_receipt_v1")
            && prepared.statement.counts[898] == 1
            && prepared.validation.pending_native_checks == 0,
        "native-aware fixed public bridge/schema/entry audit differs",
    )?;
    let bridge_source_sha = digest(&serde_json::to_vec(prepared.bridge.source())?);
    fs::create_dir(output)?;
    fs::write(output.join("message-witness.json"), &full_witness)?;
    fs::write(
        output.join("validation.json"),
        serde_json::to_vec_pretty(&prepared.validation)?,
    )?;
    fs::write(
        output.join("statement.json"),
        serde_json::to_vec_pretty(&prepared.statement)?,
    )?;
    let report = json!({"scope":"actual closed tx0 admitted-message replay under the fixed restricted-Shanghai898 source; no new key/proof or full transaction/block validation",
        "input_sha256":{"original":ORIGINAL_SHA,"guarded":GUARDED_SHA,"worker":WORKER_SHA,"raw_plan":PLAN_SHA,"closed_original_witness":WITNESS_SHA},
        "source_components":898,"stable_original_ids_names":897,"native_worker_id":897,
        "rust_tail":tail,"raw_abi":raw_abi,"source_compiled_sha256":compiled_source_sha,
        "bridge_source_sha256":bridge_source_sha,"bridge_components":912,"bridge_entry_count":1,
        "native_aware_public_schema":true,"native_visits":0,"native_receipts":0,"pending_native_checks":0,
        "same_typed_claim":true,"same_original_counts":true,"same_ordered_resource_and_call_tuples":true,
        "physical_frames_regenerated":true,"physical_frame_equality_claimed":false,
        "source_counts":counts,"source_visits":original_report.total_visits,
        "source_witness_words":original_report.witness_words,"closed_message":true,
        "message_witness_sha256":digest(&full_witness),"raw_recipe_regathered":false,
        "validator_negative_controls":["changed unused gas rejected","changed log data hash rejected"],
        "key_constructed":false,"proof_executed":false,"full_transaction_validity":false,"full_block_validity":false});
    fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!(
        "{}",
        json!({"closed_message":true,"source_components":898,"output":output,"no_proof":true})
    );
    Ok(())
}
