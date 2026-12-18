//! Warm complete verification of retained direct-mode proofs; no proving in timer.
#[path = "old_new_add.rs"]
mod addition;
#[path = "opening_profile.rs"]
mod canonical;
use rcs::word_chiplets::protocol::WordProgram;
use serde_json::json;
use std::{path::PathBuf, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 4 {
        return Err("LABEL OUTPUT_JSON CANONICAL_PROOFS ADD_PROOFS".into());
    }
    let canonical = PathBuf::from(&args[2]);
    let mut fixtures = Vec::new();
    for (base, composition, layout) in [
        (65536, "equal", "few_big"),
        (4096, "equal", "many_tiny"),
        (65536, "equal", "many_tiny"),
        (65536, "field_dominant", "many_tiny"),
    ] {
        let fixture = canonical::Fixture::with_layout(base, composition, layout)?;
        let program = WordProgram::new(fixture.components, fixture.counts)?.with_factored_opening();
        let proof = std::fs::read(canonical.join(format!("{}-factored-1.proof", fixture.name)))?;
        fixtures.push((fixture.name, program, proof));
    }
    let (program, _) = addition::word_key(65536)?;
    fixtures.push((
        "single_add_65536".into(),
        program.with_factored_opening(),
        std::fs::read(PathBuf::from(&args[3]).join("factored_65536.proof"))?,
    ));
    let mut samples = Vec::new();
    for (name, program, proof) in fixtures {
        assert!(program.verify(&proof));
        let mut millis = Vec::new();
        for _ in 0..3 {
            let started = Instant::now();
            assert!(program.verify(&proof));
            millis.push(started.elapsed().as_secs_f64() * 1000.);
        }
        let mut ordered = millis.clone();
        ordered.sort_by(f64::total_cmp);
        let mut trailing = proof.clone();
        trailing.push(0);
        assert!(!program.verify(&trailing));
        samples.push(
            json!({"fixture":name,"verify_ms":millis,"median_ms":ordered[1],
            "proof_bytes":proof.len(),"trailing_rejected":true}),
        );
    }
    let report = json!({"label":args[0],"scope":"complete retained-proof verification including online layout/descriptor work and cleanup; source/key construction and proving excluded",
        "native_workers":4,"rayon_workers":rayon::current_num_threads(),"warmups":1,"repetitions":3,
        "samples":samples});
    std::fs::write(&args[1], serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
