//! Complete authenticated native-bypass controls; no timing claim.
#[allow(dead_code)]
#[path = "staged_check.rs"]
mod standard;
use rcs::word_chiplets::protocol::WordProgram;
use serde_json::json;
use std::path::PathBuf;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn main() -> Outcome<()> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("FRESH_OUTPUT")?);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let mut fixtures = vec![];
    for n in [0, 1, 3, 63, 64, 65, 129] {
        let (old, frames) = standard::wide(n)?;
        let key = standard::wide(n)?.0.with_staged_native_bypass();
        fixtures.push((format!("native_width5_{n}"), key, old, frames, true));
        let f = standard::canonical::Fixture::with_layout(n, "equal", "few_big")?;
        let frames = f.frames(1);
        let old = WordProgram::new(f.components.clone(), f.counts.clone())?.with_staged_opening();
        let key = WordProgram::new(f.components, f.counts)?.with_staged_native_bypass();
        fixtures.push((format!("mixed_{n}"), key, old, frames, false));
    }
    for (n, m) in [(0, 0), (1, 1), (3, 2), (65, 64)] {
        let (old, frames) = standard::bus(n, m)?;
        let key = standard::bus(n, m)?.0.with_staged_native_bypass();
        fixtures.push((format!("paired_bus_{n}_{m}"), key, old, frames, true));
    }
    for n in [3, 65] {
        let (old, frames) = standard::reused_sources(n)?;
        let key = standard::reused_sources(n)?.0.with_staged_native_bypass();
        fixtures.push((format!("ring_reused_{n}"), key, old, frames, false));
    }
    for n in [0, 3, 65] {
        let old = standard::addition::word_key(n)?.0.with_staged_opening();
        let key = standard::addition::word_key(n)?
            .0
            .with_staged_native_bypass();
        let frames = standard::addition::witness(n, 1).0;
        fixtures.push((format!("add_receipt_{n}"), key, old, frames, false));
    }
    let (mut rejected, mut false_proofs, mut cross_mode) = (0, 0, 0);
    let mut records = vec![];
    for (name, key, old, frames, pure_native) in fixtures {
        let (proof, profile) = key.prove_profiled(&frames)?;
        assert!(key.verify(&proof), "valid {name}");
        assert!(!old.verify(&proof), "old key accepts new schedule {name}");
        cross_mode += 1;
        if pure_native {
            let p = profile.staged.as_ref().unwrap();
            assert_eq!(p.frontier_ports, 0, "native frontier {name}");
            assert_eq!(
                p.frontier_prefix_capacity_bytes, 0,
                "native allocation {name}"
            );
        }
        rejected += standard::controls(&key, &proof);
        if matches!(
            name.as_str(),
            "native_width5_3" | "mixed_3" | "ring_reused_3" | "add_receipt_3" | "paired_bus_3_2"
        ) {
            let mut bad = frames.clone();
            let column = if name.starts_with("paired_bus") { 1 } else { 2 };
            bad[0][0][column] ^= 1;
            let invalid = key.prove(&bad)?;
            assert!(!key.verify(&invalid), "false complete proof {name}");
            false_proofs += 1;
            let old_proof = old.prove(&frames)?;
            assert!(old.verify(&old_proof));
            assert!(
                !key.verify(&old_proof),
                "new key accepts old schedule {name}"
            );
            cross_mode += 1;
        }
        std::fs::write(out.join(format!("{name}.proof")), &proof)?;
        records.push(json!({"fixture":name,"proof_bytes":proof.len(),"profile":profile}));
        eprintln!("{}", json!({"fixture":name,"accepted":true}));
    }
    let report = json!({"scope":"complete native-only, ring-only, mixed and paired-E bus proofs; no warmed timing claim","valid_full_proofs":records.len(),"malformed_or_trailing_rejections":rejected,"generated_complete_false_proof_rejections":false_proofs,"cross_mode_key_rejections":cross_mode,"native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"allocator":"system","records":records});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
