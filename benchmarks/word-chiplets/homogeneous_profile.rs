//! Warmed complete addition comparison and separately labelled local kernels.
#[path = "old_new_add.rs"]
mod addition;
#[path = "opening_profile.rs"]
mod canonical;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use primitives::{
    field::{F64, F128},
    transcript::ProverState,
};
use rcs::{
    Digest, E,
    verifier::pack_frames,
    word_chiplets::{add64, protocol::WordProgram},
};
use serde_json::json;
use std::{path::PathBuf, time::Instant};
const COUNT: u32 = 1 << 20;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("FRESH_OUTPUT_DIR RETAINED_CANONICAL_PROOFS".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let (old, old_metadata) = addition::old_key()?;
    let description: rcs::Program = serde_json::from_value(old_metadata["source"].clone())?;
    let layer = description.components[0].local_r1cs().unwrap();
    let (baseline, baseline_metadata) = addition::word_key(COUNT)?;
    let (direct, direct_metadata) = addition::word_key(COUNT)?;
    let direct = direct.with_factored_opening();
    let mut samples = vec![];
    for round in 0..4 {
        let (frames, checksum, generation_ms) = addition::witness(COUNT, round);
        for mode in if round % 2 == 0 {
            ["old", "baseline", "direct"]
        } else {
            ["direct", "baseline", "old"]
        } {
            let started = Instant::now();
            let (proof, header, profile) = if mode == "old" {
                let (header, words) = pack_frames(old.program(), &frames, vec![])?;
                (
                    old.prove_owned(&addition::statement(COUNT), &header, words)?,
                    Some(header),
                    None,
                )
            } else {
                let key = if mode == "baseline" {
                    &baseline
                } else {
                    &direct
                };
                let (proof, profile) = key.prove_profiled(&frames)?;
                (proof, None, Some(profile))
            };
            let outer_ms = started.elapsed().as_secs_f64() * 1000.;
            let started = Instant::now();
            assert!(if let Some(header) = header {
                old.verify(&addition::statement(COUNT), &header, &proof)
            } else if mode == "baseline" {
                baseline.verify(&proof)
            } else {
                direct.verify(&proof)
            });
            let verify_ms = started.elapsed().as_secs_f64() * 1000.;
            if round == 1 {
                std::fs::write(out.join("proofs").join(format!("{mode}-1.proof")), &proof)?;
            }
            samples.push(json!({"scope":"complete proof including packing and receipt permutation and WHIR",
                "mode":mode,"count":COUNT,"round":round,"salt":round,"warmup":round==0,
                "checksum_noncryptographic":checksum,"generation_ms":generation_ms,"outer_ms":outer_ms,
                "verify_ms":verify_ms,"proof_bytes":proof.len(),"accepted":true,"profile":profile}));
            eprintln!("{}", json!({"mode":mode,"round":round,"outer_ms":outer_ms}));
        }
        let standalone = rcs::verifier::axis_bench::run(layer, &frames[0], "rs64", round == 0);
        samples.push(json!({"scope":"standalone old Rs64 kernel only; no transcript, commitment or PCS",
            "mode":"standalone_rs64_kernel","round":round,"salt":round,"warmup":round==0,"result":standalone}));
        let started = Instant::now();
        let mut ports: [Vec<u64>; 5] = std::array::from_fn(|_| Vec::with_capacity(COUNT as usize));
        for row in &frames[0] {
            ports[0].push(row[0]);
            ports[1].push(row[1]);
            ports[2].push(row[2]);
            ports[3].push(0);
            ports[4].push(row[0] ^ row[1] ^ row[2]);
        }
        let port_preparation_ms = started.elapsed().as_secs_f64() * 1000.;
        let iv = Digest([0x53; 32]);
        let mut context = [0x61; 32];
        context[..8].copy_from_slice(&(round as u64).to_le_bytes());
        let context = Digest(context);
        let mut transcript = ProverState::new(iv.words(), context.words());
        let started = Instant::now();
        let claim = add64::prove(ports.each_ref().map(Vec::as_slice), &mut transcript)?;
        let local_ms = started.elapsed().as_secs_f64() * 1000.;
        let proof = transcript.into_proof();
        let mut reader = leanvm_verifier::transcript::Transcript::new(&proof, iv, context, true);
        let read = add64::read(COUNT as usize, &mut reader)?;
        reader.finish()?;
        assert_eq!(claim, read);
        // Direct data oracle is outside the local timer. This authenticates
        // these known arrays; the local IOP is not itself a committed proof.
        let mut value = F128::ZERO;
        for (functional, port) in claim.ports.iter().zip(&ports) {
            let weights: Vec<_> = functional
                .weights_prefix(COUNT as usize)
                .unwrap()
                .into_iter()
                .map(|x| F128::new(x.c0, x.c1))
                .collect();
            let words: Vec<_> = port.iter().copied().map(F64).collect();
            value += pcs::whir::inner_product_base_ext(&words, &weights);
        }
        assert_eq!(claim.target, E::new(value.c0, value.c1));
        samples.push(json!({"scope":"conditional local Add IOP including map/grinding; direct data oracle outside timer; no PCS",
            "mode":"standalone_add_local_iop","round":round,"salt":round,"warmup":round==0,
            "local_ms":local_ms,"port_preparation_ms":port_preparation_ms,"checked":true}));
        std::fs::write(
            out.join("samples.json"),
            serde_json::to_vec_pretty(&samples)?,
        )?;
    }
    let mut diagnostics = vec![];
    let (frames, _, _) = addition::witness(COUNT, 1);
    for mode in ["old", "direct"] {
        let trace = trace_profile::Profile::default();
        let started = Instant::now();
        let proof = tracing::subscriber::with_default(
            trace.clone(),
            || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
                let _span = tracing::info_span!("Homogeneous complete proof").entered();
                if mode == "old" {
                    let (header, words) = pack_frames(old.program(), &frames, vec![])?;
                    Ok(old.prove_owned(&addition::statement(COUNT), &header, words)?)
                } else {
                    Ok(direct.prove(&frames)?)
                }
            },
        )?;
        let outer_ms = started.elapsed().as_secs_f64() * 1000.;
        assert_eq!(
            proof,
            std::fs::read(out.join("proofs").join(format!("{mode}-1.proof")))?
        );
        diagnostics.push(json!({"fixture":"homogeneous_add_1048576","mode":mode,"outer_ms":outer_ms,
            "byte_identical_to_measured":true,"span_totals":trace.report(),"span_paths":trace.tree_report()}));
    }
    for (composition, layout) in [("equal", "many_tiny"), ("field_dominant", "many_tiny")] {
        let fixture = canonical::Fixture::with_layout(65536, composition, layout)?;
        let program = WordProgram::new(fixture.components.clone(), fixture.counts.clone())?
            .with_factored_opening();
        let frames = fixture.frames(1);
        let trace = trace_profile::Profile::default();
        let started = Instant::now();
        let (proof, profile) = tracing::subscriber::with_default(trace.clone(), || {
            let _span = tracing::info_span!("Identity complete proof").entered();
            program.prove_profiled(&frames)
        })?;
        let outer_ms = started.elapsed().as_secs_f64() * 1000.;
        assert!(program.verify(&proof));
        assert_eq!(
            proof,
            std::fs::read(
                PathBuf::from(&args[1]).join(format!("{}-factored-1.proof", fixture.name))
            )?
        );
        diagnostics.push(json!({"fixture":fixture.name,"mode":"direct_identity","outer_ms":outer_ms,
            "byte_identical_to_retained":true,"profile":profile,"span_totals":trace.report(),"span_paths":trace.tree_report()}));
    }
    let (mut bad, _, _) = addition::witness(COUNT, 1);
    bad[0][0][2] ^= 1;
    for mode in ["old", "baseline", "direct"] {
        if mode == "old" {
            let (header, words) = pack_frames(old.program(), &bad, vec![])?;
            let proof = old.prove_owned(&addition::statement(COUNT), &header, words)?;
            assert!(!old.verify(&addition::statement(COUNT), &header, &proof));
        } else {
            let key = if mode == "baseline" {
                &baseline
            } else {
                &direct
            };
            let proof = key.prove(&bad)?;
            assert!(!key.verify(&proof));
        }
    }
    std::fs::write(
        out.join("report.json"),
        serde_json::to_vec_pretty(&json!({
            "scope":"warmed complete matched addition plus separately scoped standalone kernels and byte-identical diagnostics",
            "count":COUNT,"primary_words":3*u64::from(COUNT)+1,"logical_carry_products":64*u64::from(COUNT),
            "linear_initial_condition_per_invocation":1,"native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
            "allocator":"system","warmups":1,"fresh_salted_measured_rounds":3,
            "key_preparation":{"old":old_metadata,"baseline":baseline_metadata,"direct":direct_metadata},
            "complete_sampled_proofs":12,"complete_malformed_rejections":3,"samples":samples,"diagnostics":diagnostics,
        }))?,
    )?;
    println!(
        "{}",
        json!({"full_proofs_verified":12,"full_forgery_controls_rejected":3,"diagnostics_byte_identical":4})
    );
    Ok(())
}
