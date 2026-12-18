//! Paired complete proofs: old, baseline word and separately keyed factored word.
#[path = "old_new_add.rs"]
mod fixture;
use rcs::verifier::pack_frames;
use serde_json::json;
use std::{path::PathBuf, time::Instant};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("OUT FROZEN_BASELINE_PROOFS".into());
    }
    let out = PathBuf::from(&args[0]);
    let baseline = PathBuf::from(&args[1]);
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let (old, _) = fixture::old_key()?;
    let mut observations = vec![];
    for count in [4096, 65536] {
        let (word, _) = fixture::word_key(count)?;
        let (factored, _) = fixture::word_key(count)?;
        let factored = factored.with_factored_opening();
        for round in 0..4 {
            let (frames, checksum, generation_ms) = fixture::witness(count, round);
            // Vary salt by round and use identical logical inputs for all paths.
            for backend in if round % 2 == 0 {
                ["old", "word", "factored"]
            } else {
                ["factored", "word", "old"]
            } {
                let started = Instant::now();
                let (proof, header, profile) = if backend == "old" {
                    let (header, words) = pack_frames(old.program(), &frames, vec![])?;
                    (
                        old.prove_owned(&fixture::statement(count), &header, words)?,
                        Some(header),
                        None,
                    )
                } else {
                    let (proof, profile) = if backend == "word" {
                        word.prove_profiled(&frames)?
                    } else {
                        factored.prove_profiled(&frames)?
                    };
                    (proof, None, Some(profile))
                };
                let outer_ms = started.elapsed().as_secs_f64() * 1000.;
                let started = Instant::now();
                assert!(if let Some(header) = header {
                    old.verify(&fixture::statement(count), &header, &proof)
                } else if backend == "word" {
                    word.verify(&proof)
                } else {
                    factored.verify(&proof)
                });
                let verify_ms = started.elapsed().as_secs_f64() * 1000.;
                if round == 1 {
                    std::fs::write(out.join(format!("{backend}_{count}.proof")), &proof)?;
                    if backend != "factored" {
                        assert_eq!(
                            proof,
                            std::fs::read(baseline.join(format!("{backend}_n{count}.proof")))?,
                            "default proof stream changed"
                        );
                    }
                }
                observations.push(json!({"backend":backend,"count":count,"round":round,"warmup":round==0,
                    "salt":round,"checksum_noncryptographic":checksum,"fixture_generation_ms":generation_ms,
                    "outer_ms":outer_ms,"verify_ms":verify_ms,"proof_bytes":proof.len(),"profile":profile,"accepted":true}));
            }
        }
        // Actual malformed arithmetic and format confusion controls.
        let (mut malformed, _, _) = fixture::witness(count, 1);
        malformed[0][0][2] ^= 1;
        let proof = factored.prove(&malformed)?;
        assert!(!factored.verify(&proof));
        let (frames, _, _) = fixture::witness(count, 1);
        let proof = factored.prove(&frames)?;
        assert!(!word.verify(&proof));
        let proof = word.prove(&frames)?;
        assert!(!factored.verify(&proof));
    }
    std::fs::write(
        out.join("samples.json"),
        serde_json::to_vec_pretty(&json!({
            "scope":"identical addition fixture, full commitment and receipt permutation and WHIR",
            "allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
            "samples":observations,"arithmetic_and_wrong_mode_rejections":6,"default_streams_match_frozen_baseline":true,
        }))?,
    )?;
    println!(
        "{}",
        json!({"complete_valid_proofs":24,"all_verified":true,"controls_rejected":6,"default_streams_unchanged":true})
    );
    Ok(())
}
