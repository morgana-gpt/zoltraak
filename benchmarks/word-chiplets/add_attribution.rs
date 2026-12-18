//! One exact-current-runtime old Rs64 versus direct word comparison.
//! Timed full proofs and traced byte-identical diagnostics are separate.
#[allow(dead_code)]
#[path = "old_new_add.rs"]
mod fixture;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use rcs::verifier::pack_frames;
use serde_json::json;
use std::{alloc::System, path::PathBuf, time::Instant};
#[global_allocator]
static ALLOCATOR: System = System;
const COUNT: u32 = 1 << 20;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("FRESH_OUTPUT OLD_SALT1_ANCHOR DIRECT_SALT1_ANCHOR".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let (old, old_metadata) = fixture::old_key()?;
    let (direct, direct_metadata) = fixture::word_key(COUNT)?;
    let direct = direct.with_factored_opening();
    let statement = fixture::statement(COUNT);
    let mut samples = vec![];
    for salt in 0..4 {
        let (frames, checksum, generation_ms) = fixture::witness(COUNT, salt);
        for mode in if salt % 2 == 0 {
            ["old", "direct"]
        } else {
            ["direct", "old"]
        } {
            let started = Instant::now();
            let (proof, header, profile, packing_ms) = if mode == "old" {
                let pack_started = Instant::now();
                let (header, words) = pack_frames(old.program(), &frames, vec![])?;
                let packing_ms = pack_started.elapsed().as_secs_f64() * 1000.;
                (
                    old.prove_owned(&statement, &header, words)?,
                    Some(header),
                    None,
                    Some(packing_ms),
                )
            } else {
                let (proof, profile) = direct.prove_profiled(&frames)?;
                (proof, None, Some(profile), None)
            };
            let outer_ms = started.elapsed().as_secs_f64() * 1000.;
            let started = Instant::now();
            assert!(if let Some(header) = &header {
                old.verify(&statement, header, &proof)
            } else {
                direct.verify(&proof)
            });
            let verify_ms = started.elapsed().as_secs_f64() * 1000.;
            let trailer = proof.last().copied();
            if salt == 1 {
                assert_eq!(
                    proof,
                    std::fs::read(&args[if mode == "old" { 1 } else { 2 }])?,
                    "retained {mode} anchor"
                );
            }
            std::fs::write(
                out.join("proofs").join(format!("{mode}-{salt}.proof")),
                &proof,
            )?;
            samples.push(json!({"mode":mode,"salt":salt,"warmup":salt==0,"generation_ms":generation_ms,
                "checksum_noncryptographic":checksum,"outer_ms":outer_ms,"packing_ms":packing_ms,
                "verify_ms":verify_ms,"proof_bytes":proof.len(),"proof_trailer_byte":trailer,"header":header,"profile":profile,"accepted":true}));
            eprintln!("{}", json!({"mode":mode,"salt":salt,"outer_ms":outer_ms}));
        }
    }
    let (frames, _, _) = fixture::witness(COUNT, 1);
    let mut diagnostics = vec![];
    for mode in ["old", "direct"] {
        let trace = trace_profile::Profile::default();
        let started = Instant::now();
        let (proof, header, profile) =
            tracing::subscriber::with_default(trace.clone(), || -> Outcome<_> {
                let _whole = tracing::info_span!("Matched complete addition proof").entered();
                if mode == "old" {
                    let (header, words) = {
                        let _span = tracing::info_span!("Old primary packing").entered();
                        pack_frames(old.program(), &frames, vec![])?
                    };
                    let proof = {
                        let _span = tracing::info_span!("Old proof after packing").entered();
                        old.prove_owned(&statement, &header, words)?
                    };
                    Ok((proof, Some(header), None))
                } else {
                    let _span =
                        tracing::info_span!("Direct word proof including packing").entered();
                    let (proof, profile) = direct.prove_profiled(&frames)?;
                    Ok((proof, None, Some(profile)))
                }
            })?;
        let outer_ms = started.elapsed().as_secs_f64() * 1000.;
        assert_eq!(
            proof,
            std::fs::read(out.join("proofs").join(format!("{mode}-1.proof")))?,
            "trace neutrality {mode}"
        );
        assert!(if let Some(header) = header {
            old.verify(&statement, &header, &proof)
        } else {
            direct.verify(&proof)
        });
        diagnostics.push(
            json!({"mode":mode,"salt":1,"outer_ms":outer_ms,"byte_identical_to_measured":true,
            "profile":profile,"span_totals":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()}),
        );
    }
    let (mut bad, _, _) = fixture::witness(COUNT, 1);
    bad[0][0][2] ^= 1;
    let (header, words) = pack_frames(old.program(), &bad, vec![])?;
    assert!(!old.verify(
        &statement,
        &header,
        &old.prove_owned(&statement, &header, words)?
    ));
    assert!(!direct.verify(&direct.prove(&bad)?));
    let report = json!({"scope":"complete matched nonoverflowing u64 addition plus identical public nonce/entry receipt; one exact runtime; old Rs64 vs direct factored word transport; no EVM claim",
        "count":COUNT,"logical_primary_words":3*u64::from(COUNT)+1,"old_rows":65,"old_padded_rows":128,
        "word_carry_products":64,"word_linear_initial_condition_bits":1,"native_workers":parallel::num_threads(),
        "rayon_workers":rayon::current_num_threads(),"allocator":"system","warmups_per_backend":1,
        "fresh_measured_salts_per_backend":3,"sampled_full_proofs_verified":8,"traced_full_proofs_verified":2,
        "traced_streams_byte_identical":2,"retained_anchor_streams_byte_identical":2,"generated_complete_false_proof_rejections":2,
        "old_key":old_metadata,"direct_key":direct_metadata,"samples":samples,"diagnostics":diagnostics});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"sampled_full_proofs_verified":8,"traced_streams_byte_identical":2,
        "retained_anchor_streams_byte_identical":2,"generated_complete_false_proof_rejections":2})
    );
    Ok(())
}
