//! Worker-parametric old-single-tiling Rs64 proofs of a complete actual witness inventory.
//! Independent admission, fees, system transitions and native recovery remain outer.
#[path = "message_batch_metrics.rs"]
mod message_batch_metrics;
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

// Process CPU includes every thread in this process, including native and Rayon
// workers. It is not a sum of nested tracing spans. Linux is an explicit gate
// domain; clock failure aborts rather than substituting elapsed wall time.
fn process_cpu_ns() -> Outcome<u128> {
    let mut value = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: value is initialized and writable for the required timespec.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut value) };
    require(status == 0, "CLOCK_PROCESS_CPUTIME_ID failed")?;
    require(
        value.tv_sec >= 0 && (0..1_000_000_000).contains(&value.tv_nsec),
        "invalid process CPU clock",
    )?;
    Ok((value.tv_sec as u128) * 1_000_000_000 + value.tv_nsec as u128)
}
struct Clock {
    wall: Instant,
    cpu: u128,
}
struct Elapsed {
    wall_ms: f64,
    cpu_ms: f64,
}
impl Clock {
    fn start() -> Outcome<Self> {
        Ok(Self {
            cpu: process_cpu_ns()?,
            wall: Instant::now(),
        })
    }
    fn stop(self) -> Outcome<Elapsed> {
        let cpu = process_cpu_ns()?
            .checked_sub(self.cpu)
            .ok_or("process CPU clock regressed")?;
        Ok(Elapsed {
            wall_ms: ms(self.wall),
            cpu_ms: cpu as f64 / 1_000_000.,
        })
    }
}
fn pinned(request: &Value, name: &str, expected: Option<&str>) -> Outcome<Vec<u8>> {
    let info = &request["inputs"][name];
    let sha = info["sha256"].as_str().ok_or("request input SHA missing")?;
    if let Some(expected) = expected {
        require(sha == expected, "fixed source input differs")?;
    }
    read(
        info["path"].as_str().ok_or("request input path missing")?,
        sha,
    )
}
fn root(value: &Value) -> Outcome<[u64; 4]> {
    let text = value.as_str().ok_or("phase root missing")?;
    require(
        text.len() == 66 && text.starts_with("0x") && text.is_ascii(),
        "phase root format",
    )?;
    let mut result = [0; 4];
    for (index, limb) in result.iter_mut().enumerate() {
        let end = 66 - index * 16;
        *limb = u64::from_str_radix(&text[end - 16..end], 16)?;
    }
    Ok(result)
}

