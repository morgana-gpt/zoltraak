//! All nine matched old/direct/staged cells, cycling proof order by fresh salt.
#[allow(dead_code)]
#[path = "mixed_add_and.rs"]
mod fixture;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use fixture::{Frames, Outcome};
use rcs::{
    Statement, Verifier,
    verifier::{Header, pack_frames},
    word_chiplets::protocol::{ProvingProfile, WordProgram},
};
use serde_json::json;
use std::{path::PathBuf, time::Instant};
const BACKENDS: [&str; 3] = ["old_rs64", "direct_word", "staged_word"];
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
struct Run {
    proof: Vec<u8>,
    header: Option<Header>,
    profile: Option<ProvingProfile>,
    packing_ms: Option<f64>,
}
fn prove(
    backend: &str,
    old: &Verifier,
    direct: &WordProgram,
    staged: &WordProgram,
    public: &Statement,
    frames: &Frames,
) -> Outcome<Run> {
    if backend == BACKENDS[0] {
        let started = Instant::now();
        let (header, words) = tracing::info_span!("Old primary packing")
            .in_scope(|| pack_frames(old.program(), frames, vec![]))?;
        let packing_ms = ms(started);
        assert_eq!(words.len(), 6 * fixture::TOTAL as usize + 1);
        let proof = tracing::info_span!("Old proof after packing")
            .in_scope(|| old.prove_owned(public, &header, words))?;
        Ok(Run {
            proof,
            header: Some(header),
            profile: None,
            packing_ms: Some(packing_ms),
        })
    } else {
        let program = if backend == BACKENDS[1] {
            direct
        } else {
            assert_eq!(backend, BACKENDS[2]);
            staged
        };
        let (proof, profile) = program.prove_profiled(frames)?;
        Ok(Run {
            proof,
            header: None,
            profile: Some(profile),
            packing_ms: None,
        })
    }
}
fn verify(
    backend: &str,
    old: &Verifier,
    direct: &WordProgram,
    staged: &WordProgram,
    public: &Statement,
    run: &Run,
) -> bool {
    match &run.header {
        Some(header) => {
            assert_eq!(backend, BACKENDS[0]);
            old.verify(public, header, &run.proof)
        }
        None => {
            if backend == BACKENDS[1] {
                direct.verify(&run.proof)
            } else {
                assert_eq!(backend, BACKENDS[2]);
                staged.verify(&run.proof)
            }
        }
    }
}
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("FRESH_OUTPUT few_large|many_small|skewed".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let counts = fixture::counts(&args[1])?;
    let public = fixture::statement(&counts);
    let (old, old_meta) = fixture::old_key()?;
    let (direct, direct_meta) = fixture::word_key(&counts, "direct")?;
    let (staged, mut staged_meta) = fixture::word_key(&counts, "staged")?;
    assert_eq!(direct_meta["geometry"], staged_meta["geometry"]);
    staged_meta.as_object_mut().unwrap().remove("geometry");
    let mut samples = vec![];
    let mut orders = vec![];
    for salt in 0..4 {
        let (frames, checksum, generation_ms) = fixture::witness(&counts, salt);
        let order: Vec<_> = (0..3)
            .map(|position| BACKENDS[(salt + position) % 3])
            .collect();
        orders.push(json!({"salt":salt,"order":order}));
        for (position, &backend) in order.iter().enumerate() {
            let started = Instant::now();
            let run = prove(backend, &old, &direct, &staged, &public, &frames)?;
            let outer_ms = ms(started);
            let started = Instant::now();
            assert!(verify(backend, &old, &direct, &staged, &public, &run));
            let verify_ms = ms(started);
            std::fs::write(
                out.join("proofs").join(format!("{backend}-{salt}.proof")),
                &run.proof,
            )?;
            samples.push(json!({"backend":backend,"salt":salt,"position":position,"warmup":salt==0,
                "checksum_noncryptographic":checksum,"generation_ms":generation_ms,"outer_ms":outer_ms,
                "verify_ms":verify_ms,"packing_ms":run.packing_ms,"proof_bytes":run.proof.len(),
                "header":run.header,"profile":run.profile,"accepted":true}));
        }
    }
    let (frames, _, _) = fixture::witness(&counts, 1);
    let mut diagnostics = vec![];
    for backend in BACKENDS {
        let trace = trace_profile::Profile::default();
        let started = Instant::now();
        let run = tracing::subscriber::with_default(trace.clone(), || {
            let _all =
                tracing::info_span!("Matched old direct staged complete mixed proof").entered();
            prove(backend, &old, &direct, &staged, &public, &frames)
        })?;
        let outer_ms = ms(started);
        assert_eq!(
            run.proof,
            std::fs::read(out.join("proofs").join(format!("{backend}-1.proof")))?,
            "diagnostic bytes"
        );
        assert!(verify(backend, &old, &direct, &staged, &public, &run));
        diagnostics.push(json!({"backend":backend,"outer_ms":outer_ms,"byte_identical":true,"profile":run.profile,
            "header":run.header,"span_totals":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()}));
    }
    let mut negatives = vec![];
    for (reason, component, column) in [
        ("wrong_add", fixture::index(0, 0), 2),
        ("wrong_and", fixture::index(1, 0), 2),
        ("wrong_nonce", fixture::ENTRY, 0),
    ] {
        let mut bad = frames.clone();
        bad[component][0][column] ^= 1;
        for backend in BACKENDS {
            let run = prove(backend, &old, &direct, &staged, &public, &bad)?;
            assert!(!verify(backend, &old, &direct, &staged, &public, &run));
            std::fs::write(
                out.join("proofs")
                    .join(format!("false-{backend}-{reason}.proof")),
                &run.proof,
            )?;
            negatives.push(json!({"backend":backend,"reason":reason,"rejected":true}));
        }
    }
    let report = json!({"scope":"matched complete old RCS/Rs64, direct word and staged-native-bypass ADD/AND bags; no EVM/call-tree claim",
        "layout":args[1],"family_totals":{"ADD":fixture::TOTAL,"AND":fixture::TOTAL},"components_per_family":fixture::PARTS,
        "source_components":fixture::COMPONENTS,"entry_component":fixture::ENTRY,"counts":counts,
        "primary_words":6*fixture::TOTAL as usize+1,"entry_tuple":[0,1,fixture::NONCE],
        "allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
        "log_inv_rate":1,"challenge_field_bits":128,"pinned_round_target_bits":125,
        "ood_grinding_bits":leanvm_verifier::OOD_GRINDING_BITS,"batch_grinding_bits":leanvm_verifier::BATCH_GRINDING_BITS,
        "warmups_per_backend":1,"fresh_measured_salts_per_backend":3,"cyclic_backend_orders":orders,
        "sampled_complete_proofs":12,"diagnostic_byte_identical":3,"actual_false_proof_rejections":9,
        "old_key":old_meta,"direct_key":direct_meta,"staged_key":staged_meta,"samples":samples,
        "diagnostics":diagnostics,"negative_controls":negatives});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"layout":args[1],"sampled_complete_proofs":12,"diagnostic_byte_identical":3,"actual_false_proof_rejections":9})
    );
    Ok(())
}
