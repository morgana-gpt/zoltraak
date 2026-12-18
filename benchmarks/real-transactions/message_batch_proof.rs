//! One old-single-tiling Rs64 proof of actual saved message witnesses0..29.
//! Independent admission, fees, system transitions and native recovery remain outer.
#[path = "message_batch_metrics.rs"]
mod message_batch_metrics;
#[path = "message_claim.rs"]
mod message_claim;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use rcs::{
    Verifier,
    programs::evm::{
        circuit::{self, Gate, NamedCircuit},
        ecrecover, message_batch, message_proof, message_witness, restricted_shanghai,
        visit_geometry::{PreparedGeometry, Scan},
    },
    verifier::{BooleanBackend, Header, Profile, pack_frames},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, time::Instant};

const BASE_SHA: &str = "1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421";
const WORKER_SHA: &str = "c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff";
const BOUNDARIES_SHA: &str = "28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d";
const GUARDED_SHA: &str = "b97ccaaf7919986f81a8808a50f5c40df53d86291fb5ca93d2bd71ecb70b7322";
const GUARD_MANIFEST_SHA: &str = "ed630852f5ca4dcf9fb1fb47e34dbe61ce4e4ddc02365be2640e9c16e28c469f";
const PROGRAM_ID: &str = "Digest([177, 114, 169, 47, 4, 205, 143, 182, 68, 234, 231, 107, 82, 72, 192, 123, 186, 43, 219, 75, 99, 88, 108, 40, 206, 187, 13, 151, 27, 199, 217, 245])";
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
fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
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
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    let benchmark = args.first().is_some_and(|arg| arg == "--benchmark");
    if benchmark {
        args.remove(0);
    }
    require(
        args.len() == 8,
        "[--benchmark] FIXED_BASE GUARDED_JSON WORKER_JSON GUARD_MANIFEST BOUNDARIES WG_BATCH_MANIFEST WG_BATCH_MANIFEST_SHA FRESH_OUTPUT",
    )?;
    let output = PathBuf::from(&args[7]);
    require(!output.exists(), "fresh aggregate proof output required")?;
    let base = read(&args[0], BASE_SHA)?;
    let guarded = read(&args[1], GUARDED_SHA)?;
    let worker = read(&args[2], WORKER_SHA)?;
    let manifest_bytes = read(&args[3], GUARD_MANIFEST_SHA)?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)?;
    manifest_contract(&manifest, GUARDED_SHA)?;
    let boundaries_bytes = read(&args[4], BOUNDARIES_SHA)?;
    let boundaries: Value = serde_json::from_slice(&boundaries_bytes)?;
    let batch_bytes = read(&args[5], &args[6])?;
    let batch: Value = serde_json::from_slice(&batch_bytes)?;
    require(
        batch["schema_version"] == 1
            && batch["status"] == "passed"
            && batch["all_children_reaped"] == true
            && batch["messages"] == 30
            && batch["compile_count"] == 1
            && batch["initial_allocator"] == 1
            && batch["source"]["sha256"] == GUARDED_SHA
            && batch["appended_worker"]["sha256"] == WORKER_SHA
            && batch["guard_manifest"]["sha256"] == GUARD_MANIFEST_SHA,
        "WG batch manifest is outside the reviewed actual898 population/key",
    )?;
    let completed = batch["completed"]
        .as_array()
        .ok_or("WG completed directory missing")?;
    require(
        completed.len() == 30,
        "actual message witness directory must cover0..29",
    )?;
    eprintln!("stage: fixed-base raw ABI/prefix audit and source compilation");
    let raw = raw_contract(&base, &guarded)?;
    require(
        raw["appended_guard_words"].as_u64().is_some_and(|n| n > 0)
            && raw["appended_guard_words"] == manifest["added_guard_words"],
        "actual raw guards differ from reviewed source manifest",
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
        "actual original source IDs or appended worker placement changed",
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
    let load = Instant::now();
    let mut witnesses = vec![];
    let mut counts = vec![];
    let mut allocator_chain = vec![1u64];
    let mut provenance = vec![];
    let mut receipts = vec![];
    for (index, item) in completed.iter().enumerate() {
        require(
            item["transaction_index"] == index,
            "actual message directory index/order differs",
        )?;
        let info = &item["outputs"]["message-witness.json"];
        let path = info["path"].as_str().ok_or("actual witness path missing")?;
        let sha = info["sha256"]
            .as_str()
            .ok_or("actual witness SHA missing")?;
        let witness: message_witness::MessageWitness = serde_json::from_slice(&read(path, sha)?)?;
        let initial = *allocator_chain.last().unwrap();
        let final_owner = witness.claim.final_next_owner;
        require(
            witness.frames.len() == 898
                && witness.claim.initial_next_owner == initial
                && item["initial_owner"] == initial
                && item["final_owner"] == final_owner
                && final_owner > initial,
            "actual message allocator stream/frame table differs",
        )?;
        let expected_native = usize::from(matches!(index, 16 | 22));
        require(
            witness.claim.native_receipts.len() == expected_native
                && witness.frames[897].len() == expected_native,
            "actual native receipt/worker visit extent differs from selected messages",
        )?;
        let admission = serde_json::from_value(serde_json::to_value(&witness.claim.admission)?)?;
        let independent = message_claim::assemble(
            &boundaries,
            index,
            admission,
            &[27, initial],
            &[27, final_owner],
            witness.claim.native_receipts.clone(),
        )?;
        require(
            serde_json::to_value(&witness.claim)? == serde_json::to_value(&independent)?,
            "actual witness claim differs from independent indexed P/Q cut and public outcome",
        )?;
        let message_counts = witness
            .frames
            .iter()
            .map(|visits| u32::try_from(visits.len()))
            .collect::<Result<Vec<_>, _>>()?;
        require(
            serde_json::to_value(&message_counts)? == item["geometry"]["counts"],
            "actual physical visit counts differ from WG retained inventory",
        )?;
        allocator_chain.push(final_owner);
        counts.push(message_counts);
        receipts.extend(witness.claim.native_receipts.clone());
        provenance.push(json!({"transaction_index":index,"witness_sha256":sha,
            "initial_owner":initial,"final_owner":final_owner}));
        witnesses.push(witness);
    }
    require(
        batch["next_allocator"] == *allocator_chain.last().unwrap(),
        "WG final allocator differs",
    )?;
    let counts_sum = message_batch::sum_counts(&counts, 898)?;
    require(
        serde_json::to_value(&counts_sum)? == batch["aggregate_counts"],
        "WG aggregate counts differ",
    )?;
    let load_ms = ms(load);
    eprintln!("stage: validate actual30 witnesses and prepare one public-boundary bridge");
    let prepare = Instant::now();
    let prepared = message_proof::prepare_many(program, &names, witnesses)?;
    let prepare_ms = ms(prepare);
    require(
        prepared.bridge.original_components() == 898
            && prepared.bridge.source().components.len() == 912
            && prepared.statement.counts[..898] == counts_sum[..]
            && prepared.statement.counts[898] == 1
            && prepared.statement.counts[897] == 2
            && prepared.validation.messages.len() == 30
            && prepared.validation.pending_native_checks == 2
            && receipts.len() == 2,
        "actual30 native-aware one-entry aggregate contract differs",
    )?;
    let native_transport = prepared
        .bridge
        .transport_names()
        .position(|name| name == "native_receipt_v1")
        .ok_or("native public transport missing")?;
    require(
        prepared.statement.counts[899 + native_transport] == 2,
        "public native row count differs",
    )?;
    let allocator = prepared
        .statement
        .read_once
        .iter()
        .filter(|row| row.len() > 2 && row[1] == 27)
        .collect::<Vec<_>>();
    require(
        allocator.len() == 2
            && allocator.iter().any(|row| row[0] == 0 && row[2] == 1)
            && allocator
                .iter()
                .any(|row| row[0] == 1 && row[2] == *allocator_chain.last().unwrap()),
        "internal allocator endpoint was exposed/reset",
    )?;
    eprintln!("stage: borrowed final912 Boolean retention/geometry scan outside proof timers");
    let geometry_start = Instant::now();
    let mut bridge_names = names.clone();
    bridge_names.push("$entry".to_owned());
    bridge_names.extend(
        prepared
            .bridge
            .transport_names()
            .map(|name| format!("$public:{name}")),
    );
    let geometry = PreparedGeometry::new(prepared.bridge.source(), &bridge_names)?
        .collect(&prepared.frames, Scan::BooleanRetention)?;
    require(
        geometry.components.len() == 912
            && geometry
                .components
                .iter()
                .zip(&prepared.statement.counts)
                .all(|(component, &count)| component.visits == u64::from(count)),
        "final geometry differs from actual statement counts",
    )?;
    let (occupancy, geometry_csv) = message_batch_metrics::summarize(&geometry)?;
    let geometry_ms = ms(geometry_start);
    fs::write(
        output.join("geometry.json"),
        serde_json::to_vec_pretty(&geometry)?,
    )?;
    fs::write(
        output.join("occupancy.json"),
        serde_json::to_vec_pretty(&occupancy)?,
    )?;
    fs::write(output.join("components.csv"), geometry_csv)?;
    let profile = Profile {
        boolean: BooleanBackend::Rs64,
        ..Profile::default()
    };
    eprintln!("stage: actual one-key old-single-tiling Rs64 pack/prove/verify");
    let build = Instant::now();
    let key = Verifier::from_rcs(prepared.bridge.source(), profile)?;
    let key_ms = ms(build);
    require(
        format!("{:?}", key.program_id()) == PROGRAM_ID,
        "actual fixed guarded912 key differs",
    )?;
    let mut samples = vec![];
    let mut retained: Option<(Header, Vec<u8>)> = None;
    for repetition in 0..if benchmark { 4 } else { 1 } {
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
            "actual30 aggregate proof rejected",
        )?;
        let verify_ms = ms(verify);
        if let Some((expected_header, expected_proof)) = &retained {
            require(
                proof == *expected_proof
                    && serde_json::to_value(&header)? == serde_json::to_value(expected_header)?,
                "untraced actual proof/header differs between identical-witness samples",
            )?;
        }
        samples.push(
            json!({"repetition":repetition,"warmup":benchmark && repetition==0,"traced":false,
            "pack_ms":pack_ms,"prove_after_pack_ms":prove_ms,"complete_producer_ms":producer_ms,
            "verify_ms":verify_ms,"packed_words":packed_words,"proof_bytes":proof.len(),
            "proof_sha256":digest(&proof),"accepted":true}),
        );
        if retained.is_none() {
            retained = Some((header, proof));
        }
        eprintln!(
            "{}",
            json!({"repetition":repetition,"warmup":benchmark && repetition==0,"accepted":true})
        );
    }
    let (header, proof) = retained.ok_or("no accepted actual proof")?;
    let diagnostic = if benchmark {
        let whole = Instant::now();
        let pack = Instant::now();
        let (traced_header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
        let pack_ms = ms(pack);
        let trace = trace_profile::Profile::default();
        let prove = Instant::now();
        let traced_proof = tracing::subscriber::with_default(trace.clone(), || {
            key.prove_owned(&prepared.statement, &traced_header, words)
        })?;
        let prove_ms = ms(prove);
        let complete_ms = ms(whole);
        require(
            traced_proof == proof
                && serde_json::to_value(&traced_header)? == serde_json::to_value(&header)?,
            "diagnostic changed accepted untraced proof/header",
        )?;
        let verify = Instant::now();
        require(
            key.verify(&prepared.statement, &traced_header, &traced_proof),
            "diagnostic proof rejected",
        )?;
        let verify_ms = ms(verify);
        let budget = message_batch_metrics::root_budget(trace.tree_report(), prove_ms)?;
        Some(
            json!({"excluded_from_primary":true,"pack_ms":pack_ms,"complete_producer_ms":complete_ms,
            "verify_ms":verify_ms,"proof_bytes_exact":true,"header_exact":true,"accepted":true,
            "budget":budget,"spans":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()}),
        )
    } else {
        None
    };
    let measured = if benchmark {
        &samples[1..]
    } else {
        &samples[..]
    };
    let med = |field: &str| {
        median(
            measured
                .iter()
                .map(|sample| sample[field].as_f64().unwrap())
                .collect(),
        )
    };
    let primary = json!({"pack":med("pack_ms"),"prove_after_pack":med("prove_after_pack_ms"),
        "complete_producer":med("complete_producer_ms"),"verify":med("verify_ms")});
    let mut changed = prepared.statement.clone();
    let last_run = prepared.claims.last().unwrap().admission.run;
    let summary = changed
        .read_once
        .iter_mut()
        .find(|row| row.len() > 4 && row[0] == 1 && row[1] == 95 && row[2] == last_run)
        .ok_or("last public summary missing")?;
    summary[4] ^= 1;
    require(
        !key.verify(&changed, &header, &proof),
        "changed last public gas accepted",
    )?;
    let mut changed_native = prepared.statement.clone();
    let native_row = changed_native
        .read_once
        .iter_mut()
        .find(|row| {
            row.len() > 30
                && row[0] == 1
                && row[1] == rcs::programs::evm::native_receipt::NATIVE_RECEIPT_TAG
        })
        .ok_or("actual native public row missing")?;
    native_row[30] ^= 1;
    require(
        !key.verify(&changed_native, &header, &proof),
        "changed native output byte accepted",
    )?;
    let mut report = json!({"scope":"one genuine old-single-tiling Rs64 proof of actual admitted-message witnesses0..29; outer admission/fees/native recovery remain obligations",
        "accepted":true,"transaction_indices":(0..30).collect::<Vec<_>>(),"allocator_chain":allocator_chain,
        "intermediate_allocator_external":false,"source_components":898,"bridge_components":912,"one_entry_count":1,
        "source_counts":counts_sum,"actual_witness_inputs":provenance,"raw_abi":raw,"rust_tail":tail,
        "profile":profile,"program_id":format!("{:?}",key.program_id())});
    report.as_object_mut().unwrap().extend(json!({
        "guarded_sha256":GUARDED_SHA,"worker_sha256":WORKER_SHA,"guard_manifest_sha256":GUARD_MANIFEST_SHA,
        "batch_manifest_sha256":args[6],"base_sha256":BASE_SHA,"boundaries_sha256":BOUNDARIES_SHA,
        "source_frames_regenerated":false,
        "trace_regathered":false,"native_receipts":2,"pending_native_checks":2,"native_crypto_checked":false,
        "packed_words":samples[0]["packed_words"],"proof_bytes":proof.len(),"proof_sha256":digest(&proof)
    }).as_object().unwrap().clone());
    report.as_object_mut().unwrap().extend(json!({
        "changed_last_public_summary_rejected":true,"changed_native_output_rejected":true,
        "setup_ms":{"compile":compile_ms,"load_actual_witnesses":load_ms,"prepare_many":prepare_ms,
            "geometry":geometry_ms,"key":key_ms},
        "benchmark":benchmark,"untraced_samples":samples,"primary_medians_ms":primary,"diagnostic":diagnostic,
        "occupancy":occupancy,"witness_generation_measured_here":false,
        "witness_generation_scope":"external actual serial WG; this process only loads and revalidates its saved frames",
        "sample_plan":if benchmark {"one key; one warmup+three measured untraced complete producers; one separate diagnostic; identical witnesses/proof bytes"}
            else {"one untraced correctness proof; no benchmark or diagnostic"},
    }).as_object().unwrap().clone());
    report.as_object_mut().unwrap().extend(json!({
        "source_visits":prepared.validation.messages.iter().map(|message|message.total_visits).sum::<usize>(),
        "source_words":prepared.validation.messages.iter().map(|message|message.witness_words).sum::<usize>(),
        "source_boolean_row_visits":prepared.validation.messages.iter().map(|message|message.boolean_rows).sum::<usize>(),
        "source_boolean_term_visits":prepared.validation.messages.iter().map(|message|message.boolean_terms).sum::<usize>(),
        "source_keccak_permutations":prepared.validation.messages.iter().map(|message|message.keccak_permutations).sum::<usize>(),
    }).as_object().unwrap().clone());
    report.as_object_mut().unwrap().extend(json!({
        "timing_scope":"producer=pack+prove; excludes key/WG/load/validation/geometry/verify/artifact IO; traced diagnostic excluded from primary; no full-block extrapolation",
        "transaction_admission_proved":false,"between_cut_fees_prepayment_verified":false,
        "full_transaction_validity":false,"full_block_validity":false,"osaka_validity":false
    }).as_object().unwrap().clone());
    for (name, value) in [
        ("report.json", report),
        (
            "aggregate-validation.json",
            serde_json::to_value(&prepared.validation)?,
        ),
        ("claims.json", serde_json::to_value(&prepared.claims)?),
        ("native-receipts.json", serde_json::to_value(&receipts)?),
        ("statement.json", serde_json::to_value(&prepared.statement)?),
        ("header.json", serde_json::to_value(&header)?),
    ] {
        fs::write(output.join(name), serde_json::to_vec_pretty(&value)?)?;
    }
    fs::write(output.join("proof.bin"), proof)?;
    println!(
        "{}",
        json!({"accepted":true,"messages":30,"pending_native_checks":2,"output":output})
    );
    Ok(())
}
