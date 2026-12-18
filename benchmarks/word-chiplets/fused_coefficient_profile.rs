//! One exact homogeneous full-proof diagnostic, not a new benchmark matrix.
#[allow(dead_code)]
#[path = "old_new_add.rs"]
mod addition;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use serde_json::json;
use std::{alloc::System, path::PathBuf, time::Instant};
#[global_allocator]
static ALLOCATOR: System = System;
const COUNT: u32 = 1 << 20;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("FRESH_OUTPUT RETAINED_FUSED_SALT1_PROOF".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("fresh output required".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    let (key, metadata) = addition::word_key(COUNT)?;
    let key = key.with_fused_frontier_secondary();
    let (warm, _, _) = addition::witness(COUNT, 0);
    let proof = key.prove(&warm)?;
    assert!(key.verify(&proof));
    drop(warm);
    drop(proof);
    let (mut frames, checksum, generation_ms) = addition::witness(COUNT, 1);
    let trace = trace_profile::Profile::default();
    let started = Instant::now();
    let (proof, profile) = tracing::subscriber::with_default(trace.clone(), || {
        let _all = tracing::info_span!("Exact homogeneous fused complete proof").entered();
        key.prove_profiled(&frames)
    })?;
    let outer_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    assert!(key.verify(&proof));
    let verify_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(
        proof,
        std::fs::read(&args[1])?,
        "retained homogeneous fused bytes"
    );
    std::fs::write(out.join("salt1.proof"), &proof)?;
    frames[0][0][2] ^= 1;
    let bad = key.prove(&frames)?;
    assert!(!key.verify(&bad));
    std::fs::write(out.join("wrong-sum.proof"), &bad)?;
    let mut trailing = proof.clone();
    trailing.push(0);
    assert!(!key.verify(&trailing));
    let report = json!({"scope":"one warmed complete homogeneous ADD diagnostic; trace-neutral byte checks, not medians","count":COUNT,"salt":1,"entry_nonce":0xfedcba9876543210u64,"allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"checksum_noncryptographic":checksum,"generation_ms":generation_ms,"outer_ms":outer_ms,"verify_ms":verify_ms,"retained_stream_identical":true,"actual_false_sum_proof_rejected":true,"trailing_rejected":true,"metadata":metadata,"profile":profile,"span_totals":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"retained_homogeneous_fused_stream_identical":true,"actual_false_proof_rejected":true,"outer_ms":outer_ms})
    );
    Ok(())
}
