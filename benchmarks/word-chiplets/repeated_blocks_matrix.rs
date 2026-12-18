//! Complete matched proofs with identical frames and public receipts.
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

const BACKENDS: [&str; 4] = [
    "old_rs64",
    "dyadic_factored",
    "dyadic_staged",
    "repeated_blocks",
];
const ADD_COUNT: u32 = 1 << 20;
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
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
    fn new(condition: &str) -> Outcome<Self> {
        let anchor = condition == "million_add";
        if anchor {
            let (old, old_meta) = addition::old_key()?;
            let (default, default_meta) = addition::word_key(ADD_COUNT)?;
            let (staged, staged_meta) = addition::word_key(ADD_COUNT)?;
            let (repeated, repeated_meta) = addition::word_key(ADD_COUNT)?;
            Ok(Self {
                old,
                word: vec![
                    default.with_factored_opening(),
                    staged.with_staged_native_bypass(),
                    repeated.with_repeated_blocks()?,
                ],
                public: addition::statement(ADD_COUNT),
                primary_words: 3 * ADD_COUNT as usize + 1,
                metadata: json!({"ADD":ADD_COUNT,"AND":0,"source_components":2,
                    "entry_component":1,"counts":[ADD_COUNT,1],"old_key":old_meta,
                    "default_key":default_meta,"staged_key":staged_meta,
                    "repeated_key":repeated_meta}),
                anchor,
            })
        } else {
            let counts = mixed::counts(condition)?;
            let (old, old_meta) = mixed::old_key()?;
            let (default, default_meta) = mixed::word_key(&counts, "direct")?;
            let (staged, staged_meta) = mixed::word_key(&counts, "staged")?;
            let (repeated, repeated_meta) = mixed::word_key(&counts, "repeated")?;
            Ok(Self {
                old,
                word: vec![default, staged, repeated],
                public: mixed::statement(&counts),
                primary_words: 6 * mixed::TOTAL as usize + 1,
                metadata: json!({"ADD":mixed::TOTAL,"AND":mixed::TOTAL,
                    "source_components":mixed::COMPONENTS,"entry_component":mixed::ENTRY,
                    "counts":counts,"old_key":old_meta,"default_key":default_meta,
                    "staged_key":staged_meta,"repeated_key":repeated_meta}),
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
            let start = Instant::now();
            let (header, words) = pack_frames(self.old.program(), frames, vec![])?;
            let packing_ms = ms(start);
            assert_eq!(words.len(), self.primary_words);
            let proof = self.old.prove_owned(&self.public, &header, words)?;
            Ok(Run {
                proof,
                header: Some(header),
                profile: None,
                packing_ms: Some(packing_ms),
            })
        } else {
            assert_eq!(self.word[backend - 1].committed_words(), self.primary_words);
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
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("usage: repeated_blocks_matrix FRESH_OUTPUT CONDITION".into());
    }
    let ordinal = match args[1].as_str() {
        "few_large" => 0,
        "many_small" => 1,
        "skewed" => 2,
        "million_add" => 3,
        _ => return Err("condition must be few_large, many_small, skewed or million_add".into()),
    };
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    let case = Case::new(&args[1])?;
    let mut samples = Vec::new();
    let mut orders = Vec::new();
    for salt in 0..5 {
        let (frames, checksum, generation_ms) = case.witness(salt);
        let order = (0..4).map(|p| (salt + ordinal + p) % 4).collect::<Vec<_>>();
        orders.push(
            json!({"salt":salt,"order":order.iter().map(|&i|BACKENDS[i]).collect::<Vec<_>>()}),
        );
        for (position, &backend) in order.iter().enumerate() {
            let start = Instant::now();
            let run = case.prove(backend, &frames)?;
            let prove_ms = ms(start);
            let start = Instant::now();
            assert!(
                case.verify(backend, &run),
                "valid {}/{salt}",
                BACKENDS[backend]
            );
            let verify_ms = ms(start);
            let mut trailing = run.proof.clone();
            trailing.push(0);
            let trailing_run = Run {
                proof: trailing,
                header: run.header.clone(),
                profile: None,
                packing_ms: None,
            };
            assert!(
                !case.verify(backend, &trailing_run),
                "trailing bytes {}",
                BACKENDS[backend]
            );
            if backend == 1 || backend == 3 {
                let other = if backend == 1 { 3 } else { 1 };
                assert!(
                    !case.verify(other, &run),
                    "wrong transport key {}",
                    BACKENDS[backend]
                );
            }
            let file = format!("{}-{salt}.proof", BACKENDS[backend]);
            std::fs::write(out.join("proofs").join(&file), &run.proof)?;
            samples.push(json!({"backend":BACKENDS[backend],"salt":salt,"position":position,
                "warmup":salt==0,"checksum_noncryptographic":checksum,"generation_ms":generation_ms,
                "prove_ms":prove_ms,"verify_ms":verify_ms,"proof_bytes":run.proof.len(),
                "proof_file":file,"header":run.header,"packing_ms":run.packing_ms,"profile":run.profile,
                "accepted":true,"trailing_rejected":true,"wrong_transport_key_rejected":backend==1||backend==3}));
            eprintln!(
                "{}",
                json!({"condition":args[1],"backend":BACKENDS[backend],"salt":salt,"prove_ms":prove_ms,"verify_ms":verify_ms})
            );
        }
    }
    let (frames, _, _) = case.witness(1);
    let mut diagnostics = Vec::new();
    for backend in 0..4 {
        let trace = trace_profile::Profile::default();
        let run =
            tracing::subscriber::with_default(trace.clone(), || case.prove(backend, &frames))?;
        assert_eq!(
            run.proof,
            std::fs::read(
                out.join("proofs")
                    .join(format!("{}-1.proof", BACKENDS[backend]))
            )?
        );
        assert!(case.verify(backend, &run));
        diagnostics.push(json!({"backend":BACKENDS[backend],"traced_untraced_byte_identical":true,
            "profile":run.profile,"packing_ms":run.packing_ms,"span_totals":trace.report(),"span_paths":trace.tree_report()}));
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
    let mut negatives = Vec::new();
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
            let file = format!("false-{}-{reason}.proof", BACKENDS[backend]);
            std::fs::write(out.join("proofs").join(&file), &run.proof)?;
            negatives.push(json!({"backend":BACKENDS[backend],"reason":reason,"generated_false_proof_rejected":true,"proof_file":file}));
        }
    }
    let report = json!({"scope":"complete arithmetic proofs and identical entry receipt; repeated-block verifier is deliberately nonsuccinct; no EVM/transaction claim",
        "condition":args[1],"backends":BACKENDS,"primary_words":case.primary_words,"metadata":case.metadata,
        "allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
        "log_inv_rate":1,"challenge_field_bits":128,"pinned_round_target_bits":125,
        "ood_grinding_bits":leanvm_verifier::OOD_GRINDING_BITS,"batch_grinding_bits":leanvm_verifier::BATCH_GRINDING_BITS,
        "warmups_per_backend":1,"fresh_measured_salts_per_backend":4,"orders":orders,
        "complete_valid_proofs":20,"diagnostic_byte_identical":4,"trailing_rejections":20,"wrong_transport_key_rejections":10,
        "actual_false_proof_rejections":negatives.len(),"samples":samples,"diagnostics":diagnostics,"negative_controls":negatives});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"condition":args[1],"valid":20,"diagnostic":4,"false":negatives.len()})
    );
    Ok(())
}
