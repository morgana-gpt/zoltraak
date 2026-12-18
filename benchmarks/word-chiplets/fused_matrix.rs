//! Four complete backends, identical salted frames and receipt per condition.
#[allow(dead_code)]
#[path = "old_new_add.rs"]
mod addition;
#[allow(dead_code)]
#[path = "mixed_add_and.rs"]
mod mixed;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use mixed::{Frames, Outcome};
use rcs::{
    Statement, Verifier,
    verifier::{Header, pack_frames},
    word_chiplets::protocol::{ProvingProfile, WordProgram},
};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Instant};
const BACKENDS: [&str; 4] = ["old_rs64", "direct_word", "staged_word", "fused_word"];
const ADD_COUNT: u32 = 1 << 20;
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
struct Run {
    proof: Vec<u8>,
    header: Option<Header>,
    profile: Option<ProvingProfile>,
    packing_ms: Option<f64>,
}
struct Case {
    old: Verifier,
    word: Vec<WordProgram>,
    public: Statement,
    primary_words: usize,
    metadata: Value,
    anchor: bool,
}
impl Case {
    fn new(layout: &str) -> Outcome<Self> {
        let anchor = layout == "million_add";
        if anchor {
            let (old, old_meta) = addition::old_key()?;
            let (direct, direct_meta) = addition::word_key(ADD_COUNT)?;
            let (staged, staged_meta) = addition::word_key(ADD_COUNT)?;
            let (fused, fused_meta) = addition::word_key(ADD_COUNT)?;
            Ok(Self {
                old,
                word: vec![
                    direct.with_factored_opening(),
                    staged.with_staged_native_bypass(),
                    fused.with_fused_frontier_secondary(),
                ],
                public: addition::statement(ADD_COUNT),
                primary_words: 3 * ADD_COUNT as usize + 1,
                metadata: json!({"ADD":ADD_COUNT,"AND":0,"source_components":2,"entry_component":1,"counts":[ADD_COUNT,1],"old_key":old_meta,"direct_key":direct_meta,"staged_key":staged_meta,"fused_key":fused_meta}),
                anchor,
            })
        } else {
            let counts = mixed::counts(layout)?;
            let (old, old_meta) = mixed::old_key()?;
            let (direct, direct_meta) = mixed::word_key(&counts, "direct")?;
            let (staged, staged_meta) = mixed::word_key(&counts, "staged")?;
            let (fused, fused_meta) = mixed::word_key(&counts, "staged")?;
            assert_eq!(direct_meta["geometry"], staged_meta["geometry"]);
            assert_eq!(direct_meta["geometry"], fused_meta["geometry"]);
            Ok(Self {
                old,
                word: vec![direct, staged, fused.with_fused_frontier_secondary()],
                public: mixed::statement(&counts),
                primary_words: 6 * mixed::TOTAL as usize + 1,
                metadata: json!({"ADD":mixed::TOTAL,"AND":mixed::TOTAL,"source_components":mixed::COMPONENTS,"entry_component":mixed::ENTRY,"counts":counts,"old_key":old_meta,"direct_key":direct_meta,"staged_key":staged_meta,"fused_key":fused_meta}),
                anchor,
            })
        }
    }
    fn witness(&self, salt: usize) -> (Frames, String, f64) {
        if self.anchor {
            addition::witness(ADD_COUNT, salt)
        } else {
            mixed::witness(&self.public.counts, salt)
        }
    }
    fn prove(&self, backend: usize, frames: &Frames) -> Outcome<Run> {
        if backend == 0 {
            let started = Instant::now();
            let (header, words) = tracing::info_span!("Old primary packing")
                .in_scope(|| pack_frames(self.old.program(), frames, vec![]))?;
            let packing_ms = ms(started);
            assert_eq!(words.len(), self.primary_words);
            let proof = tracing::info_span!("Old proof after packing")
                .in_scope(|| self.old.prove_owned(&self.public, &header, words))?;
            Ok(Run {
                proof,
                header: Some(header),
                profile: None,
                packing_ms: Some(packing_ms),
            })
        } else {
            let (proof, profile) = self.word[backend - 1].prove_profiled(frames)?;
            Ok(Run {
                proof,
                header: None,
                profile: Some(profile),
                packing_ms: None,
            })
        }
    }
    fn verify(&self, backend: usize, run: &Run) -> bool {
        if backend == 0 {
            self.old
                .verify(&self.public, run.header.as_ref().unwrap(), &run.proof)
        } else {
            self.word[backend - 1].verify(&run.proof)
        }
    }
}
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("FRESH_OUTPUT few_large|many_small|skewed|million_add".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("fresh output required".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    let ordinal = match args[1].as_str() {
        "few_large" => 0,
        "many_small" => 1,
        "skewed" => 2,
        "million_add" => 3,
        _ => return Err("unknown condition".into()),
    };
    let case = Case::new(&args[1])?;
    let mut samples = vec![];
    let mut orders = vec![];
    for salt in 0..4 {
        let (frames, checksum, generation_ms) = case.witness(salt);
        let order: Vec<_> = (0..4)
            .map(|position| (salt + ordinal + position) % 4)
            .collect();
        orders.push(
            json!({"salt":salt,"order":order.iter().map(|&i|BACKENDS[i]).collect::<Vec<_>>()}),
        );
        for (position, &backend) in order.iter().enumerate() {
            let started = Instant::now();
            let run = case.prove(backend, &frames)?;
            let outer_ms = ms(started);
            let started = Instant::now();
            assert!(
                case.verify(backend, &run),
                "complete {}/{salt}",
                BACKENDS[backend]
            );
            let verify_ms = ms(started);
            std::fs::write(
                out.join("proofs")
                    .join(format!("{}-{salt}.proof", BACKENDS[backend])),
                &run.proof,
            )?;
            samples.push(json!({"backend":BACKENDS[backend],"salt":salt,"position":position,"warmup":salt==0,"checksum_noncryptographic":checksum,"generation_ms":generation_ms,"outer_ms":outer_ms,"verify_ms":verify_ms,"packing_ms":run.packing_ms,"proof_bytes":run.proof.len(),"header":run.header,"profile":run.profile,"accepted":true}));
            eprintln!(
                "{}",
                json!({"condition":args[1],"backend":BACKENDS[backend],"salt":salt,"outer_ms":outer_ms})
            );
        }
    }
    let (frames, _, _) = case.witness(1);
    let mut diagnostics = vec![];
    for backend in 0..4 {
        let trace = trace_profile::Profile::default();
        let started = Instant::now();
        let run = tracing::subscriber::with_default(trace.clone(), || {
            let _all =
                tracing::info_span!("Matched complete old direct staged fused proof").entered();
            case.prove(backend, &frames)
        })?;
        let outer_ms = ms(started);
        assert_eq!(
            run.proof,
            std::fs::read(
                out.join("proofs")
                    .join(format!("{}-1.proof", BACKENDS[backend]))
            )?,
            "diagnostic proof bytes"
        );
        assert!(case.verify(backend, &run));
        diagnostics.push(json!({"backend":BACKENDS[backend],"outer_ms":outer_ms,"byte_identical":true,"packing_ms":run.packing_ms,"header":run.header,"profile":run.profile,"span_totals":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()}));
    }
    let reasons = if case.anchor {
        vec![("wrong_add", 0, 2), ("wrong_nonce", 1, 0)]
    } else {
        vec![
            ("wrong_add", mixed::index(0, 0), 2),
            ("wrong_and", mixed::index(1, 0), 2),
            ("wrong_nonce", mixed::ENTRY, 0),
        ]
    };
    let mut negatives = vec![];
    for (reason, component, column) in reasons {
        let mut bad = frames.clone();
        bad[component][0][column] ^= 1;
        for backend in 0..4 {
            let run = case.prove(backend, &bad)?;
            assert!(
                !case.verify(backend, &run),
                "false {}/{reason}",
                BACKENDS[backend]
            );
            std::fs::write(
                out.join("proofs")
                    .join(format!("false-{}-{reason}.proof", BACKENDS[backend])),
                &run.proof,
            )?;
            negatives.push(json!({"backend":BACKENDS[backend],"reason":reason,"generated_proof_rejected":true}));
        }
    }
    let report = json!({"scope":"matched complete old RCS/Rs64 vs direct factored vs staged native bypass vs fused local-functional/T2; no EVM or call-tree claim","condition":args[1],"primary_words":case.primary_words,"entry_tuple":[0,1,mixed::NONCE],"metadata":case.metadata,"allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"log_inv_rate":1,"challenge_field_bits":128,"pinned_round_target_bits":125,"ood_grinding_bits":leanvm_verifier::OOD_GRINDING_BITS,"batch_grinding_bits":leanvm_verifier::BATCH_GRINDING_BITS,"warmups_per_backend":1,"fresh_measured_salts_per_backend":3,"cyclic_backend_orders":orders,"sampled_complete_proofs":16,"diagnostic_byte_identical":4,"actual_false_proof_rejections":negatives.len(),"samples":samples,"diagnostics":diagnostics,"negative_controls":negatives});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"condition":args[1],"sampled_complete_proofs":16,"diagnostic_byte_identical":4,"actual_false_proof_rejections":negatives.len()})
    );
    Ok(())
}
