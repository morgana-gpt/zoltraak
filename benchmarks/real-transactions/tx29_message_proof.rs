//! Genuine old-single-tiling/Rs64 proof for the real tx29 message P/Q cut.
//! Other transactions and the enclosing preparation/fee composition remain open.
use rcs::{Verifier, programs::evm::{circuit, message_proof, message_witness::{MessageClaim, MessageWitness},
    validate, visit_geometry::{PreparedGeometry, Scan}}, verifier::{BooleanBackend, Profile, pack_frames}};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, time::Instant};

fn digest(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

fn main() -> Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4); parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 4 { return Err("SOURCE_JSON ACTUAL_INPUT_JSON WITNESS_JSON FRESH_OUTPUT".into()); }
    let output = PathBuf::from(&args[3]);
    if output.exists() { return Err("fresh output required".into()); }
    let source_bytes = std::fs::read(&args[0])?;
    let input_bytes = std::fs::read(&args[1])?;
    let witness_bytes = std::fs::read(&args[2])?;
    let input: Value = serde_json::from_slice(&input_bytes)?;
    let witness: MessageWitness = serde_json::from_slice(&witness_bytes)?;
    let independent: MessageClaim = serde_json::from_value(json!({
        "admission":input["admission"], "old_root":input["old_root"], "new_root":input["new_root"],
        "initial_next_owner":1, "final_next_owner":witness.claim.final_next_owner,
        "expected":input["expected"]}))?;
    assert_eq!(serde_json::to_value(&witness.claim)?, serde_json::to_value(&independent)?);
    assert!(witness.claim.native_receipts.is_empty());
    let (program, names) = circuit::compile(&String::from_utf8(source_bytes.clone())?, 0)?;
    assert_eq!(names.len(), 897);
    let geometry = PreparedGeometry::new(&program.source, &names)?.collect(&witness.frames, Scan::BooleanRetention)?;
    assert_eq!(geometry.totals.boolean_retention.as_ref().unwrap().violated_boolean_cells, 0);
    let prepared = message_proof::prepare_many(program, &names, vec![witness])?;
    assert_eq!(prepared.validation.pending_native_checks, 0);
    let original = prepared.bridge.original_components();
    assert_eq!(prepared.statement.counts[original], 1);
    let single = prepared.bridge.statement(&independent, &prepared.statement.counts[..original])?;
    assert_eq!(single, prepared.statement, "one-claim aggregate must preserve the single statement exactly");
    let duplicate: MessageClaim = serde_json::from_value(serde_json::to_value(&independent)?)?;
    assert!(rcs::programs::evm::message_batch::boundaries_many(&[independent, duplicate]).is_err());
    std::fs::create_dir_all(&output)?;
    std::fs::write(output.join("geometry.json"), serde_json::to_vec_pretty(&geometry)?)?;
    std::fs::write(output.join("aggregate-validation.json"), serde_json::to_vec_pretty(&prepared.validation)?)?;
    let profile = Profile { boolean: BooleanBackend::Rs64, ..Profile::default() };
    let started = Instant::now();
    let key = Verifier::from_rcs(prepared.bridge.source(), profile)?;
    let key_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    let (header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
    let pack_ms = started.elapsed().as_secs_f64() * 1000.;
    let packed_words = words.len();
    let started = Instant::now();
    let proof = key.prove_owned(&prepared.statement, &header, words)?;
    let prove_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    assert!(key.verify(&prepared.statement, &header, &proof));
    let verify_ms = started.elapsed().as_secs_f64() * 1000.;
    std::fs::write(output.join("proof.bin"), &proof)?;
    std::fs::write(output.join("statement.json"), serde_json::to_vec_pretty(&prepared.statement)?)?;
    std::fs::write(output.join("header.json"), serde_json::to_vec_pretty(&header)?)?;
    std::fs::write(output.join("accepted.json"), serde_json::to_vec_pretty(&json!({"accepted":true,
        "proof_bytes":proof.len(),"proof_sha256":digest(&proof),"program_id":format!("{:?}",key.program_id()),
        "scope":"real tx29 message cut only; no enclosing raw transaction/block proof"}))?)?;
    let mut false_statement = prepared.statement.clone();
    false_statement.read_once[0][1] ^= 1;
    assert!(!key.verify(&false_statement, &header, &proof));
    let mut trailing = proof.clone(); trailing.push(0);
    assert!(!key.verify(&prepared.statement, &header, &trailing));
    assert!(!key.verify(&prepared.statement, &header, &proof[..proof.len()-1].to_vec()));
    // The schema adapter has no local equations. Alter its old-root payload
    // while retaining the independently derived public claim: only actual
    // permutation/read-once closure can reject this all-local-valid forgery.
    let roots = prepared.bridge.transport_names().position(|name| name == "state_roots").ok_or("state-root schema missing")?;
    let mut false_frames = prepared.frames.clone();
    false_frames[original + 1 + roots][0][4] ^= 1;
    validate::local_frames(prepared.bridge.source(), &false_frames)?;
    let (false_header, false_words) = pack_frames(key.program(), &false_frames, vec![])?;
    let false_result = match key.prove_owned(&prepared.statement, &false_header, false_words) {
        Ok(false_proof) => {
            assert!(!key.verify(&prepared.statement, &false_header, &false_proof));
            std::fs::write(output.join("rejected-old-root-proof.bin"), &false_proof)?;
            json!({"returned_proof":true,"verification_rejected":true,"proof_bytes":false_proof.len()})
        }
        Err(error) => json!({"returned_proof":false,"prover_rejected":true,"error":error.to_string()}),
    };
    let report = json!({"scope":"real transaction29 admitted-message P/Q cut; no proofs for transactions0..28 or enclosing raw-transaction/block composition",
        "source_sha256":digest(&source_bytes),"input_sha256":digest(&input_bytes),"witness_sha256":digest(&witness_bytes),
        "profile":profile,"program_id":format!("{:?}",key.program_id()),"original_components":original,
        "total_components":prepared.bridge.source().components.len(),"source_visits":prepared.validation.messages[0].total_visits,
        "source_witness_words":prepared.validation.messages[0].witness_words,"keccak_permutations":prepared.validation.messages[0].keccak_permutations,
        "pending_native_checks":0,"one_entry_count":prepared.statement.counts[original],"single_vs_many_statement_exact":true,
        "duplicate_run_rejected":true,"accepted":true,"changed_public_statement_rejected":true,
        "trailing_proof_rejected":true,"truncated_proof_rejected":true,"all_local_valid_false_old_root":false_result,
        "proof_bytes":proof.len(),"proof_sha256":digest(&proof),"packed_words":packed_words,
        "key_ms":key_ms,"pack_ms":pack_ms,"prove_ms":prove_ms,"verify_ms":verify_ms,
        "timing_scope":"single acceptance gate, no warmup/repeated benchmark; key/WG/verification excluded from prove_ms",
        "outer_boundary":"real host-derived P29/Q29 with separate checked preparation/fees; proof binds the admitted message only"});
    std::fs::write(output.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{}",json!({"accepted":true,"output":output,"proof_bytes":proof.len(),"scope":report["scope"]}));
    Ok(())
}
