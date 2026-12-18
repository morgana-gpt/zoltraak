//! Complete old-single-tiling/Rs64 proof for one indexed actual admitted message.
//! Raw signed-transaction preparation, fees and block composition remain separate.
#[path = "message_claim.rs"]
mod message_claim;

use rcs::{
    Verifier,
    programs::evm::{
        circuit, message_proof,
        message_witness::MessageWitness,
        visit_geometry::{PreparedGeometry, Scan},
    },
    verifier::{BooleanBackend, Profile, pack_frames},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, time::Instant};

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 7 {
        return Err("SOURCE_JSON WORKER_JSON_OR_DASH BOUNDARIES_JSON INDEX INITIAL_OWNER CLOSED_WITNESS_JSON FRESH_OUTPUT".into());
    }
    let index: usize = args[3].parse()?;
    let initial_owner: u64 = args[4].parse()?;
    let output = PathBuf::from(&args[6]);
    if output.exists() {
        return Err("fresh proof output required".into());
    }
    let source_bytes = std::fs::read(&args[0])?;
    let boundary_bytes = std::fs::read(&args[2])?;
    let witness_bytes = std::fs::read(&args[5])?;
    let boundaries: Value = serde_json::from_slice(&boundary_bytes)?;
    let witness: MessageWitness = serde_json::from_slice(&witness_bytes)?;
    let admission = serde_json::from_value(serde_json::to_value(&witness.claim.admission)?)?;
    let independent = message_claim::assemble(
        &boundaries,
        index,
        admission,
        &[27, initial_owner],
        &[27, witness.claim.final_next_owner],
        vec![],
    )?;
    assert_eq!(
        serde_json::to_value(&witness.claim)?,
        serde_json::to_value(&independent)?
    );
    assert!(witness.claim.native_receipts.is_empty());
    eprintln!("stage: compile indexed components and collect actual geometry");
    let worker_bytes = if args[1] == "-" {
        None
    } else {
        Some(std::fs::read(&args[1])?)
    };
    let source = std::str::from_utf8(&source_bytes)?;
    let (program, names) = if let Some(worker) = &worker_bytes {
        circuit::compile_with_appended_workers(source, 0, std::str::from_utf8(worker)?)?
    } else {
        circuit::compile(source, 0)?
    };
    assert_eq!(names.len(), if worker_bytes.is_some() { 898 } else { 897 });
    let geometry = PreparedGeometry::new(&program.source, &names)?
        .collect(&witness.frames, Scan::BooleanRetention)?;
    assert_eq!(
        geometry
            .totals
            .boolean_retention
            .as_ref()
            .unwrap()
            .violated_boolean_cells,
        0
    );
    let prepared = message_proof::prepare_many(program, &names, vec![witness])?;
    assert_eq!(prepared.validation.pending_native_checks, 0);
    let original = prepared.bridge.original_components();
    assert_eq!(prepared.statement.counts[original], 1);
    let single = prepared
        .bridge
        .statement(&independent, &prepared.statement.counts[..original])?;
    assert_eq!(single, prepared.statement);
    std::fs::create_dir(&output)?;
    std::fs::write(
        output.join("geometry.json"),
        serde_json::to_vec_pretty(&geometry)?,
    )?;
    std::fs::write(
        output.join("aggregate-validation.json"),
        serde_json::to_vec_pretty(&prepared.validation)?,
    )?;
    let profile = Profile {
        boolean: BooleanBackend::Rs64,
        ..Profile::default()
    };
    eprintln!("stage: verifier key");
    let start = Instant::now();
    let key = Verifier::from_rcs(prepared.bridge.source(), profile)?;
    let key_ms = start.elapsed().as_secs_f64() * 1000.;
    eprintln!("stage: pack actual frames");
    let start = Instant::now();
    let (header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
    let pack_ms = start.elapsed().as_secs_f64() * 1000.;
    let packed_words = words.len();
    eprintln!("stage: complete proof");
    let start = Instant::now();
    let proof = key.prove_owned(&prepared.statement, &header, words)?;
    let prove_ms = start.elapsed().as_secs_f64() * 1000.;
    eprintln!("stage: verify complete proof");
    let start = Instant::now();
    assert!(key.verify(&prepared.statement, &header, &proof));
    let verify_ms = start.elapsed().as_secs_f64() * 1000.;
    let mut changed = prepared.statement.clone();
    changed.read_once[0][1] ^= 1;
    assert!(!key.verify(&changed, &header, &proof));
    std::fs::write(output.join("proof.bin"), &proof)?;
    std::fs::write(
        output.join("statement.json"),
        serde_json::to_vec_pretty(&prepared.statement)?,
    )?;
    std::fs::write(
        output.join("header.json"),
        serde_json::to_vec_pretty(&header)?,
    )?;
    let report = json!({
        "scope":"indexed actual admitted-message P_i/Q_i only; no enclosing signed-transaction or block proof",
        "transaction_index":index,"initial_owner":initial_owner,
        "worker_sha256":worker_bytes.as_ref().map(|bytes|digest(bytes)),
        "source_sha256":digest(&source_bytes),"boundaries_sha256":digest(&boundary_bytes),
        "witness_sha256":digest(&witness_bytes),"profile":profile,
        "program_id":format!("{:?}",key.program_id()),"original_components":original,
        "total_components":prepared.bridge.source().components.len(),
        "source_visits":prepared.validation.messages[0].total_visits,
        "source_witness_words":prepared.validation.messages[0].witness_words,
        "keccak_permutations":prepared.validation.messages[0].keccak_permutations,
        "wide_integer_products":prepared.validation.messages[0].wide_integer_products,
        "pending_native_checks":0,"one_entry_count":prepared.statement.counts[original],
        "single_vs_many_statement_exact":true,"accepted":true,
        "changed_public_statement_rejected":true,"proof_bytes":proof.len(),
        "proof_sha256":digest(&proof),"packed_words":packed_words,
        "key_ms":key_ms,"pack_ms":pack_ms,"prove_ms":prove_ms,"verify_ms":verify_ms,
        "timing_scope":"single correctness gate, no warm/repeated benchmark; key, witness generation and verification excluded from prove_ms",
        "full_transaction_validity":false,"full_block_validity":false
    });
    std::fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!(
        "{}",
        json!({"accepted":true,"output":output,"proof_bytes":proof.len()})
    );
    Ok(())
}
