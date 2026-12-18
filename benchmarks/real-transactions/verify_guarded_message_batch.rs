//! Verifier-only fixed guarded898/Rs64 policy. No frames or prover are inputs.
//! Verified native receipt bytes still require independent ECRECOVER recovery.
use rcs::{
    Verifier,
    programs::evm::{
        circuit, ecrecover, message_proof::MessageProofBridge, message_witness::MessageClaim,
        restricted_shanghai,
    },
    verifier::{BooleanBackend, Header, Profile},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Instant};

const SOURCE_SHA: &str = "b97ccaaf7919986f81a8808a50f5c40df53d86291fb5ca93d2bd71ecb70b7322";
const WORKER_SHA: &str = "c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff";
const PROGRAM_ID: &str = "Digest([177, 114, 169, 47, 4, 205, 143, 182, 68, 234, 231, 107, 82, 72, 192, 123, 186, 43, 219, 75, 99, 88, 108, 40, 206, 187, 13, 151, 27, 199, 217, 245])";
const SOURCE_COMPONENTS: usize = 898;
const BRIDGE_COMPONENTS: usize = 912;
const MAX_MESSAGES: usize = 30;
const MAX_TOTAL_VISITS: u64 = 10_000_000;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn require(ok: bool, reason: &str) -> Outcome<()> {
    if ok { Ok(()) } else { Err(reason.into()) }
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn bounded(path: &str, maximum: u64) -> Outcome<Vec<u8>> {
    let file = fs::File::open(path)?;
    require(
        file.metadata()?.len() <= maximum,
        "input exceeds fixed byte bound",
    )?;
    use std::io::Read;
    let mut bytes = vec![];
    file.take(maximum + 1).read_to_end(&mut bytes)?;
    require(
        bytes.len() as u64 <= maximum,
        "input grew beyond fixed byte bound",
    )?;
    Ok(bytes)
}
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}

fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    require(
        args.len() == 7,
        "FIXED_GUARDED_SOURCE FIXED_WORKER CLAIMS_JSON COUNTS_JSON HEADER_JSON PROOF_BIN FRESH_OUTPUT",
    )?;
    let output = Path::new(&args[6]);
    require(!output.exists(), "fresh verification output required")?;
    let source_bytes = bounded(&args[0], 512 << 20)?;
    let worker_bytes = bounded(&args[1], 16 << 20)?;
    require(
        sha(&source_bytes) == SOURCE_SHA && sha(&worker_bytes) == WORKER_SHA,
        "source/worker outside fixed guarded verifier policy",
    )?;
    let claims_bytes = bounded(&args[2], 16 << 20)?;
    let counts_bytes = bounded(&args[3], 1 << 20)?;
    let header_bytes = bounded(&args[4], 16 << 20)?;
    let proof = bounded(&args[5], 64 << 20)?;
    let mut claims: Vec<MessageClaim> = serde_json::from_slice(&claims_bytes)?;
    let counts: Vec<Vec<u32>> = serde_json::from_slice(&counts_bytes)?;
    let header: Header = serde_json::from_slice(&header_bytes)?;
    require(
        !proof.is_empty()
            && !claims.is_empty()
            && claims.len() <= MAX_MESSAGES
            && counts.len() == claims.len(),
        "proof/claim/count table outside bounded domain",
    )?;
    let mut total_visits = 0u64;
    let mut worker_visits = 0u64;
    let mut pending_native = 0u64;
    for (claim, row) in claims.iter().zip(&counts) {
        require(
            row.len() == SOURCE_COMPONENTS,
            "guarded public count-vector width",
        )?;
        for &count in row {
            total_visits = total_visits
                .checked_add(u64::from(count))
                .ok_or("visit-count overflow")?;
        }
        worker_visits = worker_visits
            .checked_add(u64::from(row[897]))
            .ok_or("native-worker count overflow")?;
        pending_native = pending_native
            .checked_add(u64::try_from(claim.native_receipts.len())?)
            .ok_or("native receipt count overflow")?;
    }
    require(
        total_visits <= MAX_TOTAL_VISITS && worker_visits == pending_native,
        "visit/receipt counts outside fixed policy",
    )?;
    eprintln!("stage: compile fixed guarded source/worker and reconstruct typed public bridge");
    let compile = Instant::now();
    let (program, names) = circuit::compile_with_appended_workers(
        std::str::from_utf8(&source_bytes)?,
        0,
        std::str::from_utf8(&worker_bytes)?,
    )?;
    require(
        names.len() == SOURCE_COMPONENTS
            && program.source.components.len() == SOURCE_COMPONENTS
            && names[897] == ecrecover::SUCCESS_COMPONENT,
        "fixed guarded source/worker population",
    )?;
    let tail = restricted_shanghai::audit_rust_tail(&program.source, &names)?;
    let bridge = MessageProofBridge::new(program.source)?;
    require(
        bridge.original_components() == SOURCE_COMPONENTS
            && bridge.source().components.len() == BRIDGE_COMPONENTS
            && bridge
                .transport_names()
                .any(|name| name == "native_receipt_v1"),
        "fixed native-aware bridge policy",
    )?;
    // This checks typed receipt shapes/run/uniqueness and every other boundary
    // schema. It does NOT check secp recovery or transaction/block semantics.
    let statement = bridge.statement_many(&claims, &counts)?;
    require(
        statement.counts[SOURCE_COMPONENTS] == 1
            && statement.public_input.is_empty()
            && statement.initial_ram.is_empty()
            && statement.final_ram.is_empty(),
        "fixed one-entry typed boundary policy",
    )?;
    let source_compile_ms = ms(compile);
    let profile = Profile {
        boolean: BooleanBackend::Rs64,
        ..Profile::default()
    };
    let key_start = Instant::now();
    let key = Verifier::from_rcs(bridge.source(), profile)?;
    require(
        format!("{:?}", key.program_id()) == PROGRAM_ID,
        "fixed guarded program/key identity mismatch",
    )?;
    let key_ms = ms(key_start);
    eprintln!("stage: final fixed-key verification; native recovery remains separate");
    let verify = Instant::now();
    require(
        key.verify(&statement, &header, &proof),
        "guarded message aggregate proof rejected",
    )?;
    let verify_ms = ms(verify);
    let verified_claims = serde_json::to_vec(&claims)?;
    let verified_statement = serde_json::to_vec(&statement)?;
    let canonical_counts = serde_json::to_vec(&counts)?;
    let receipts = claims
        .iter()
        .flat_map(|claim| claim.native_receipts.iter().cloned())
        .collect::<Vec<_>>();
    let verified_receipts = serde_json::to_vec(&receipts)?;
    let last = claims.last_mut().ok_or("missing last claim")?;
    last.expected.summary.unused_gas ^= 1;
    let changed_claims_sha = sha(&serde_json::to_vec(&claims)?);
    let changed_statement = bridge.statement_many(&claims, &counts)?;
    let reject = Instant::now();
    require(
        !key.verify(&changed_statement, &header, &proof),
        "altered public gas claim accepted",
    )?;
    let altered_claim_verify_ms = ms(reject);
    let mut report = json!({"schema_version":1,
        "scope":"Fixed guarded898 admitted-message aggregate verification; no transaction/state-chain/block validation",
        "source_sha256":SOURCE_SHA,"worker_sha256":WORKER_SHA,"program_id":PROGRAM_ID,"profile":profile,
        "historical_components":897,"original_components":SOURCE_COMPONENTS,"bridge_components":BRIDGE_COMPONENTS,
        "messages":counts.len(),"original_visits":total_visits,"one_entry_count":1,"rust_tail_audit":tail,
        "input_sha256":{"claims":sha(&claims_bytes),"counts":sha(&counts_bytes),"header":sha(&header_bytes),"proof":sha(&proof)},
        "verified_claims_sha256":sha(&verified_claims),"verified_statement_sha256":sha(&verified_statement),
        "canonical_counts_sha256":sha(&canonical_counts),"pending_native_receipts_sha256":sha(&verified_receipts),
        "proof_bytes":proof.len(),"final_verifier_accepted":true,"altered_claim_rejected":true,"altered_claims_sha256":changed_claims_sha});
    report.as_object_mut().unwrap().extend(json!({"pending_native_checks":pending_native,"native_worker_visits":worker_visits,
        "native_crypto_verified":false,
        "native_policy":"Fixed source binds receipt shape/gas/input/output bytes; independent ECRECOVER recovery remains mandatory",
        "count_scope":"Proof binds checked aggregate source counts; supplied per-message decomposition is not separately authenticated",
        "outer_obligations":["signature/admission","prepared/message/fee state chain","native recovery","receipts/bloom",
            "withdrawals/header commitments","fork/source semantic compatibility","parent consensus authentication"],
        "no_witness_frames":true,"no_prepare_many":true,"no_prover_invoked":true,
        "full_transaction_validity":false,"full_block_validity":false,"osaka_validity":false,
        "timing_ms":{"source_compile":source_compile_ms,"key":key_ms,"verify":verify_ms,"altered_claim_verify":altered_claim_verify_ms},
        "timing_scope":"Single correctness gate; not a performance benchmark"}).as_object().unwrap().clone());
    fs::create_dir(output)?;
    for (name, bytes) in [
        ("verified-claims.json", verified_claims),
        ("verified-statement.json", verified_statement),
        ("canonical-counts.json", canonical_counts),
        ("pending-native-receipts.json", verified_receipts),
    ] {
        fs::write(output.join(name), bytes)?;
    }
    fs::write(
        output.join("verification.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!(
        "{}",
        json!({"final_verifier_accepted":true,"altered_claim_rejected":true,
        "pending_native_checks":pending_native,"native_crypto_verified":false})
    );
    Ok(())
}
