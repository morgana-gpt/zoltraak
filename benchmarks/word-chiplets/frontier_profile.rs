//! One byte-identical complete skewed staged proof with nested frontier spans.
#[allow(dead_code)]
#[path = "mixed_add_and.rs"]
mod fixture;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use serde_json::json;
use std::{path::PathBuf, time::Instant};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("FRESH_OUTPUT STAGED_ANCHOR DIRECT_ANCHOR".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let counts = fixture::counts("skewed")?;
    let (staged, _) = fixture::word_key(&counts, "staged")?;
    let (direct, _) = fixture::word_key(&counts, "direct")?;
    let (frames, checksum, _) = fixture::witness(&counts, 1);
    let trace = trace_profile::Profile::default();
    let started = Instant::now();
    let (proof, profile) = tracing::subscriber::with_default(trace.clone(), || {
        let _all = tracing::info_span!("Complete skewed staged frontier diagnostic").entered();
        staged.prove_profiled(&frames)
    })?;
    let outer_diagnostic_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(proof, std::fs::read(&args[1])?, "staged retained stream");
    assert!(staged.verify(&proof));
    std::fs::write(out.join("staged.proof"), &proof)?;
    let mut trailing = proof;
    trailing.push(0);
    assert!(!staged.verify(&trailing));
    let proof = direct.prove(&frames)?;
    assert_eq!(proof, std::fs::read(&args[2])?, "direct retained stream");
    assert!(direct.verify(&proof));
    std::fs::write(out.join("direct.proof"), &proof)?;
    let mut trailing = proof;
    trailing.push(0);
    assert!(!direct.verify(&trailing));
    for (reason, component, column) in [
        ("wrong_add", 0, 2),
        ("wrong_and", 129, 2),
        ("wrong_nonce", 1, 0),
    ] {
        let mut bad = frames.clone();
        bad[component][0][column] ^= 1;
        let proof = staged.prove(&bad)?;
        assert!(!staged.verify(&proof));
        std::fs::write(out.join(format!("false-{reason}.proof")), proof)?;
    }
    let report = json!({"scope":"single diagnostic complete proof, unchanged streams; no warmed performance claim",
        "fixture":"exact mixed skewed ADD/AND","checksum_noncryptographic":checksum,
        "retained_complete_streams_byte_identical":2,"actual_false_proof_rejections":3,"trailing_rejections":2,
        "outer_diagnostic_ms":outer_diagnostic_ms,"profile":profile,"span_totals":trace.report(),
        "span_paths":trace.tree_report(),"span_fields":trace.field_report(),
        "native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"allocator":"system"});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"retained_complete_streams_byte_identical":2,"actual_false_proof_rejections":3,"trailing_rejections":2})
    );
    Ok(())
}
