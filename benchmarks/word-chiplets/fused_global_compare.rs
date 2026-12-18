//! Persistent, single-request complete prover for cross-runtime cyclic comparison.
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
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    time::Instant,
};
const COUNT: u32 = 1 << 20;
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
struct Case {
    old: Option<Verifier>,
    word: Option<WordProgram>,
    public: Statement,
    metadata: Value,
    anchor: bool,
    primary: usize,
}
struct Run {
    proof: Vec<u8>,
    header: Option<Header>,
    profile: Option<ProvingProfile>,
    packing_ms: Option<f64>,
}
impl Case {
    fn new(condition: &str, old: bool) -> Outcome<Self> {
        let anchor = condition == "million_add";
        let counts = if anchor {
            vec![COUNT, 1]
        } else {
            mixed::counts(condition)?
        };
        let public = if anchor {
            addition::statement(COUNT)
        } else {
            mixed::statement(&counts)
        };
        let (old_key, word_key, metadata) = if old {
            let (key, meta) = if anchor {
                addition::old_key()?
            } else {
                mixed::old_key()?
            };
            (Some(key), None, meta)
        } else {
            let (key, meta) = if anchor {
                addition::word_key(COUNT)?
            } else {
                mixed::word_key(&counts, "staged")?
            };
            (None, Some(key.with_fused_frontier_secondary()), meta)
        };
        Ok(Self {
            old: old_key,
            word: word_key,
            public,
            metadata,
            anchor,
            primary: if anchor {
                3 * COUNT as usize + 1
            } else {
                6 * mixed::TOTAL as usize + 1
            },
        })
    }
    fn witness(&self, salt: usize) -> (Frames, String, f64) {
        if self.anchor {
            addition::witness(COUNT, salt)
        } else {
            mixed::witness(&self.public.counts, salt)
        }
    }
    fn prove(&self, frames: &Frames) -> Outcome<Run> {
        if let Some(key) = &self.old {
            let stage = Instant::now();
            let (header, words) = tracing::info_span!("Old primary packing")
                .in_scope(|| pack_frames(key.program(), frames, vec![]))?;
            let packing_ms = ms(stage);
            assert_eq!(words.len(), self.primary);
            let proof = tracing::info_span!("Old proof after packing")
                .in_scope(|| key.prove_owned(&self.public, &header, words))?;
            Ok(Run {
                proof,
                header: Some(header),
                profile: None,
                packing_ms: Some(packing_ms),
            })
        } else {
            let (proof, profile) = self.word.as_ref().unwrap().prove_profiled(frames)?;
            Ok(Run {
                proof,
                header: None,
                profile: Some(profile),
                packing_ms: None,
            })
        }
    }
    fn verify(&self, run: &Run) -> bool {
        if let Some(key) = &self.old {
            key.verify(&self.public, run.header.as_ref().unwrap(), &run.proof)
        } else {
            self.word.as_ref().unwrap().verify(&run.proof)
        }
    }
}
fn emit(value: &Value) -> Outcome<()> {
    println!("{value}");
    io::stdout().flush()?;
    Ok(())
}
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("OUTPUT CONDITION old|fused".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("fresh output required".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    let old = match args[2].as_str() {
        "old" => true,
        "fused" => false,
        _ => return Err("unknown backend".into()),
    };
    let case = Case::new(&args[1], old)?;
    emit(
        &json!({"ready":true,"metadata":case.metadata,"counts":case.public.counts,"primary_words":case.primary,"allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"log_inv_rate":1,"challenge_field_bits":128,"pinned_round_target_bits":125,"ood_grinding_bits":leanvm_verifier::OOD_GRINDING_BITS,"batch_grinding_bits":leanvm_verifier::BATCH_GRINDING_BITS}),
    )?;
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line?)?;
        let id = request["id"].as_str().ok_or("id required")?;
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err("invalid request id".into());
        }
        let salt = request["salt"].as_u64().ok_or("salt required")? as usize;
        let record_trace = request["trace"].as_bool().unwrap_or(false);
        let (mut frames, checksum, generation_ms) = case.witness(salt);
        let corruption = request["corruption"].as_str();
        if let Some(reason) = corruption {
            let (component, column) = match reason {
                "wrong_add" => (0, 2),
                "wrong_and" if !case.anchor => (mixed::index(1, 0), 2),
                "wrong_nonce" => (1, 0),
                _ => return Err("unknown corruption".into()),
            };
            frames[component][0][column] ^= 1;
        }
        let trace = trace_profile::Profile::default();
        let started = Instant::now();
        let run = if record_trace {
            tracing::subscriber::with_default(trace.clone(), || {
                let _all =
                    tracing::info_span!("Cyclic complete old reference candidate proof").entered();
                case.prove(&frames)
            })?
        } else {
            case.prove(&frames)?
        };
        let outer_ms = ms(started);
        let started = Instant::now();
        let accepted = case.verify(&run);
        let verify_ms = ms(started);
        assert_eq!(accepted, corruption.is_none());
        let proof_file = out.join(format!("{id}.proof"));
        std::fs::write(&proof_file, &run.proof)?;
        let header_file = if let Some(header) = &run.header {
            let file = out.join(format!("{id}.header.json"));
            std::fs::write(&file, serde_json::to_vec_pretty(header)?)?;
            Some(file)
        } else {
            None
        };
        emit(
            &json!({"id":id,"salt":salt,"trace":record_trace,"corruption":corruption,"checksum_noncryptographic":checksum,"generation_ms":generation_ms,"outer_ms":outer_ms,"verify_ms":verify_ms,"accepted":accepted,"packing_ms":run.packing_ms,"proof_bytes":run.proof.len(),"proof_file":proof_file,"header_file":header_file,"profile":run.profile,"span_totals":record_trace.then(||trace.report()),"span_paths":record_trace.then(||trace.tree_report()),"span_fields":record_trace.then(||trace.field_report())}),
        )?;
    }
    Ok(())
}
