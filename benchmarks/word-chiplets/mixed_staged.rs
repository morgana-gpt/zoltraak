//! Exact skewed ADD/AND fixture, current composed opening versus explicit stages.
#[allow(dead_code)]
#[path = "mixed_add_and.rs"]
mod fixture;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use serde_json::json;
use std::{path::PathBuf, time::Instant};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("FRESH_OUTPUT RETAINED_DIRECT_SALT1_ANCHOR".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let counts = fixture::counts("skewed")?;
    let (direct, direct_meta) = fixture::word_key(&counts, "direct")?;
    let (staged, staged_meta) = fixture::word_key(&counts, "staged")?;
    let mut samples = vec![];
    for salt in 0..4 {
        let (frames, checksum, generation_ms) = fixture::witness(&counts, salt);
        for mode in if salt % 2 == 0 {
            ["direct", "staged"]
        } else {
            ["staged", "direct"]
        } {
            let key = if mode == "direct" { &direct } else { &staged };
            let started = Instant::now();
            let (proof, profile) = key.prove_profiled(&frames)?;
            let outer_ms = ms(started);
            let started = Instant::now();
            assert!(key.verify(&proof));
            let verify_ms = ms(started);
            if mode == "direct" && salt == 1 {
                assert_eq!(
                    proof,
                    std::fs::read(&args[1])?,
                    "same direct fixture anchor"
                );
            }
            std::fs::write(
                out.join("proofs").join(format!("{mode}-{salt}.proof")),
                &proof,
            )?;
            samples.push(json!({"mode":mode,"salt":salt,"warmup":salt==0,"checksum_noncryptographic":checksum,
                "generation_ms":generation_ms,"outer_ms":outer_ms,"verify_ms":verify_ms,"proof_bytes":proof.len(),
                "profile":profile,"accepted":true}));
        }
    }
    let (frames, _, _) = fixture::witness(&counts, 1);
    let mut diagnostics = vec![];
    for (mode, key) in [("direct", &direct), ("staged", &staged)] {
        let trace = trace_profile::Profile::default();
        let started = Instant::now();
        let (proof, profile) = tracing::subscriber::with_default(trace.clone(), || {
            let _all =
                tracing::info_span!("Matched skewed composed or staged word proof").entered();
            key.prove_profiled(&frames)
        })?;
        let outer_ms = ms(started);
        assert_eq!(
            proof,
            std::fs::read(out.join("proofs").join(format!("{mode}-1.proof")))?,
            "trace bytes"
        );
        assert!(key.verify(&proof));
        diagnostics.push(json!({"mode":mode,"outer_ms":outer_ms,"profile":profile,"byte_identical":true,
            "span_totals":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()}));
    }
    let mut negatives = vec![];
    // First ADD, first AND and the entry stay at source indices 0,129,1.
    for (reason, component, column) in [
        ("wrong_add", 0, 2),
        ("wrong_and", 129, 2),
        ("wrong_nonce", 1, 0),
    ] {
        let mut bad = frames.clone();
        bad[component][0][column] ^= 1;
        for (mode, key) in [("direct", &direct), ("staged", &staged)] {
            let proof = key.prove(&bad)?;
            assert!(!key.verify(&proof));
            std::fs::write(
                out.join("proofs")
                    .join(format!("false-{mode}-{reason}.proof")),
                proof,
            )?;
            negatives.push(json!({"mode":mode,"reason":reason,"rejected":true}));
        }
    }
    let report = json!({"scope":"same skewed ADD/AND source frames, full composed vs T2/M/T1/ordinary-PCS opening; no hint or protocol rewrite",
        "layout":"skewed","family_totals":{"ADD":262144,"AND":262144},"counts":counts,"primary_words":1572865,
        "entry_tuple":[0,1,0xfedcba9876543210u64],"allocator":"system","native_workers":parallel::num_threads(),
        "rayon_workers":rayon::current_num_threads(),"log_inv_rate":1,"challenge_field_bits":128,"pinned_round_target_bits":125,
        "warmups_per_mode":1,"fresh_measured_salts_per_mode":3,"complete_sampled_proofs":8,
        "traced_byte_identical_proofs":2,"retained_direct_anchor":1,"actual_false_proof_rejections":6,
        "direct_key":direct_meta,"staged_key":staged_meta,"samples":samples,"diagnostics":diagnostics,"negative_controls":negatives});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"complete_sampled_proofs":8,"traced_byte_identical_proofs":2,
        "retained_direct_anchor":1,"actual_false_proof_rejections":6})
    );
    Ok(())
}
