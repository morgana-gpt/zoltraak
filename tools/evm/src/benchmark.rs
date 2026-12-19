//! Benchmark completed user-transaction message witnesses without regenerating
//! advice. This is the original single-tiling Rs64 conditional-message proof,
//! not transaction/fee/system/header validation or full-block acceptance.
#[path = "benchmark_timings.rs"]
mod timings;

use crate::{input, native};
use anyhow::{ensure, Context, Result};
use rcs::{
    programs::evm::{circuit, message_proof, message_witness::MessageWitness, visit_geometry},
    verifier::{pack_frames, BooleanBackend, Profile},
    Verifier,
};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufReader, BufWriter, Read, Write},
    path::Path,
    time::Instant,
};

fn milliseconds(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}
fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut out = BufWriter::new(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?,
    );
    serde_json::to_writer_pretty(&mut out, value)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}
fn file_hash(path: &Path) -> Result<[u8; 32]> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().into())
}
fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_reader(BufReader::new(fs::File::open(
        path,
    )?))?)
}
fn peak_rss_kib() -> Option<u64> {
    fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|line| {
            line.strip_prefix("VmHWM:")?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
}

/// Call once in a fresh process, before other backend work. Separate 4/24-worker
/// processes consume the same immutable WG directory and executable. Every
/// timing below is a wall duration; no tracing or new prover policy is enabled.
pub fn run(
    source_path: &str,
    source_sha256: &str,
    wg_dir: &Path,
    out: &Path,
    threads: usize,
) -> Result<Value> {
    ensure!(matches!(threads, 4 | 24), "benchmark workers must be4 or24");
    ensure!(!out.exists(), "fresh benchmark output required");
    std::env::set_var("RAYON_NUM_THREADS", threads.to_string());
    std::env::set_var("OMP_NUM_THREADS", threads.to_string());
    parallel::set_num_threads(threads);
    ensure!(
        parallel::num_threads() == threads,
        "backend worker count differs"
    );
    let profile = Profile::default();
    ensure!(
        profile.boolean == BooleanBackend::Rs64,
        "default backend is not Rs64"
    );

    let source_started = Instant::now();
    let source = String::from_utf8(input::pinned(source_path, source_sha256, 2 << 30)?)?;
    let (program, names) = circuit::compile(&source, 0)?;
    drop(source);
    let source_construction_ms = milliseconds(source_started);

    let load_started = Instant::now();
    let inventory: Value = read(&wg_dir.join("report.json"))?;
    ensure!(
        inventory["schema_version"] == 1 && inventory["component_source_sha256"] == source_sha256,
        "WG source/schema differs"
    );
    ensure!(
        inventory["all_user_message_witnesses_complete"] == true,
        "WG inventory is incomplete"
    );
    let declared: Vec<Value> = read(&wg_dir.join("claims.json"))?;
    ensure!(
        !declared.is_empty()
            && inventory["transactions"].as_u64() == Some(u64::try_from(declared.len())?),
        "ordered WG claim inventory differs"
    );
    let mut witnesses = Vec::with_capacity(declared.len());
    let mut counts_by_message = Vec::with_capacity(declared.len());
    let mut files = Vec::with_capacity(declared.len());
    let mut set_hash = Sha256::new();
    for (index, claim) in declared.iter().enumerate() {
        let relative = format!("message-{index:04}/message-witness.json");
        let path = wg_dir.join(&relative);
        let hash = file_hash(&path)?;
        let witness: MessageWitness = read(&path)?;
        ensure!(
            serde_json::to_value(&witness.claim)? == *claim,
            "ordered witness claim differs at {index}"
        );
        set_hash.update(u64::try_from(index)?.to_le_bytes());
        set_hash.update(hash);
        files.push(json!({"index":index,"file":relative,"sha256":hex::encode(hash),"bytes":fs::metadata(path)?.len()}));
        counts_by_message.push(
            witness
                .frames
                .iter()
                .map(|rows| u32::try_from(rows.len()))
                .collect::<std::result::Result<Vec<_>, _>>()?,
        );
        witnesses.push(witness);
    }
    let witness_set_sha256 = hex::encode(set_hash.finalize());
    let witness_loading_ms = milliseconds(load_started);
    drop(declared);

    let native_started = Instant::now();
    for witness in &witnesses {
        native::check_message_receipts(&witness.claim)?;
    }
    let native_check_ms = milliseconds(native_started);
    let validation_started = Instant::now();
    // prepare_many calls validate_many, which validates every message's local
    // relations/complete boundary, then the combined boundary and allocator.
    let prepared = message_proof::prepare_many(program, &names, witnesses)?;
    let witness_validation_and_bridge_ms = milliseconds(validation_started);
    let key_started = Instant::now();
    let key = Verifier::from_rcs(prepared.bridge.source(), profile)?;
    ensure!(
        key.program().profile.boolean == BooleanBackend::Rs64,
        "compiled backend differs"
    );
    let key_construction_ms = milliseconds(key_started);

    let geometry_started = Instant::now();
    let mut labels = names;
    labels.push("message_proof_entry".into());
    labels.extend(
        prepared
            .bridge
            .transport_names()
            .map(|name| format!("message_proof_{name}")),
    );
    let geometry = visit_geometry::PreparedGeometry::new(prepared.bridge.source(), &labels)?
        .collect(&prepared.frames, visit_geometry::Scan::CountsOnly)?;
    let geometry_ms = milliseconds(geometry_started);
    let packing_started = Instant::now();
    let (header, packed) = pack_frames(key.program(), &prepared.frames, vec![])?;
    let packed_words = packed.len();
    let packing_ms = milliseconds(packing_started);
    // Release the redundant raw buffers outside both packing and proving timers.
    let release_started = Instant::now();
    drop(prepared.frames);
    let raw_witness_release_ms = milliseconds(release_started);
    let prover_timings = (std::env::var("ZOLTRAAK_PROVER_TIMINGS").as_deref() == Ok("1"))
        .then(timings::Collector::new);
    let proving_started = Instant::now();
    let proof = if let Some(collector) = &prover_timings {
        collector.in_scope(|| key.prove_owned(&prepared.statement, &header, packed))?
    } else {
        key.prove_owned(&prepared.statement, &header, packed)?
    };
    let proving_ms = milliseconds(proving_started);
    let prover_stage_timings = prover_timings.map(|collector| collector.report(proving_ms));
    let verification_started = Instant::now();
    ensure!(
        key.verify(&prepared.statement, &header, &proof),
        "generated message proof rejected"
    );
    let verification_ms = milliseconds(verification_started);

    fs::create_dir(out)?;
    write(&out.join("claims.json"), &prepared.claims)?;
    write(
        &out.join("source-counts-by-message.json"),
        &counts_by_message,
    )?;
    write(
        &out.join("source-counts.json"),
        &prepared.validation.component_counts,
    )?;
    write(&out.join("statement.json"), &prepared.statement)?;
    write(&out.join("header.json"), &header)?;
    write(&out.join("geometry.json"), &geometry)?;
    write(&out.join("witness-inventory.json"), &files)?;
    let mut proof_file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out.join("proof.bin"))?;
    proof_file.write_all(&proof)?;
    proof_file.flush()?;
    let nominal = geometry
        .totals
        .nominal_processed_row_packs
        .checked_mul(64)
        .context("nominal row-lane capacity overflow")?;
    let padding = geometry.totals.nominal_processed_padding_lanes;
    let reference_gas = inventory["reference_block_gas_used"].as_u64();
    let proof_only_seconds = (packing_ms + proving_ms) / 1000.0;
    let mut report = json!({
        "schema_version":1,"scope":"user-transaction execution conditional-message aggregation; no full-block acceptance",
        "backend":"single-tiling-rs64","profile":profile,"protocol_version":rcs::PROTOCOL_VERSION,
        "source_sha256":source_sha256,"block_input_sha256":inventory["block_input_sha256"],
        "program_id":format!("{:?}",key.program_id()),"binary_sha256":hex::encode(file_hash(&std::env::current_exe()?)?),
        "witness_set_sha256":witness_set_sha256,"claims_sha256":hex::encode(file_hash(&wg_dir.join("claims.json"))?),
        "threads":parallel::num_threads(),"rayon_threads_env":std::env::var("RAYON_NUM_THREADS").ok(),
        "omp_threads_env":std::env::var("OMP_NUM_THREADS").ok(),"sample":"one full proof per fresh process; no WG timed"
    });
    for fields in [
        json!({
            "source_construction_ms":source_construction_ms,"witness_loading_ms":witness_loading_ms,
            "native_check_ms":native_check_ms,
            "witness_validation_and_bridge_ms":witness_validation_and_bridge_ms,"key_construction_ms":key_construction_ms,
            "geometry_ms":geometry_ms,"packing_ms":packing_ms,"raw_witness_release_ms":raw_witness_release_ms,
            "proving_ms":proving_ms,"verification_ms":verification_ms,
            "proof_only_pack_and_prove_ms":packing_ms+proving_ms,"reference_block_gas_used":reference_gas,
            "reference_gas_per_pack_and_prove_second":reference_gas.map(|gas|gas as f64/proof_only_seconds),
            "reference_gas_scope":"optional signed-block header denominator; admission/fees/system validation excluded"
        }),
        json!({
            "messages":prepared.claims.len(),"source_components":prepared.bridge.original_components(),
            "backend_components":prepared.bridge.source().components.len(),
            "active_source_components":prepared.validation.component_counts.iter().filter(|&&n|n!=0).count(),
            "active_backend_components":prepared.statement.counts.iter().filter(|&&n|n!=0).count(),
            "source_visits":prepared.validation.component_counts.iter().map(|&n|u64::from(n)).sum::<u64>(),
            "backend_visits":prepared.statement.counts.iter().map(|&n|u64::from(n)).sum::<u64>(),
            "packed_words":packed_words,"header_word_bits":header.word_bits,"tiles":header.tiles.len(),
            "nominal_boolean_row_lane_capacity":nominal,"nominal_padding_lanes":padding,
            "nominal_lane_utilization":if nominal==0{None}else{Some(1.0-padding as f64/nominal as f64)},
            "padding_scope":"nominal processed Boolean rows, before data-dependent zero-row removal; no retained-row scan"
        }),
        json!({
            "proof_bytes":proof.len(),"proof_sha256":hex::encode(Sha256::digest(&proof)),"max_rss_kib":peak_rss_kib(),
            "log_inv_rate":prepared.statement.log_inv_rate,
            "native_receipts_checked":prepared.validation.pending_native_checks,"message_proof_verified":true,
            "transaction_admission_validated":false,"ordered_system_messages_proven":false,"full_block_accepted":false
        }),
    ] {
        if let Value::Object(fields) = fields {
            report
                .as_object_mut()
                .context("internal benchmark report shape")?
                .extend(fields);
        }
    }
    if let Some(stages) = prover_stage_timings {
        report["prover_stage_timings"] = stages;
    }
    write(&out.join("report.json"), &report)?;
    Ok(report)
}
