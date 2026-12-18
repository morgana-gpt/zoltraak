//! Bounded diagnostic of the exact frozen large-addition proof at salt one.
//! Its phase samples are separate from the published old/new timing medians.
#[path = "old_new_add.rs"]
mod fixture;
use serde_json::{Value, json};
use std::{path::PathBuf, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("OUT RETAINED_BASELINE_WORD_PROOF".into());
    }
    let out = PathBuf::from(&args[0]);
    std::fs::create_dir_all(&out)?;
    let expected = std::fs::read(&args[1])?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let (key, key_metadata) = fixture::word_key(65536)?;
    let (frames, checksum, generation_ms) = fixture::witness(65536, 1);
    let mut samples: Vec<Value> = vec![];
    for repetition in 0..4 {
        let started = Instant::now();
        let (proof, profile) = key.prove_profiled(&frames)?;
        let outer_ms = started.elapsed().as_secs_f64() * 1000.;
        assert_eq!(
            proof, expected,
            "diagnostic changed the retained complete proof bytes"
        );
        let started = Instant::now();
        assert!(key.verify(&proof), "complete diagnostic proof rejected");
        let verify_ms = started.elapsed().as_secs_f64() * 1000.;
        samples.push(json!({"repetition":repetition,"warmup":repetition==0,
            "scope":"diagnostic phase sample, fixed salt 1, not a new matched benchmark median",
            "outer_prove_ms":outer_ms,"verify_ms":verify_ms,"proof_bytes":proof.len(),
            "byte_identical_to_baseline":true,"accepted":true,
            "return_cleanup_ms":outer_ms-profile.total_ms,"profile":profile}));
    }
    let report = json!({"scope":"diagnostic of frozen word backend only, same 65,536-addition fixture and retained salt-one proof",
        "count":65536,"salt":1,"allocator":"system","workers":parallel::num_threads(),
        "rayon_threads":rayon::current_num_threads(),"logical_input_checksum_noncryptographic":checksum,
        "witness_generation_ms":generation_ms,"key_metadata":key_metadata,
        "all_four_full_proofs_byte_identical_to_baseline":true,"samples":samples});
    std::fs::write(
        out.join("profile.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!(
        "{}",
        json!({"complete_diagnostic_proofs":4,"all_verified":true,"all_byte_identical":true})
    );
    Ok(())
}
