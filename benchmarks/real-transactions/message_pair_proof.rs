//! One genuine old-Rs64 proof for actual message cuts 0 and 2. Transaction 1 is
//! omitted: this is neither a contiguous execution prefix nor a block proof.
#[path = "message_claim.rs"]
mod message_claim;

use rcs::{
    Verifier,
    programs::evm::{
        circuit, message_batch, message_proof,
        message_witness::MessageWitness,
        visit_geometry::{PreparedGeometry, Scan},
    },
    verifier::{BooleanBackend, Profile, pack_frames},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, time::Instant};

const SOURCE_SHA: &str = "7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd";
const BOUNDARIES_SHA: &str = "28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d";
const TX0_SHA: &str = "9e7d78e136c478ff7d9ecab6319b527e1e2dbb2573922916cae3acfcc7ef8987";
const TX2_SHA: &str = "a25c95d042a71d5fbdb1f14eb311cf304c0e603a6ce5a29369d5d7e0d4ad630f";
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn require(condition: bool, message: &str) -> Outcome<()> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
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

/// Sum separately collected counters, NOT maxima/shape axes or a time estimate.
/// Totals contain only nonnegative counters, arrays and nested retention counters.
fn counter_sum(a: &Value, b: &Value) -> Outcome<Value> {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => Ok(json!(
            a.as_u64()
                .ok_or("non-u64 geometry counter")?
                .checked_add(b.as_u64().ok_or("non-u64 geometry counter")?)
                .ok_or("geometry sum overflow")?
        )),
        (Value::Array(a), Value::Array(b)) => {
            require(a.len() == b.len(), "geometry counter array widths differ")?;
            Ok(Value::Array(
                a.iter()
                    .zip(b)
                    .map(|(a, b)| counter_sum(a, b))
                    .collect::<Outcome<Vec<_>>>()?,
            ))
        }
        (Value::Object(a), Value::Object(b)) => {
            require(a.keys().eq(b.keys()), "geometry counter schemas differ")?;
            let mut out = serde_json::Map::new();
            for (key, value) in a {
                out.insert(key.clone(), counter_sum(value, &b[key])?);
            }
            Ok(Value::Object(out))
        }
        (Value::Null, Value::Null) => Ok(Value::Null),
        _ => Err("unsupported non-additive geometry value".into()),
    }
}

fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    require(
        args.len() == 5,
        "ORIGINAL_SOURCE BOUNDARIES TX0_V15_WITNESS TX2_V3_WITNESS FRESH_OUTPUT",
    )?;
    let output = PathBuf::from(&args[4]);
    require(!output.exists(), "fresh pair proof output required")?;
    let load = Instant::now();
    let source = read(&args[0], SOURCE_SHA)?;
    let boundaries_bytes = read(&args[1], BOUNDARIES_SHA)?;
    let boundaries: Value = serde_json::from_slice(&boundaries_bytes)?;
    let bytes0 = read(&args[2], TX0_SHA)?;
    let bytes2 = read(&args[3], TX2_SHA)?;
    let witnesses: Vec<MessageWitness> = vec![
        serde_json::from_slice(&bytes0)?,
        serde_json::from_slice(&bytes2)?,
    ];
    let load_ms = ms(load);
    require(
        witnesses[0].claim.initial_next_owner == 1
            && witnesses[0].claim.final_next_owner == 295
            && witnesses[1].claim.initial_next_owner == 295
            && witnesses[1].claim.final_next_owner > 295,
        "actual pair allocator chain is not1→295→final",
    )?;
    let final_owner = witnesses[1].claim.final_next_owner;
    let mut independent_claims = vec![];
    for (&index, witness) in [0usize, 2].iter().zip(&witnesses) {
        require(
            witness.claim.native_receipts.is_empty(),
            "this pair must have no native receipts",
        )?;
        let admission = serde_json::from_value(serde_json::to_value(&witness.claim.admission)?)?;
        let independent = message_claim::assemble(
            &boundaries,
            index,
            admission,
            &[27, witness.claim.initial_next_owner],
            &[27, witness.claim.final_next_owner],
            vec![],
        )?;
        require(
            serde_json::to_value(&witness.claim)? == serde_json::to_value(&independent)?,
            "actual witness claim differs from the independent indexed phase",
        )?;
        independent_claims.push(serde_json::to_value(independent)?);
    }
    eprintln!("stage: compile original897 and collect separate/combined actual source geometry");
    let compile = Instant::now();
    let (program, names) = circuit::compile(std::str::from_utf8(&source)?, 0)?;
    require(names.len() == 897, "original catalogue population differs")?;
    let source_compile_ms = ms(compile);
    let counts = witnesses
        .iter()
        .map(|w| {
            w.frames
                .iter()
                .map(|f| u32::try_from(f.len()))
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let expected_counts = message_batch::sum_counts(&counts, 897)?;
    let geometry_start = Instant::now();
    let geometry = PreparedGeometry::new(&program.source, &names)?;
    let separate = witnesses
        .iter()
        .map(|w| geometry.collect(&w.frames, Scan::BooleanRetention))
        .collect::<rcs::Result<Vec<_>>>()?;
    // Temporary geometry-only copies of ACTUAL frames. No source word is
    // synthesized or changed; prepare_many below consumes the original frames.
    let combined_frames = message_batch::concatenate_frames(
        witnesses.iter().map(|w| w.frames.clone()).collect(),
        897,
    )?;
    let combined = geometry.collect(&combined_frames, Scan::BooleanRetention)?;
    drop(combined_frames);
    drop(geometry);
    require(
        separate.iter().chain(std::iter::once(&combined)).all(|g| {
            g.totals
                .boolean_retention
                .as_ref()
                .is_some_and(|r| r.violated_boolean_cells == 0)
        }),
        "actual pair geometry contains false Boolean cells",
    )?;
    let unbatched_sum = counter_sum(
        &serde_json::to_value(&separate[0].totals)?,
        &serde_json::to_value(&separate[1].totals)?,
    )?;
    require(
        unbatched_sum["visits"].as_u64() == Some(combined.totals.visits)
            && unbatched_sum["source_words"].as_u64() == Some(combined.totals.source_words)
            && unbatched_sum["scalar_boolean_cells"].as_u64()
                == Some(combined.totals.scalar_boolean_cells),
        "batching changed actual source work",
    )?;
    let unbatched_packs = unbatched_sum["nominal_processed_row_packs"]
        .as_u64()
        .ok_or("pack counter missing")?;
    require(
        combined.totals.nominal_processed_row_packs <= unbatched_packs,
        "combined nominal pack capacity increased",
    )?;
    let geometry_ms = ms(geometry_start);

    eprintln!("stage: prepare_many, one global allocator boundary and one fixed entry");
    let prepare = Instant::now();
    let prepared = message_proof::prepare_many(program, &names, witnesses)?;
    let prepare_ms = ms(prepare);
    require(
        prepared.bridge.original_components() == 897
            && prepared.bridge.source().components.len() == 910
            && prepared.statement.counts[..897] == expected_counts[..]
            && prepared.statement.counts[897] == 1
            && prepared.validation.messages.len() == 2
            && prepared.validation.pending_native_checks == 0,
        "prepared pair count/entry/native contract differs",
    )?;
    let allocator_rows = prepared
        .statement
        .read_once
        .iter()
        .filter(|r| r.len() > 2 && r[1] == 27)
        .collect::<Vec<_>>();
    require(
        allocator_rows.len() == 2
            && allocator_rows.iter().any(|r| r[0] == 0 && r[2] == 1)
            && allocator_rows
                .iter()
                .any(|r| r[0] == 1 && r[2] == final_owner),
        "pair exposed intermediate allocator authority or reset the stream",
    )?;
    let mut bridge_names = names.clone();
    bridge_names.push("$message_pair_entry".to_owned());
    bridge_names.extend(
        prepared
            .bridge
            .transport_names()
            .map(|name| format!("$message_public::{name}")),
    );
    let bridge_geometry = PreparedGeometry::new(prepared.bridge.source(), &bridge_names)?
        .collect(&prepared.frames, Scan::BooleanRetention)?;
    let profile = Profile {
        boolean: BooleanBackend::Rs64,
        ..Profile::default()
    };
    let build = Instant::now();
    let key = Verifier::from_rcs(prepared.bridge.source(), profile)?;
    let key_ms = ms(build);
    eprintln!("stage: pack and prove genuine two-message aggregate");
    let producer = Instant::now();
    let pack = Instant::now();
    let (header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
    let packed_words = words.len();
    let pack_ms = ms(pack);
    let prove = Instant::now();
    let proof = key.prove_owned(&prepared.statement, &header, words)?;
    let prove_ms = ms(prove);
    let complete_producer_ms = ms(producer);
    let verify = Instant::now();
    require(
        key.verify(&prepared.statement, &header, &proof),
        "actual aggregate proof rejected",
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
        "changed second-message gas claim accepted",
    )?;
    let geometry_report = json!({"scope":"actual source frames; sum of separate counters is geometry only, not two proving times or PCS cost",
        "transaction_indices":[0,2],"separate_source_geometries":separate,
        "unbatched_source_totals_sum":unbatched_sum,"combined_source_geometry":combined,
        "nominal_processed_pack_capacity_removed":unbatched_packs-combined.totals.nominal_processed_row_packs,
        "combined_committed_bridge_geometry":bridge_geometry,
        "geometry_copies":"temporary exact raw-frame copies outside proving; originals consumed once by prepare_many"});
    let mut report = json!({"scope":"one proof of two actual admitted-message cuts P0→Q0 and P2→Q2; transaction1 omitted",
        "transaction_indices":[0,2],"omitted_transaction_indices":[1],"contiguous_prefix":false,
        "outer_transition_between_cuts_verified_here":false,"full_transaction_validity":false,
        "full_block_validity":false,"osaka_validity":false,
        "source_sha256":SOURCE_SHA,"boundaries_sha256":BOUNDARIES_SHA,"witness_sha256":[TX0_SHA,TX2_SHA],
        "independent_indexed_claims":independent_claims,"allocator_chain":[1,295,final_owner],
        "intermediate_allocator_external":false,"one_entry_count":1,"source_components":897,"bridge_components":910,
        "profile":profile,"program_id":format!("{:?}",key.program_id())});
    report.as_object_mut().unwrap().extend(json!({
        "source_visits":prepared.validation.messages.iter().map(|m|m.total_visits).sum::<usize>(),
        "source_witness_words":prepared.validation.messages.iter().map(|m|m.witness_words).sum::<usize>(),
        "pending_native_checks":0,"packed_words":packed_words,"proof_bytes":proof.len(),"proof_sha256":digest(&proof),
        "accepted":true,"changed_second_public_summary_rejected":true
    }).as_object().unwrap().clone());
    report.as_object_mut().unwrap().extend(json!({
        "timing_ms":{"load":load_ms,"source_compile":source_compile_ms,"source_geometry":geometry_ms,
            "prepare_many":prepare_ms,"key":key_ms,"pack":pack_ms,"prove_after_pack":prove_ms,
            "complete_producer":complete_producer_ms,"verify":verify_ms},
        "timing_scope":"one correctness gate only; no repeated benchmark, speedup or full-block extrapolation"
    }).as_object().unwrap().clone());
    fs::create_dir(&output)?;
    for (name, value) in [
        ("geometry.json", geometry_report),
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
        json!({"accepted":true,"transaction_indices":[0,2],"contiguous_prefix":false,"output":output})
    );
    Ok(())
}