fn main() -> Outcome<()> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    let root_process_cpu = args.first().is_some_and(|arg| arg == "--root-process-cpu");
    if root_process_cpu {
        args.remove(0);
    }
    require(
        args.len() == 4,
        "[--root-process-cpu] WORKERS(4|24) REQUEST REQUEST_SHA256 FRESH_OUTPUT",
    )?;
    let workers: usize = args[0].parse()?;
    require(
        matches!(workers, 4 | 24),
        "only reviewed worker counts4 and24",
    )?;
    for name in ["RAYON_NUM_THREADS", "OMP_NUM_THREADS", "OMP_THREAD_LIMIT"] {
        require(
            std::env::var(name)?.parse::<usize>()? == workers,
            "worker environment mismatch",
        )?;
    }
    require(
        std::env::var("OMP_DYNAMIC")? == "FALSE",
        "OMP dynamic teams must be disabled",
    )?;
    parallel::set_num_threads(workers);
    parallel::init();
    require(
        parallel::num_threads() == workers && rayon::current_num_threads() == workers,
        "effective native/Rayon worker count differs",
    )?;
    let request: Value = serde_json::from_slice(&read(&args[1], &args[2])?)?;
    require(request["schema_version"] == 1, "scaling request schema")?;
    let identity = &request["identity"];
    let transactions = identity["transactions"]
        .as_array()
        .ok_or("ordered data inventory missing")?;
    let messages = transactions.len();
    require(
        messages > 0 && identity["target"]["transaction_count"].as_u64() == Some(messages as u64),
        "complete nonempty data inventory required",
    )?;
    let output = PathBuf::from(&args[3]);
    require(!output.exists(), "fresh aggregate proof output required")?;
    let base = pinned(&request, "base", Some(BASE_SHA))?;
    let guarded = pinned(&request, "guarded", Some(GUARDED_SHA))?;
    let worker = pinned(&request, "worker", Some(WORKER_SHA))?;
    let manifest: Value = serde_json::from_slice(&pinned(
        &request,
        "guard_manifest",
        Some(GUARD_MANIFEST_SHA),
    )?)?;
    manifest_contract(&manifest, GUARDED_SHA)?;
    let boundaries: Value = serde_json::from_slice(&pinned(&request, "phases", None)?)?;
    let phases = boundaries["transactions"]
        .as_array()
        .ok_or("independent phase directory missing")?;
    require(
        boundaries["schema_version"] == 1
            && phases.len() == messages
            && boundaries["bundle_sha256"] == identity["target"]["bundle_sha256"],
        "independent phase data identity/population differs",
    )?;
    let batch: Value = serde_json::from_slice(&pinned(&request, "witness_batch_manifest", None)?)?;
    // Readiness flags alone never establish closure. prepare_many below checks
    // every actual local relation and literal typed message boundary.
    require(
        batch["schema_version"] == 1
            && batch["status"] == "passed"
            && batch["all_children_reaped"] == true
            && batch["messages"].as_u64() == Some(messages as u64)
            && batch["source"]["sha256"] == GUARDED_SHA
            && batch["appended_worker"]["sha256"] == WORKER_SHA
            && batch["guard_manifest"]["sha256"] == GUARD_MANIFEST_SHA,
        "WG inventory is outside the fixed reviewed source domain",
    )?;
    let completed = batch["completed"]
        .as_array()
        .ok_or("WG completed directory missing")?;
    require(
        completed.len() == messages,
        "WG does not cover complete ordered data inventory",
    )?;
    let initial_owner = batch["initial_allocator"]
        .as_u64()
        .ok_or("WG initial allocator missing")?;
    require(initial_owner > 0, "allocator must be positive")?;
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
    let mut allocator_chain = vec![initial_owner];
    let mut provenance = vec![];
    let mut receipts = vec![];
    for (index, item) in completed.iter().enumerate() {
        require(
            item["transaction_index"] == index
                && transactions[index]["index"] == index
                && item["transaction_hash"] == transactions[index]["transaction_hash"]
                && phases[index]["index"] == index
                && phases[index]["transaction_hash"] == transactions[index]["transaction_hash"],
            "actual message/phase/data inventory order or hash label differs",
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
        let actual_native = witness.claim.native_receipts.len();
        require(
            witness.frames[897].len() == actual_native,
            "actual native worker visits differ from typed public receipt count",
        )?;
        let candidate = &phases[index]["candidate_message"];
        let claim = serde_json::to_value(&witness.claim)?;
        for field in ["admission", "old_root", "new_root", "expected"] {
            require(
                !candidate[field].is_null() && claim[field] == candidate[field],
                &format!(
                    "actual claim {field} differs from pinned independent phase at index{index}"
                ),
            )?;
        }
        require(
            witness.claim.old_root == root(&phases[index]["prepared_root"])?
                && witness.claim.new_root == root(&phases[index]["message_root"])?,
            "claim roots differ from actual independent P/Q cuts",
        )?;
        require(
            witness.claim.admission.environment.block_number
                == [
                    identity["target"]["block_number"]
                        .as_u64()
                        .ok_or("target height missing")?,
                    0,
                    0,
                    0,
                ]
                && witness.claim.admission.environment.chain_id
                    == [
                        identity["target"]["chain_id"]
                            .as_u64()
                            .ok_or("target chain missing")?,
                        0,
                        0,
                        0,
                    ],
            "actual admission environment differs from reviewed data target",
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
    eprintln!("stage: validate all actual witnesses and prepare one public-boundary bridge");
    let native_count = receipts.len();
    let prepare = Instant::now();
    let prepared = message_proof::prepare_many(program, &names, witnesses)?;
    let prepare_ms = ms(prepare);
    require(
        prepared.bridge.original_components() == 898
            && prepared.bridge.source().components.len() == 912
            && prepared.statement.counts[..898] == counts_sum[..]
            && prepared.statement.counts[898] == 1
            && usize::try_from(prepared.statement.counts[897])? == native_count
            && prepared.validation.messages.len() == messages
            && prepared.validation.pending_native_checks == native_count,
        "actual native-aware one-entry aggregate contract differs",
    )?;
    let native_transport = prepared
        .bridge
        .transport_names()
        .position(|name| name == "native_receipt_v1")
        .ok_or("native public transport missing")?;
    require(
        usize::try_from(prepared.statement.counts[899 + native_transport])? == native_count,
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
            && allocator
                .iter()
                .any(|row| row[0] == 0 && row[2] == initial_owner)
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
    for repetition in 0..4 {
        let producer = Clock::start()?;
        let pack = Clock::start()?;
        let (header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
        let packed_words = words.len();
        let packing = pack.stop()?;
        let prove = Clock::start()?;
        let proof = key.prove_owned(&prepared.statement, &header, words)?;
        let proving = prove.stop()?;
        let producing = producer.stop()?;
        let verify = Clock::start()?;
        require(
            key.verify(&prepared.statement, &header, &proof),
            "actual aggregate proof rejected",
        )?;
        let verifying = verify.stop()?;
        if let Some((expected_header, expected_proof)) = &retained {
            require(
                proof == *expected_proof
                    && serde_json::to_vec(&header)? == serde_json::to_vec(expected_header)?,
                "untraced actual proof/header differs between identical-witness samples",
            )?;
        }
        samples.push(
            json!({"repetition":repetition,"warmup":repetition==0,"traced":false,
            "pack_ms":packing.wall_ms,"pack_process_cpu_ms":packing.cpu_ms,
            "prove_after_pack_ms":proving.wall_ms,"prove_process_cpu_ms":proving.cpu_ms,
            "complete_producer_ms":producing.wall_ms,"producer_process_cpu_ms":producing.cpu_ms,
            "verify_ms":verifying.wall_ms,"verify_process_cpu_ms":verifying.cpu_ms,"packed_words":packed_words,"proof_bytes":proof.len(),
            "proof_sha256":digest(&proof),"accepted":true}),
        );
        if retained.is_none() {
            retained = Some((header, proof));
        }
        eprintln!(
            "{}",
            json!({"repetition":repetition,"warmup":repetition==0,"accepted":true})
        );
    }
    let (header, proof) = retained.ok_or("no accepted actual proof")?;
    let diagnostic = {
        let whole = Clock::start()?;
        let pack = Clock::start()?;
        let (traced_header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
        let packing = pack.stop()?;
        let trace = if root_process_cpu {
            trace_profile::Profile::with_root_process_cpu()?
        } else {
            trace_profile::Profile::default()
        };
        let prove = Clock::start()?;
        let traced_proof = tracing::subscriber::with_default(trace.clone(), || {
            key.prove_owned(&prepared.statement, &traced_header, words)
        })?;
        let proving = prove.stop()?;
        let complete = whole.stop()?;
        require(
            traced_proof == proof
                && serde_json::to_vec(&traced_header)? == serde_json::to_vec(&header)?,
            "diagnostic changed accepted untraced proof/header",
        )?;
        let verify = Clock::start()?;
        require(
            key.verify(&prepared.statement, &traced_header, &traced_proof),
            "diagnostic proof rejected",
        )?;
        let verifying = verify.stop()?;
        let budget = message_batch_metrics::root_budget(trace.tree_report(), proving.wall_ms)?;
        let mut diagnostic = json!({"excluded_from_primary":true,"pack_ms":packing.wall_ms,
            "pack_process_cpu_ms":packing.cpu_ms,"prove_after_pack_ms":proving.wall_ms,
            "prove_process_cpu_ms":proving.cpu_ms,"complete_producer_ms":complete.wall_ms,
            "producer_process_cpu_ms":complete.cpu_ms,"verify_ms":verifying.wall_ms,
            "verify_process_cpu_ms":verifying.cpu_ms,"proof_bytes_exact":true,"header_exact":true,"accepted":true,
            "budget":budget,"spans":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()});
        if root_process_cpu {
            let mut cpu = trace.root_process_cpu_report()?;
            let sum = cpu["root_process_cpu_sum_ms"]
                .as_f64()
                .ok_or("root CPU total missing")?;
            let residual = proving.cpu_ms - sum;
            require(
                residual >= -1e-6,
                "root process CPU exceeds whole traced prove interval",
            )?;
            cpu["whole_traced_prove_process_cpu_ms"] = json!(proving.cpu_ms);
            cpu["unspanned_process_cpu_ms"] = json!(residual);
            diagnostic["root_process_cpu"] = cpu;
        }
        diagnostic
    };
    let measured = &samples[1..];
    let med = |field: &str| {
        median(
            measured
                .iter()
                .map(|sample| sample[field].as_f64().unwrap())
                .collect(),
        )
    };
    let primary = json!({"pack":med("pack_ms"),"prove_after_pack":med("prove_after_pack_ms"),
        "complete_producer":med("complete_producer_ms"),"verify":med("verify_ms"),
        "pack_process_cpu":med("pack_process_cpu_ms"),"prove_process_cpu":med("prove_process_cpu_ms"),
        "producer_process_cpu":med("producer_process_cpu_ms"),"verify_process_cpu":med("verify_process_cpu_ms")});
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
    let changed_native_rejected = if native_count > 0 {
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
        Some(true)
    } else {
        None
    };
    let mut report = json!({"scope":"one fixed-source old-single-tiling Rs64 proof of the complete ordered actual admitted-message inventory; independent outer and source/fork obligations remain",
        "accepted":true,"transaction_indices":(0..messages).collect::<Vec<_>>(),"messages":messages,"workers":workers,"allocator_chain":allocator_chain,
        "intermediate_allocator_external":false,"source_components":898,"bridge_components":912,"one_entry_count":1,
        "source_counts":counts_sum,"actual_witness_inputs":provenance,"raw_abi":raw,"rust_tail":tail,
        "profile":profile,"program_id":format!("{:?}",key.program_id())});
    report.as_object_mut().unwrap().extend(json!({
        "guarded_sha256":GUARDED_SHA,"worker_sha256":WORKER_SHA,"guard_manifest_sha256":GUARD_MANIFEST_SHA,
        "request_sha256":args[2],"identity":identity,
        "batch_manifest_sha256":request["inputs"]["witness_batch_manifest"]["sha256"],
        "base_sha256":BASE_SHA,"phases_sha256":request["inputs"]["phases"]["sha256"],
        "source_frames_regenerated":false,
        "trace_regathered":false,"native_receipts":native_count,"pending_native_checks":native_count,"native_crypto_checked":false,
        "packed_words":samples[0]["packed_words"],"proof_bytes":proof.len(),"proof_sha256":digest(&proof)
    }).as_object().unwrap().clone());
    report.as_object_mut().unwrap().extend(json!({
        "changed_last_public_summary_rejected":true,"changed_native_output_rejected":changed_native_rejected,
        "setup_ms":{"compile":compile_ms,"load_actual_witnesses":load_ms,"prepare_many":prepare_ms,
            "geometry":geometry_ms,"key":key_ms},
        "benchmark":true,"untraced_samples":samples,"primary_medians_ms":primary,"diagnostic":diagnostic,
        "occupancy":occupancy,"witness_generation_measured_here":false,
        "witness_generation_scope":"external actual serial WG; this process only loads and revalidates its saved frames",
        "sample_plan":"one key per worker process; one warmup+three measured untraced producers; one separate diagnostic; exact stream checks",

    }).as_object().unwrap().clone());
    report.as_object_mut().unwrap().extend(json!({
        "source_visits":prepared.validation.messages.iter().map(|message|message.total_visits).sum::<usize>(),
        "source_words":prepared.validation.messages.iter().map(|message|message.witness_words).sum::<usize>(),
        "source_boolean_row_visits":prepared.validation.messages.iter().map(|message|message.boolean_rows).sum::<usize>(),
        "source_boolean_term_visits":prepared.validation.messages.iter().map(|message|message.boolean_terms).sum::<usize>(),
        "source_keccak_permutations":prepared.validation.messages.iter().map(|message|message.keccak_permutations).sum::<usize>(),
    }).as_object().unwrap().clone());
    report.as_object_mut().unwrap().extend(json!({
        "worker_environment":{"native":parallel::num_threads(),"rayon":rayon::current_num_threads(),"OMP_NUM_THREADS":std::env::var("OMP_NUM_THREADS")?,"OMP_DYNAMIC":std::env::var("OMP_DYNAMIC")?},
        "cpu_scope":"Linux CLOCK_PROCESS_CPUTIME_ID sums all process-thread CPU; nested timer syscalls included; span wall times are separate",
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
        json!({"accepted":true,"messages":messages,"pending_native_checks":native_count,"output":output})
    );
    Ok(())
}
