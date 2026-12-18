//! One isolated-process warmed comparison condition; all full proofs verify.
#[path = "old_new_add.rs"]
mod addition;
#[path = "opening_profile.rs"]
mod canonical;
use rcs::{verifier::pack_frames, word_chiplets::protocol::WordProgram};
use serde_json::json;
use std::{
    hash::{Hash, Hasher},
    path::PathBuf,
    time::Instant,
};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("FIXTURE MODE FRESH_OUTPUT".into());
    }
    let fixture = &args[0];
    let mode = &args[1];
    let out = PathBuf::from(&args[2]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let old = if mode == "old" {
        Some(addition::old_key()?)
    } else {
        None
    };
    let started = Instant::now();
    let canonical = if fixture == "addition" {
        None
    } else {
        let (composition, layout) = match fixture.as_str() {
            "equal_few" => ("equal", "few_big"),
            "equal_many" => ("equal", "many_tiny"),
            "field_many" => ("field_dominant", "many_tiny"),
            _ => return Err("unknown fixture".into()),
        };
        Some(canonical::Fixture::with_layout(65536, composition, layout)?)
    };
    let source_setup_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    let (mut word, word_metadata) = if mode == "old" {
        (None, None)
    } else if let Some(f) = &canonical {
        (
            Some(WordProgram::new(f.components.clone(), f.counts.clone())?),
            None,
        )
    } else {
        let (k, m) = addition::word_key(1 << 20)?;
        (Some(k), Some(m))
    };
    if mode == "direct" {
        word = Some(word.take().unwrap().with_factored_opening());
    } else if mode == "staged" {
        word = Some(word.take().unwrap().with_staged_opening());
    } else if !matches!(mode.as_str(), "dense" | "old") {
        return Err("unknown mode".into());
    }
    let prepare_key_ms = started.elapsed().as_secs_f64() * 1000.;
    let mut samples = vec![];
    for round in 0..4 {
        let started = Instant::now();
        let frames = if let Some(f) = &canonical {
            f.frames(round as u64)
        } else {
            addition::witness(1 << 20, round).0
        };
        let generation_ms = started.elapsed().as_secs_f64() * 1000.;
        let mut hash = std::hash::DefaultHasher::new();
        frames.hash(&mut hash);
        let checksum = format!("{:016x}", hash.finish());
        let started = Instant::now();
        let (proof, profile, header) = if let Some((key, _)) = &old {
            let (header, words) = pack_frames(key.program(), &frames, vec![])?;
            (
                key.prove_owned(&addition::statement(1 << 20), &header, words)?,
                None,
                Some(header),
            )
        } else {
            let (proof, profile) = word.as_ref().unwrap().prove_profiled(&frames)?;
            (proof, Some(profile), None)
        };
        let outer_ms = started.elapsed().as_secs_f64() * 1000.;
        let started = Instant::now();
        let accepted = if let Some((key, _)) = &old {
            key.verify(
                &addition::statement(1 << 20),
                header.as_ref().unwrap(),
                &proof,
            )
        } else {
            word.as_ref().unwrap().verify(&proof)
        };
        assert!(accepted);
        let verify_ms = started.elapsed().as_secs_f64() * 1000.;
        if round == 1 {
            std::fs::write(out.join("salt1.proof"), &proof)?;
        }
        samples.push(json!({"round":round,"salt":round,"warmup":round==0,"checksum_noncryptographic":checksum,"generation_ms":generation_ms,"outer_ms":outer_ms,"verify_ms":verify_ms,"proof_bytes":proof.len(),"accepted":true,"profile":profile}));
        eprintln!(
            "{}",
            json!({"fixture":fixture,"mode":mode,"round":round,"outer_ms":outer_ms,"verify_ms":verify_ms})
        );
    }
    let mut bad = if let Some(f) = &canonical {
        f.frames(1)
    } else {
        addition::witness(1 << 20, 1).0
    };
    let row = bad.iter_mut().find(|c| !c.is_empty()).unwrap();
    row[0][2] ^= 1;
    if let Some((key, _)) = &old {
        let (header, words) = pack_frames(key.program(), &bad, vec![])?;
        let proof = key.prove_owned(&addition::statement(1 << 20), &header, words)?;
        assert!(!key.verify(&addition::statement(1 << 20), &header, &proof));
    } else {
        let key = word.as_ref().unwrap();
        let proof = key.prove(&bad)?;
        assert!(!key.verify(&proof));
    }
    let scope = if fixture == "addition" {
        "matched nonoverflowing u64 addition plus identical entry receipt; full commitment/permutation/WHIR"
    } else {
        "canonical mixed arithmetic with nonunit affine maps and real final carry; no bus plan in any compared mode"
    };
    let result = json!({"scope":scope,"fixture":fixture,"mode":mode,"source_setup_ms":source_setup_ms,"prepare_key_ms":prepare_key_ms,"word_key_metadata":word_metadata,"old_key_metadata":old.as_ref().map(|(_,m)|m),"public_counts":canonical.as_ref().map(|f|&f.counts),"family_totals":canonical.as_ref().map(|f|f.totals),"native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"allocator":"system","sampled_full_proofs_verified":4,"generated_false_proofs_rejected":1,"samples":samples});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&result)?)?;
    Ok(())
}
