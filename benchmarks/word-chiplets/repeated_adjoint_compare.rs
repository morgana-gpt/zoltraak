//! One attached, warmed repeated-map prover for a paired runtime comparison.
#[allow(dead_code)]
#[path = "old_new_add.rs"]
mod addition;
#[allow(dead_code)]
#[path = "mixed_add_and.rs"]
mod mixed;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use mixed::{Frames, Outcome};
use rcs::word_chiplets::protocol::WordProgram;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    time::Instant,
};

const ADD_COUNT: u32 = 1 << 20;
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}
struct Case {
    key: WordProgram,
    counts: Vec<u32>,
    metadata: Value,
    anchor: bool,
}
impl Case {
    fn new(condition: &str) -> Outcome<Self> {
        let anchor = condition == "million_add";
        let counts = if anchor {
            vec![ADD_COUNT, 1]
        } else {
            mixed::counts(condition)?
        };
        let (key, metadata) = if anchor {
            let (key, metadata) = addition::word_key(ADD_COUNT)?;
            (key.with_repeated_blocks()?, metadata)
        } else {
            mixed::word_key(&counts, "repeated")?
        };
        Ok(Self {
            key,
            counts,
            metadata,
            anchor,
        })
    }
    fn witness(&self, salt: usize) -> (Frames, String, f64) {
        if self.anchor {
            addition::witness(ADD_COUNT, salt)
        } else {
            mixed::witness(&self.counts, salt)
        }
    }
}
fn emit(value: &Value) -> Outcome<()> {
    println!("{value}");
    io::stdout().flush()?;
    Ok(())
}
fn main() -> Outcome<()> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    if arguments.len() != 2 {
        return Err("usage: repeated_adjoint_compare FRESH_OUTPUT CONDITION".into());
    }
    if !["few_large", "many_small", "skewed", "million_add"].contains(&arguments[1].as_str()) {
        return Err("unknown condition".into());
    }
    let output = PathBuf::from(&arguments[0]);
    if output.exists() {
        return Err("fresh output required".into());
    }
    std::fs::create_dir_all(&output)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    let case = Case::new(&arguments[1])?;
    emit(
        &json!({"ready":true,"condition":arguments[1],"metadata":case.metadata,
        "counts":case.counts,"primary_words":case.key.committed_words(),
        "native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
        "allocator":"system","log_inv_rate":1,"challenge_field_bits":128,
        "pinned_round_target_bits":125,"ood_grinding_bits":leanvm_verifier::OOD_GRINDING_BITS,
        "batch_grinding_bits":leanvm_verifier::BATCH_GRINDING_BITS}),
    )?;
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line?)?;
        let identifier = request["id"].as_str().ok_or("id required")?;
        if identifier.is_empty()
            || !identifier
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("invalid request id".into());
        }
        let salt = usize::try_from(request["salt"].as_u64().ok_or("salt required")?)?;
        let traced = request["trace"].as_bool().unwrap_or(false);
        let corruption = request["corruption"].as_str();
        let (mut frames, checksum, witness_ms) = case.witness(salt);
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
        let (proof, profile) = if traced {
            tracing::subscriber::with_default(trace.clone(), || case.key.prove_profiled(&frames))?
        } else {
            case.key.prove_profiled(&frames)?
        };
        let prove_ms = ms(started);
        let started = Instant::now();
        let accepted = case.key.verify(&proof);
        let verify_ms = ms(started);
        assert_eq!(accepted, corruption.is_none());
        let trailing_rejected = if accepted {
            let mut malformed = proof.clone();
            malformed.push(0);
            assert!(!case.key.verify(&malformed));
            Some(true)
        } else {
            None
        };
        let proof_file = output.join(format!("{identifier}.proof"));
        std::fs::write(&proof_file, &proof)?;
        emit(
            &json!({"id":identifier,"salt":salt,"trace":traced,"corruption":corruption,
            "checksum_noncryptographic":checksum,"witness_ms":witness_ms,
            "prove_ms":prove_ms,"verify_ms":verify_ms,"accepted":accepted,
            "proof_bytes":proof.len(),"proof_file":proof_file,"profile":profile,
            "trailing_rejected":trailing_rejected,"span_totals":traced.then(||trace.report())}),
        )?;
    }
    Ok(())
}
