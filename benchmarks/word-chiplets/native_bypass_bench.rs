//! Matched complete proofs for one staged / native-bypass comparison condition.
#[allow(dead_code)]
#[path = "opening_profile.rs"]
mod canonical;
use rcs::word_chiplets::protocol::WordProgram;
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
        return Err("FIXTURE staged|bypass FRESH_OUTPUT".into());
    }
    let out = PathBuf::from(&args[2]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let (composition, layout) = match args[0].as_str() {
        "field_only" => ("field_only", "few_big"),
        "equal_many" => ("equal", "many_tiny"),
        "field_many" => ("field_dominant", "many_tiny"),
        _ => return Err("unknown fixture".into()),
    };
    let start = Instant::now();
    let f = canonical::Fixture::with_layout(65536, composition, layout)?;
    let source_setup_ms = start.elapsed().as_secs_f64() * 1000.;
    let start = Instant::now();
    let key = WordProgram::new(f.components.clone(), f.counts.clone())?;
    let key = match args[1].as_str() {
        "staged" => key.with_staged_opening(),
        "bypass" => key.with_staged_native_bypass(),
        _ => return Err("unknown mode".into()),
    };
    let prepare_key_ms = start.elapsed().as_secs_f64() * 1000.;
    let mut samples = vec![];
    for salt in 0..4u64 {
        let start = Instant::now();
        let frames = f.frames(salt);
        let generation_ms = start.elapsed().as_secs_f64() * 1000.;
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        frames.hash(&mut hash);
        let checksum = format!("{:016x}", hash.finish());
        let start = Instant::now();
        let (proof, profile) = key.prove_profiled(&frames)?;
        let outer_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        assert!(key.verify(&proof));
        let verify_ms = start.elapsed().as_secs_f64() * 1000.;
        if composition == "field_only" && args[1] == "bypass" {
            assert_eq!(profile.staged.as_ref().unwrap().frontier_ports, 0);
            assert_eq!(
                profile
                    .staged
                    .as_ref()
                    .unwrap()
                    .frontier_prefix_capacity_bytes,
                0
            );
        }
        std::fs::write(out.join(format!("salt{salt}.proof")), &proof)?;
        samples.push(json!({"salt":salt,"warmup":salt==0,"checksum_noncryptographic":checksum,"generation_ms":generation_ms,"outer_ms":outer_ms,"verify_ms":verify_ms,"proof_bytes":proof.len(),"profile":profile,"accepted":true}));
        eprintln!(
            "{}",
            json!({"fixture":args[0],"mode":args[1],"salt":salt,"outer_ms":outer_ms})
        );
    }
    let mut bad = f.frames(1);
    bad.iter_mut().find(|c| !c.is_empty()).unwrap()[0][2] ^= 1;
    let invalid = key.prove(&bad)?;
    assert!(!key.verify(&invalid));
    let result = json!({"scope":"same canonical arithmetic records, maps and counts; complete commitment/local checks/staged T2-M-T1/WHIR; no bus plan in either mode","fixture":args[0],"mode":args[1],"family_totals":f.totals,"public_counts":f.counts,"source_setup_ms":source_setup_ms,"prepare_key_ms":prepare_key_ms,"native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"allocator":"system","sampled_full_proofs_verified":4,"generated_complete_false_proofs_rejected":1,"samples":samples});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&result)?)?;
    Ok(())
}
