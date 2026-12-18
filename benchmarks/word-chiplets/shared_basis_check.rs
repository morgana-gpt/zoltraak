//! Bounded complete-proof regression: grouping must preserve retained bytes.
#[path = "old_new_add.rs"]
mod addition;
#[path = "opening_profile.rs"]
mod canonical;
use rcs::{verifier::pack_frames, word_chiplets::protocol::WordProgram};
use serde_json::json;
use std::{path::PathBuf, time::Instant};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("OUTPUT_JSON UNGROUPED_CANONICAL_PROOFS UNGROUPED_ADD_PROOFS".into());
    }
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let canonical_proofs = PathBuf::from(&args[1]);
    let add_proofs = PathBuf::from(&args[2]);
    let mut observations = vec![];
    for (base, composition, layout) in [
        (4096, "equal", "few_big"),
        (4096, "equal", "many_tiny"),
        (65536, "equal", "few_big"),
        (65536, "equal", "many_tiny"),
        (65536, "field_dominant", "many_tiny"),
    ] {
        let fixture = canonical::Fixture::with_layout(base, composition, layout)?;
        let program = WordProgram::new(fixture.components.clone(), fixture.counts.clone())?
            .with_factored_opening();
        let frames = fixture.frames(1);
        let started = Instant::now();
        let (proof, profile) = program.prove_profiled(&frames)?;
        let outer_ms = started.elapsed().as_secs_f64() * 1000.;
        let expected =
            std::fs::read(canonical_proofs.join(format!("{}-factored-1.proof", fixture.name)))?;
        assert_eq!(proof, expected, "grouping changed a canonical proof stream");
        let started = Instant::now();
        assert!(program.verify(&proof));
        let verify_ms = started.elapsed().as_secs_f64() * 1000.;
        observations.push(json!({"fixture":fixture.name,"salt":1,"complete_proof_byte_identical":true,
            "accepted":true,"outer_diagnostic_ms":outer_ms,"verify_ms":verify_ms,"profile":profile}));
        eprintln!(
            "{}",
            json!({"fixture":fixture.name,"outer_ms":outer_ms,"byte_identical":true})
        );
    }
    let (program, _) = addition::word_key(65536)?;
    let program = program.with_factored_opening();
    let (frames, _, _) = addition::witness(65536, 1);
    let started = Instant::now();
    let (proof, profile) = program.prove_profiled(&frames)?;
    let outer_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(
        proof,
        std::fs::read(add_proofs.join("factored_65536.proof"))?
    );
    assert!(program.verify(&proof));
    assert_eq!(profile.opening.pcs_additive_maps, 3);
    assert_eq!(profile.opening.pcs_additive_groups, 1);
    observations.push(
        json!({"fixture":"single_add_65536","complete_proof_byte_identical":true,
        "accepted":true,"outer_diagnostic_ms":outer_ms,"profile":profile}),
    );
    let (old, _) = addition::old_key()?;
    let (header, words) = pack_frames(old.program(), &frames, vec![])?;
    let proof = old.prove_owned(&addition::statement(65536), &header, words)?;
    assert_eq!(proof, std::fs::read(add_proofs.join("old_65536.proof"))?);
    assert!(old.verify(&addition::statement(65536), &header, &proof));
    std::fs::write(
        &args[0],
        serde_json::to_vec_pretty(&json!({
            "scope":"single diagnostic sample per retained proof, not a new performance comparison",
            "allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
            "grouped_factored_full_proofs":6,"all_byte_identical":true,"all_verified":true,
            "old_backend_full_proof_byte_identical":true,"samples":observations,
        }))?,
    )?;
    Ok(())
}
