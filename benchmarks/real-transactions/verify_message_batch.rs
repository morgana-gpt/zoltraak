//! Verifier-only binding of typed admitted-message claims to one fixed RCS key.
//! No witness frames, preparation, producer reports or accepted-input flags.
use rcs::{
    Verifier,
    programs::evm::{circuit, message_proof::MessageProofBridge, message_witness::MessageClaim},
    verifier::{BooleanBackend, Header, Profile},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Instant};

const SOURCE_SHA: &str = "7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd";
const PROGRAM_ID: &str = "Digest([151, 85, 170, 58, 61, 23, 63, 224, 225, 246, 112, 119, 214, 44, 111, 244, 228, 94, 137, 26, 4, 240, 78, 166, 227, 60, 180, 109, 231, 244, 152, 12])";
const ORIGINAL_COMPONENTS: usize = 897;
const BRIDGE_COMPONENTS: usize = 910;
const MAX_MESSAGES: usize = 30;
const MAX_TOTAL_VISITS: u64 = 10_000_000;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

fn require(condition: bool, reason: &str) -> Outcome<()> {
    if condition { Ok(()) } else { Err(reason.into()) }
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn bounded(path: &str, maximum: u64) -> Outcome<Vec<u8>> {
    let file = fs::File::open(path)?;
    require(file.metadata()?.len() <= maximum, "input exceeds fixed byte bound")?;
    use std::io::Read;
    let mut bytes = vec![];
    file.take(maximum + 1).read_to_end(&mut bytes)?;
    require(bytes.len() as u64 <= maximum, "input grew beyond fixed byte bound")?;
    Ok(bytes)
}
fn ms(start: Instant) -> f64 { start.elapsed().as_secs_f64() * 1000. }

fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    require(args.len() == 6, "FIXED_SOURCE CLAIMS_JSON COUNTS_JSON HEADER_JSON PROOF_BIN FRESH_OUTPUT")?;
    let output = Path::new(&args[5]);
    require(!output.exists(), "fresh verification output required")?;
    let source_bytes = bounded(&args[0], 512 << 20)?;
    require(sha(&source_bytes) == SOURCE_SHA, "source outside the single fixed verifier policy")?;
    let claims_bytes = bounded(&args[1], 16 << 20)?;
    let counts_bytes = bounded(&args[2], 1 << 20)?;
    let header_bytes = bounded(&args[3], 16 << 20)?;
    let proof = bounded(&args[4], 64 << 20)?;
    let mut claims: Vec<MessageClaim> = serde_json::from_slice(&claims_bytes)?;
    let counts: Vec<Vec<u32>> = serde_json::from_slice(&counts_bytes)?;
    let header: Header = serde_json::from_slice(&header_bytes)?;
    require(!proof.is_empty(), "empty proof")?;
    require(!claims.is_empty() && claims.len() <= MAX_MESSAGES && counts.len() == claims.len(),
        "claim/count table outside bounded message domain")?;
    let mut total_visits = 0u64;
    for (claim, row) in claims.iter().zip(&counts) {
        require(row.len() == ORIGINAL_COMPONENTS, "original public count-vector width")?;
        // The pinned original source has no public NativeReceiptV1 emitter.
        // A worker/guarded source requires a separately reviewed fixed policy.
        require(claim.native_receipts.is_empty(), "native receipt unsupported by this fixed source policy")?;
        for &count in row {
            total_visits = total_visits.checked_add(u64::from(count)).ok_or("visit-count overflow")?;
        }
    }
    require(total_visits <= MAX_TOTAL_VISITS, "public visit counts exceed policy bound")?;
    eprintln!("stage: compile pinned original source and typed public bridge");
    let compile = Instant::now();
    let (program, names) = circuit::compile(std::str::from_utf8(&source_bytes)?, 0)?;
    require(names.len() == ORIGINAL_COMPONENTS && program.source.components.len() == ORIGINAL_COMPONENTS,
        "fixed original source population")?;
    let bridge = MessageProofBridge::new(program.source)?;
    require(bridge.original_components() == ORIGINAL_COMPONENTS
        && bridge.source().components.len() == BRIDGE_COMPONENTS, "fixed public bridge population")?;
    let statement = bridge.statement_many(&claims, &counts)?;
    require(statement.counts[ORIGINAL_COMPONENTS] == 1 && statement.public_input.is_empty()
        && statement.initial_ram.is_empty() && statement.final_ram.is_empty(),
        "fixed one-entry typed boundary policy")?;
    let source_compile_ms = ms(compile);
    let profile = Profile { boolean: BooleanBackend::Rs64, ..Profile::default() };
    let key_start = Instant::now();
    let key = Verifier::from_rcs(bridge.source(), profile)?;
    require(format!("{:?}", key.program_id()) == PROGRAM_ID, "fixed program/key identity mismatch")?;
    let key_ms = ms(key_start);
    eprintln!("stage: final fixed-key Verifier::verify on reconstructed statement");
    let verify_start = Instant::now();
    require(key.verify(&statement, &header, &proof), "aggregate message proof rejected")?;
    let verify_ms = ms(verify_start);
    let verified_claims = serde_json::to_vec(&claims)?;
    let verified_statement = serde_json::to_vec(&statement)?;
    let canonical_counts = serde_json::to_vec(&counts)?;
    // Cheap same-proof control: only a structurally valid PUBLIC claim changes.
    // It is rebuilt through the same typed statement API and final verifier.
    let last = claims.last_mut().ok_or("missing last claim")?;
    last.expected.summary.unused_gas ^= 1;
    let changed_claims_sha = sha(&serde_json::to_vec(&claims)?);
    let changed_statement = bridge.statement_many(&claims, &counts)?;
    let reject_start = Instant::now();
    require(!key.verify(&changed_statement, &header, &proof), "altered public gas claim accepted")?;
    let altered_claim_verify_ms = ms(reject_start);
    let report = json!({
        "schema_version":1,
        "scope":"Fixed-key admitted-message aggregate verification only; no transaction/state-chain/block validation",
        "source_sha256":SOURCE_SHA,"program_id":PROGRAM_ID,"profile":profile,
        "original_components":ORIGINAL_COMPONENTS,"bridge_components":BRIDGE_COMPONENTS,
        "messages":counts.len(),"original_visits":total_visits,"one_entry_count":1,
        "input_sha256":{"claims":sha(&claims_bytes),"counts":sha(&counts_bytes),
            "header":sha(&header_bytes),"proof":sha(&proof)},
        "verified_claims_sha256":sha(&verified_claims),
        "verified_statement_sha256":sha(&verified_statement),"canonical_counts_sha256":sha(&canonical_counts),
        "proof_bytes":proof.len(),"final_verifier_accepted":true,
        "altered_claim_rejected":true,"altered_claims_sha256":changed_claims_sha,
        "pending_native_checks":0,"native_policy":"Receipts forbidden under this fixed original key; no recovery performed",
        "outer_obligations":["signature/admission","prepared/message/fee state chain","receipts/bloom",
            "withdrawals/header commitments","fork/source semantic compatibility","parent consensus authentication"],
        "no_witness_frames":true,"no_prepare_many":true,"no_prover_invoked":true,
        "full_transaction_validity":false,"full_block_validity":false,"osaka_validity":false,
        "timing_ms":{"source_compile":source_compile_ms,"key":key_ms,"verify":verify_ms,
            "altered_claim_verify":altered_claim_verify_ms},
        "timing_scope":"Single correctness gate; not a performance benchmark"
    });
    fs::create_dir(output)?;
    fs::write(output.join("verified-claims.json"), &verified_claims)?;
    fs::write(output.join("verified-statement.json"), &verified_statement)?;
    fs::write(output.join("canonical-counts.json"), &canonical_counts)?;
    fs::write(output.join("verification.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{}", json!({"final_verifier_accepted":true,"altered_claim_rejected":true,
        "verified_claims_sha256":sha(&verified_claims),"verified_statement_sha256":sha(&verified_statement)}));
    Ok(())
}
