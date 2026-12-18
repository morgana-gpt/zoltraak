//! Replay the same two saved actual recipes under original and fixed resolver
//! exports. No trace regathering, key, proof or native receipt is constructed.
use rcs::programs::evm::{
    circuit::{self, Gate, NamedCircuit},
    message_plan,
    message_witness::MessageWitness,
    validate,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

const OLD_SHA: &str = "7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd";
const NEW_SHA: &str = "1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421";
const PLAN_SHA: [&str; 2] = [
    "aec66ffe114c130193002a03c6354c5000a06e529f9c7086e99882d046a477b4",
    "b4b80b37b98c84a1833ec85370f3133b5db50cfe849df52716c9718fabc7dcdf",
];
const WITNESS_SHA: [&str; 2] = [
    "9e7d78e136c478ff7d9ecab6319b527e1e2dbb2573922916cae3acfcc7ef8987",
    "a25c95d042a71d5fbdb1f14eb311cf304c0e603a6ce5a29369d5d7e0d4ad630f",
];
const TARGET: usize = 301;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

fn require(condition: bool, reason: &str) -> Outcome<()> {
    if condition {
        Ok(())
    } else {
        Err(reason.into())
    }
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn read(path: &PathBuf, expected: &str) -> Outcome<Vec<u8>> {
    let bytes = fs::read(path)?;
    require(
        digest(&bytes) == expected,
        &format!("pinned input differs: {}", path.display()),
    )?;
    Ok(bytes)
}
fn same_gate(a: &Gate, b: &Gate) -> bool {
    match (a, b) {
        (Gate::Constant { value: a }, Gate::Constant { value: b }) => a == b,
        (Gate::Xor { left: a, right: b }, Gate::Xor { left: c, right: d })
        | (Gate::And { left: a, right: b }, Gate::And { left: c, right: d }) => a == c && b == d,
        _ => false,
    }
}

/// Compare typed original descriptors, not two memory-heavy generic JSON trees.
/// All interface fields are exact even for301; only its internal net may change.
fn raw_contract(old: &[u8], new: &[u8]) -> Outcome<Value> {
    let a: Vec<NamedCircuit> = serde_json::from_slice(old)?;
    let b: Vec<NamedCircuit> = serde_json::from_slice(new)?;
    require(
        a.len() == 855 && b.len() == 855,
        "raw source population differs",
    )?;
    let mut changed = vec![];
    for (id, (a, b)) in a.iter().zip(&b).enumerate() {
        require(
            a.name == b.name
                && a.circuit.input_bits == b.circuit.input_bits
                && a.zero_inputs == b.zero_inputs
                && a.zero_outputs == b.zero_outputs
                && a.sends == b.sends
                && a.receives == b.receives
                && a.returns == b.returns
                && a.circuit.outputs.len() == b.circuit.outputs.len()
                && a.calls.len() == b.calls.len(),
            &format!("raw name/order/ABI changed at{id}"),
        )?;
        for (left, right) in a.calls.iter().zip(&b.calls) {
            require(
                left.callee == right.callee
                    && left.arguments == right.arguments
                    && left.results == right.results,
                &format!("raw callee interface changed at{id}"),
            )?;
        }
        let same = a.circuit.outputs == b.circuit.outputs
            && a.circuit.gates.len() == b.circuit.gates.len()
            && a.circuit
                .gates
                .iter()
                .zip(&b.circuit.gates)
                .all(|(a, b)| same_gate(a, b));
        if !same {
            changed.push(id);
        }
    }
    require(
        changed == [TARGET] && a[TARGET].name == "call_resolve_target",
        "raw changes are not confined to original resolver301",
    )?;
    Ok(
        json!({"raw_components":855,"changed_raw_ids":changed,"same_all_raw_interfaces":true,
        "unchanged_raw_records_exact_typed_equality":854,
        "target_name":a[TARGET].name,"target_input_words":a[TARGET].circuit.input_bits/64,
        "target_output_words":a[TARGET].circuit.outputs.len()/64}),
    )
}

fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    require(
        args.len() == 7,
        "OLD_SOURCE NEW_SOURCE TX0_PLAN TX0_CLOSED_WITNESS TX2_PLAN TX2_CLOSED_WITNESS FRESH_OUTPUT",
    )?;
    let output = &args[6];
    require(!output.exists(), "fresh resolver replay output required")?;
    let old_bytes = read(&args[0], OLD_SHA)?;
    let new_bytes = read(&args[1], NEW_SHA)?;
    eprintln!("stage: exact855 raw descriptor/ABI audit");
    let raw = raw_contract(&old_bytes, &new_bytes)?;
    eprintln!("stage: compile old7dd and new1ed separately with the same frozen compiler");
    let (old, names) = circuit::compile(std::str::from_utf8(&old_bytes)?, 0)?;
    let (new, new_names) = circuit::compile(std::str::from_utf8(&new_bytes)?, 0)?;
    require(
        names.len() == 897
            && names == new_names
            && names[TARGET] == "call_resolve_target"
            && old.source.version == new.source.version
            && old.source.entry == new.source.entry
            && old.source.components.len() == 897
            && new.source.components.len() == 897,
        "compiled name/ID/population/version/entry directory changed",
    )?;
    let changed = (0..897)
        .filter(|&id| old.source.components[id] != new.source.components[id])
        .collect::<Vec<_>>();
    require(
        changed.iter().all(|&id| id == TARGET),
        "compiled component outside301 changed",
    )?;
    let target = json!({"id":TARGET,"name":names[TARGET],"compiled_changed_ids":changed,
        "old_frame_words":old.source.components[TARGET].witness_words,
        "new_frame_words":new.source.components[TARGET].witness_words,
        "old_component_sha256":digest(&serde_json::to_vec(&old.source.components[TARGET])?),
        "new_component_sha256":digest(&serde_json::to_vec(&new.source.components[TARGET])?),
        "other896_compiled_components_exact":true,"rust_tail_855_through896_exact":true});
    drop(old_bytes);
    drop(new_bytes);
    fs::create_dir(output)?;
    let mut reports = vec![];
    for (slot, &index) in [0usize, 2].iter().enumerate() {
        eprintln!("stage: tx{index} unchanged saved recipe replay under both exports");
        let plan_bytes = read(&args[2 + 2 * slot], PLAN_SHA[slot])?;
        let reference_bytes = read(&args[3 + 2 * slot], WITNESS_SHA[slot])?;
        let reference: MessageWitness = serde_json::from_slice(&reference_bytes)?;
        let reference_claim = serde_json::to_value(&reference.claim)?;
        let plan: message_plan::MessagePlan = serde_json::from_slice(&plan_bytes)?;
        require(
            serde_json::to_value(&plan.claim)? == reference_claim
                && reference.claim.native_receipts.is_empty(),
            "saved recipe/reference claim/native scope differs",
        )?;
        let old_execution = message_plan::execute(&old, &names, plan)?;
        require(
            old_execution.witness.frames == reference.frames
                && serde_json::to_value(&old_execution.witness.claim)? == reference_claim
                && old_execution.report.pending_native_checks == 0,
            "old deterministic replay/reference physical witness or closure differs",
        )?;
        drop(reference);
        drop(reference_bytes);
        let new_plan: message_plan::MessagePlan = serde_json::from_slice(&plan_bytes)?;
        let new_execution = message_plan::execute(&new, &new_names, new_plan)?;
        require(
            serde_json::to_value(&new_execution.witness.claim)? == reference_claim
                && new_execution.witness.claim.native_receipts.is_empty()
                && new_execution.report.pending_native_checks == 0,
            "new replay changed typed claim or native scope",
        )?;
        let old_counts = old_execution
            .witness
            .frames
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>();
        let new_counts = new_execution
            .witness
            .frames
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>();
        require(
            old_counts.len() == 897 && old_counts == new_counts && old_counts[TARGET] > 0,
            "actual replay counts changed or resolver301 was not exercised",
        )?;
        require(
            (0..897).all(|id| {
                id == TARGET || old_execution.witness.frames[id] == new_execution.witness.frames[id]
            }),
            "unchanged compiled component's regenerated physical frame changed",
        )?;
        let old_messages = validate::word_messages(&old.source, &old_execution.witness.frames)?;
        let new_messages = validate::word_messages(&new.source, &new_execution.witness.frames)?;
        require(
            old_messages.sends == new_messages.sends
                && old_messages.receives == new_messages.receives,
            "ordered resource/call tuples changed",
        )?;
        let folder = output.join(format!("tx{index:02}"));
        fs::create_dir(&folder)?;
        fs::write(
            folder.join("old-message-witness.json"),
            serde_json::to_vec(&old_execution.witness)?,
        )?;
        fs::write(
            folder.join("new-message-witness.json"),
            serde_json::to_vec(&new_execution.witness)?,
        )?;
        fs::write(
            folder.join("old-validation.json"),
            serde_json::to_vec_pretty(&old_execution.report)?,
        )?;
        fs::write(
            folder.join("new-validation.json"),
            serde_json::to_vec_pretty(&new_execution.report)?,
        )?;
        reports.push(json!({"transaction_index":index,"plan_sha256":PLAN_SHA[slot],
            "reference_witness_sha256":WITNESS_SHA[slot],"source_counts":old_counts,
            "source_visits":new_execution.report.total_visits,
            "old_source_words":old_execution.report.witness_words,
            "new_source_words":new_execution.report.witness_words,
            "old_replay_physical_frames_equal_reference":true,"same_typed_claim":true,
            "same_source_counts":true,"same_ordered_resource_call_tuples":true,
            "same_other896_physical_frames":true,
            "target_physical_frames_equal":old_execution.witness.frames[TARGET]==new_execution.witness.frames[TARGET],
            "resolver_visits":new_counts[TARGET],"closed_message_under_both_sources":true,
            "allocator_range":[new_execution.witness.claim.initial_next_owner,new_execution.witness.claim.final_next_owner],
            "native_receipts":0,"pending_native_checks":0}));
    }
    let report = json!({"scope":"separate deterministic replay regressions of historical actual tx0 and tx2 admitted-message cuts under the fixed resolver; not an aggregate execution or block proof",
        "old_source_sha256":OLD_SHA,"new_source_sha256":NEW_SHA,"raw_contract":raw,
        "compiled_contract":target,"messages":reports,"completed":true,
        "physical_witnesses_regenerated":true,"trace_regathered":false,"key_constructed":false,
        "proof_executed":false,"full_transaction_validity":false,"full_block_validity":false,
        "osaka_validity":false,"empty_code_path_exercised":false});
    fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!(
        "{}",
        json!({"completed":true,"transaction_indices":[0,2],"output":output,"no_proof":true})
    );
    Ok(())
}
