//! One proof of consecutive actual admitted-message cuts0/1 under the fixed
//! restricted-Shanghai898 source. Fees/prepayment between cuts remain outer.
#[path = "message_claim.rs"]
mod message_claim;
use rcs::{
    Verifier,
    programs::evm::{
        circuit::{self, Gate, NamedCircuit},
        ecrecover, message_batch, message_plan, message_proof, restricted_shanghai,
    },
    verifier::{BooleanBackend, Profile, pack_frames},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, time::Instant};

const BASE_SHA: &str = "1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421";
const WORKER_SHA: &str = "c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff";
const BOUNDARIES_SHA: &str = "28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d";
const PLAN_SHA: [&str; 2] = [
    "aec66ffe114c130193002a03c6354c5000a06e529f9c7086e99882d046a477b4",
    "621a0b8cf5cf5a5bdd1864bac3f867e3788618c85e930e290d453cad4fece63c",
];
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn require(ok: bool, reason: &str) -> Outcome<()> {
    if ok { Ok(()) } else { Err(reason.into()) }
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn read(path: &str, expected: &str) -> Outcome<Vec<u8>> {
    let bytes = fs::read(path)?;
    require(
        digest(&bytes) == expected,
        &format!("pinned input differs: {path}"),
    )?;
    Ok(bytes)
}
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn returns(a: &NamedCircuit) -> usize {
    a.returns
        .unwrap_or(if a.sends.is_empty() && a.receives.is_empty() {
            a.circuit.outputs.len() / 64
        } else {
            0
        })
}
fn same_gate(a: &Gate, b: &Gate) -> bool {
    match (a, b) {
        (Gate::Constant { value: a }, Gate::Constant { value: b }) => a == b,
        (Gate::Xor { left: a, right: b }, Gate::Xor { left: c, right: d })
        | (Gate::And { left: a, right: b }, Gate::And { left: c, right: d }) => a == c && b == d,
        _ => false,
    }
}

/// The reviewed hash is an independent operator/key-policy input, not a value
/// inferred from a private witness or a self-asserted manifest acceptance bit.
fn manifest_contract(manifest: &Value, guarded_sha: &str) -> Outcome<()> {
    require(
        guarded_sha.len() == 64
            && guarded_sha
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "reviewed guarded SHA must be64 lowercase hex digits",
    )?;
    require(
        manifest["schema_version"] == 1
            && manifest["profile"] == "restricted Shanghai overlap v1; not general Shanghai"
            && manifest["original_json_sha256"] == BASE_SHA
            && manifest["restricted_json_sha256"] == guarded_sha
            && manifest["original_lean_definitions"] == 855
            && manifest["historical_linked_definitions"] == 897
            && manifest["appended_worker_index"] == 897
            && manifest["appended_worker_name"] == ecrecover::SUCCESS_COMPONENT
            && manifest["requires_compiler_entrypoint"] == "circuit::compile_with_appended_workers"
            && manifest["original_ids_ports_calls_return_arities_preserved"] == true
            && manifest["unguarded_original_records_canonical_byte_identical"] == true
            && manifest["forbidden_dispatch_bytes"]
                == json!([30, 73, 74, 92, 93, 94, 240, 245, 255])
            && manifest["root_call_stages"] == json!([0, 2, 7, 8, 10])
            && manifest["excluded_ordinary_low_addresses"]
                == json!([10, 11, 12, 13, 14, 15, 16, 17, 256]),
        "reviewed guard manifest is not the fixed1ed historical overlap contract",
    )
}

fn raw_contract(base: &[u8], guarded: &[u8]) -> Outcome<Value> {
    let old: Vec<NamedCircuit> = serde_json::from_slice(base)?;
    let new: Vec<NamedCircuit> = serde_json::from_slice(guarded)?;
    require(
        old.len() == 855 && new.len() == 855,
        "guarded raw population differs",
    )?;
    let mut guards = 0;
    for (a, b) in old.iter().zip(&new) {
        require(
            a.name == b.name
                && a.zero_inputs == b.zero_inputs
                && a.sends == b.sends
                && a.receives == b.receives
                && a.circuit.input_bits == b.circuit.input_bits
                && a.calls.len() == b.calls.len(),
            "raw name/input/port/call ABI changed",
        )?;
        require(
            a.circuit.gates.len() <= b.circuit.gates.len()
                && a.circuit
                    .gates
                    .iter()
                    .zip(&b.circuit.gates)
                    .all(|(a, b)| same_gate(a, b))
                && b.circuit.outputs.starts_with(&a.circuit.outputs)
                && b.zero_outputs.starts_with(&a.zero_outputs)
                && returns(a) == returns(b),
            "original raw gate/output/zero/return prefix changed",
        )?;
        for (a, b) in a.calls.iter().zip(&b.calls) {
            require(
                a.callee == b.callee && a.arguments == b.arguments && a.results == b.results,
                "raw call arguments/results changed",
            )?;
        }
        for &bit in &b.zero_outputs[a.zero_outputs.len()..] {
            require(
                bit >= a.circuit.outputs.len() && bit < b.circuit.outputs.len() && bit % 64 == 0,
                "new zero constraint is not an appended guard word",
            )?;
        }
        guards += b.zero_outputs.len() - a.zero_outputs.len();
    }
    Ok(
        json!({"raw_records":855,"all_original_raw_prefixes_interfaces_preserved":true,"appended_guard_words":guards}),
    )
}

fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    require(
        args.len() == 9,
        "FIXED_BASE GUARDED_JSON REVIEWED_GUARDED_SHA WORKER_JSON GUARD_MANIFEST BOUNDARIES RAW_PLAN0 RAW_PLAN1 FRESH_OUTPUT",
    )?;
    let output = PathBuf::from(&args[8]);
    require(!output.exists(), "fresh prefix proof output required")?;
    let guarded_sha = &args[2];
    let manifest_bytes = fs::read(&args[4])?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)?;
    manifest_contract(&manifest, guarded_sha)?;
    let base = read(&args[0], BASE_SHA)?;
    let guarded = read(&args[1], guarded_sha)?;
    let worker = read(&args[3], WORKER_SHA)?;
    let boundaries_bytes = read(&args[5], BOUNDARIES_SHA)?;
    let boundaries: Value = serde_json::from_slice(&boundaries_bytes)?;
    eprintln!("stage: fixed-base raw ABI and separate base/guarded source compilation");
    let raw = raw_contract(&base, &guarded)?;
    require(
        raw["appended_guard_words"]
            .as_u64()
            .is_some_and(|count| count > 0)
            && raw["appended_guard_words"] == manifest["added_guard_words"],
        "actual appended guards differ from the reviewed manifest",
    )?;
    let compile = Instant::now();
    let (old, old_names) = circuit::compile(std::str::from_utf8(&base)?, 0)?;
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
        "stable original IDs/names/worker placement changed",
    )?;
    for id in 855..897 {
        require(
            old.source.components[id] == program.source.components[id],
            "original42 Rust tail changed",
        )?;
    }
    let tail = restricted_shanghai::audit_rust_tail(&program.source, &names)?;
    let compile_ms = ms(compile);
    drop(old);
    drop(base);
    drop(guarded);
    drop(worker);
    fs::create_dir(&output)?;
    let mut witnesses = vec![];
    let mut replay_reports = vec![];
    for index in 0..2 {
        let plan_bytes = read(&args[6 + index], PLAN_SHA[index])?;
        let plan: message_plan::MessagePlan = serde_json::from_slice(&plan_bytes)?;
        let initial = [1, 295][index];
        let final_owner = [295, 532][index];
        require(
            plan.claim.initial_next_owner == initial
                && plan.claim.final_next_owner == final_owner
                && plan.claim.native_receipts.is_empty(),
            "actual prefix allocator/native scope differs",
        )?;
        let admission = serde_json::from_value(serde_json::to_value(&plan.claim.admission)?)?;
        let independent = message_claim::assemble(
            &boundaries,
            index,
            admission,
            &[27, initial],
            &[27, final_owner],
            vec![],
        )?;
        require(
            serde_json::to_value(&plan.claim)? == serde_json::to_value(&independent)?,
            "raw recipe claim differs from independent indexed P/Q cut",
        )?;
        eprintln!("stage: regenerate actual tx{index} guarded898 frames from unchanged raw recipe");
        let replay = Instant::now();
        let execution = message_plan::execute(&program, &names, plan)?;
        let replay_ms = ms(replay);
        require(
            execution.report.pending_native_checks == 0
                && execution.witness.claim.native_receipts.is_empty()
                && execution.witness.frames.len() == 898
                && execution.witness.frames[897].is_empty(),
            "prefix invented native receipts/visits",
        )?;
        // These typed witnesses are freshly generated under the guarded key's
        // source layout. No saved physical witness is an input to this driver.
        let folder = output.join(format!("tx{index:02}"));
        fs::create_dir(&folder)?;
        fs::write(
            folder.join("message-witness.json"),
            serde_json::to_vec(&execution.witness)?,
        )?;
        fs::write(
            folder.join("validation.json"),
            serde_json::to_vec_pretty(&execution.report)?,
        )?;
        replay_reports.push(
            json!({"transaction_index":index,"plan_sha256":PLAN_SHA[index],"replay_ms":replay_ms,
            "independent_claim":independent,"validation":execution.report}),
        );
        witnesses.push(execution.witness);
    }
    let counts = witnesses
        .iter()
        .map(|witness| {
            witness
                .frames
                .iter()
                .map(|frames| u32::try_from(frames.len()))
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let counts_sum = message_batch::sum_counts(&counts, 898)?;
    let prepare = Instant::now();
    let prepared = message_proof::prepare_many(program, &names, witnesses)?;
    let prepare_ms = ms(prepare);
    require(
        prepared.bridge.original_components() == 898
            && prepared.bridge.source().components.len() == 912
            && prepared.statement.counts[..898] == counts_sum[..]
            && prepared.statement.counts[898] == 1
            && prepared.statement.counts[897] == 0
            && prepared.validation.messages.len() == 2
            && prepared.validation.pending_native_checks == 0
            && prepared
                .bridge
                .transport_names()
                .any(|name| name == "native_receipt_v1"),
        "native-aware one-entry bridge contract differs",
    )?;
    let allocator = prepared
        .statement
        .read_once
        .iter()
        .filter(|r| r.len() > 2 && r[1] == 27)
        .collect::<Vec<_>>();
    require(
        allocator.len() == 2
            && allocator.iter().any(|r| r[0] == 0 && r[2] == 1)
            && allocator.iter().any(|r| r[0] == 1 && r[2] == 532),
        "middle allocator authority exposed or global stream reset",
    )?;
    let profile = Profile {
        boolean: BooleanBackend::Rs64,
        ..Profile::default()
    };
    eprintln!("stage: one fixed key, genuine combined pack/prove/verify");
    let build = Instant::now();
    let key = Verifier::from_rcs(prepared.bridge.source(), profile)?;
    let key_ms = ms(build);
    let producer = Instant::now();
    let pack = Instant::now();
    let (header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
    let packed_words = words.len();
    let pack_ms = ms(pack);
    let prove = Instant::now();
    let proof = key.prove_owned(&prepared.statement, &header, words)?;
    let prove_ms = ms(prove);
    let producer_ms = ms(producer);
    let verify = Instant::now();
    require(
        key.verify(&prepared.statement, &header, &proof),
        "actual guarded prefix pair proof rejected",
    )?;
    let verify_ms = ms(verify);
    let mut changed = prepared.statement.clone();
    let row = changed
        .read_once
        .iter_mut()
        .find(|r| {
            r.len() > 4 && r[0] == 1 && r[1] == 95 && r[2] == prepared.claims[1].admission.run
        })
        .ok_or("second public summary missing")?;
    row[4] ^= 1;
    require(
        !key.verify(&changed, &header, &proof),
        "changed second public gas claim accepted",
    )?;
    let mut report = json!({"scope":"one guarded old-Rs64 proof of consecutive historical admitted-message cuts P0/Q0 and P1/Q1; no intervening fee/prepayment proof",
        "transaction_indices":[0,1],"allocator_chain":[1,295,532],"intermediate_allocator_external":false,
        "base_sha256":BASE_SHA,"guarded_sha256":guarded_sha,"worker_sha256":WORKER_SHA,
        "guard_manifest_sha256":digest(&manifest_bytes),"boundaries_sha256":BOUNDARIES_SHA,
        "raw_abi":raw,"rust_tail":tail,"replays":replay_reports,
        "source_components":898,"bridge_components":912,"one_entry_count":1,
        "ecrecover_worker_visits":0,"native_receipts":0,"pending_native_checks":0,
        "profile":profile,"program_id":format!("{:?}",key.program_id()),"source_counts":counts_sum});
    report.as_object_mut().unwrap().extend(json!({"accepted":true,"changed_second_public_summary_rejected":true,
        "physical_frames_regenerated":true,"old_physical_frames_loaded":false,"trace_regathered":false,
        "packed_words":packed_words,"proof_bytes":proof.len(),"proof_sha256":digest(&proof),
        "timing_ms":{"compile":compile_ms,"prepare_many":prepare_ms,"key":key_ms,"pack":pack_ms,
            "prove_after_pack":prove_ms,"producer":producer_ms,"verify":verify_ms},
        "timing_scope":"single correctness gate only; no throughput or full-block extrapolation",
        "between_cut_fees_prepayment_verified":false,"full_transaction_validity":false,
        "full_block_validity":false,"osaka_validity":false,
        "source_visits":prepared.validation.messages.iter().map(|m|m.total_visits).sum::<usize>(),
        "source_words":prepared.validation.messages.iter().map(|m|m.witness_words).sum::<usize>()
    }).as_object().unwrap().clone());
    for (name, value) in [
        ("report.json", report),
        (
            "aggregate-validation.json",
            serde_json::to_value(&prepared.validation)?,
        ),
        ("statement.json", serde_json::to_value(&prepared.statement)?),
        ("header.json", serde_json::to_value(&header)?),
    ] {
        fs::write(output.join(name), serde_json::to_vec_pretty(&value)?)?;
    }
    fs::write(output.join("proof.bin"), proof)?;
    println!(
        "{}",
        json!({"accepted":true,"transaction_indices":[0,1],"output":output})
    );
    Ok(())
}
