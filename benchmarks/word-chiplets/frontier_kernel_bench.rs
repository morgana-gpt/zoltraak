//! One warmup + three salted complete staged proofs on the exact skew fixture.
#[allow(dead_code)]
#[path = "mixed_add_and.rs"]
mod fixture;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use serde_json::json;
use std::{path::PathBuf, time::Instant};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn main() -> Outcome<()> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("FRESH_OUTPUT")?);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let counts = fixture::counts("skewed")?;
    let (program, key) = fixture::word_key(&counts, "staged")?;
    let mut samples = vec![];
    for salt in 0..4 {
        let (frames, checksum, generation_ms) = fixture::witness(&counts, salt);
        let started = Instant::now();
        let (proof, profile) = program.prove_profiled(&frames)?;
        let outer_ms = started.elapsed().as_secs_f64() * 1000.;
        let started = Instant::now();
        assert!(program.verify(&proof));
        let verify_ms = started.elapsed().as_secs_f64() * 1000.;
        std::fs::write(out.join(format!("salt{salt}.proof")), &proof)?;
        samples.push(json!({"salt":salt,"warmup":salt==0,"checksum_noncryptographic":checksum,
            "generation_ms":generation_ms,"outer_ms":outer_ms,"verify_ms":verify_ms,"profile":profile,"proof_bytes":proof.len()}));
    }
    let (frames, _, _) = fixture::witness(&counts, 1);
    let trace = trace_profile::Profile::default();
    let started = Instant::now();
    let (proof, profile) = tracing::subscriber::with_default(trace.clone(), || {
        let _all = tracing::info_span!("Warmed exact skewed frontier kernel diagnostic").entered();
        program.prove_profiled(&frames)
    })?;
    let outer_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(
        proof,
        std::fs::read(out.join("salt1.proof"))?,
        "diagnostic bytes"
    );
    assert!(program.verify(&proof));
    let report = json!({"scope":"complete same-key/proof skewed staged parent/candidate benchmark; independent build artifacts",
        "warmups":1,"measured_fresh_salts":3,"key":key,"samples":samples,"diagnostic":{"outer_ms":outer_ms,
        "byte_identical":true,"profile":profile,"span_totals":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()},
        "allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads()});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"complete_sampled_proofs":4,"diagnostic_byte_identical":1})
    );
    Ok(())
}
