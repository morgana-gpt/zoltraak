//! Complete canonical Field/And/Add mocks with matched source partitions.
#[path = "opening_profile.rs"]
mod canonical;
use canonical::Fixture;
use rcs::word_chiplets::protocol::{ADD_CARRY, BIT_AND, FIELD_MUL, WordProgram};
use serde_json::{Value, json};
use std::{
    hash::{Hash, Hasher},
    path::PathBuf,
    time::Instant,
};
struct Pair {
    fixture: Fixture,
    factored: WordProgram,
    group: usize,
}
fn logical_hash(frames: &[Vec<Vec<u64>>]) -> String {
    let per_family = frames.len() / 3;
    let mut hash = std::hash::DefaultHasher::new();
    for (family, components) in frames.chunks(per_family).enumerate() {
        family.hash(&mut hash);
        for row in components.iter().flatten() {
            row.hash(&mut hash);
        }
    }
    format!("{:016x}", hash.finish())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 1 {
        return Err("FRESH_OUTPUT_DIR".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let mut fixtures = vec![];
    for (group, (base, composition)) in
        [(4096, "equal"), (65536, "equal"), (65536, "field_dominant")]
            .into_iter()
            .enumerate()
    {
        for layout in ["few_big", "many_tiny"] {
            let fixture = Fixture::with_layout(base, composition, layout)?;
            let factored = WordProgram::new(fixture.components.clone(), fixture.counts.clone())?
                .with_factored_opening();
            fixtures.push(Pair {
                fixture,
                factored,
                group,
            });
        }
    }
    let mut samples = vec![];
    for round in 0..4 {
        let mut family_checksums = std::collections::BTreeMap::new();
        for offset in 0..fixtures.len() {
            let pair = &fixtures[(offset + round) % fixtures.len()];
            let started = Instant::now();
            let frames = pair.fixture.frames(round as u64);
            let generation_ms = started.elapsed().as_secs_f64() * 1000.;
            let checksum = logical_hash(&frames);
            if let Some(old) = family_checksums.insert(pair.group, checksum.clone()) {
                assert_eq!(old, checksum, "partition changed logical records");
            }
            let occupancy:Vec<_>=[FIELD_MUL,BIT_AND,ADD_CARRY].into_iter().zip(pair.fixture.totals).map(|(id,live)|json!({
                "id":id,"live":live,"padded":live.max(1).next_power_of_two(),"occupancy":live as f64/live.max(1).next_power_of_two() as f64,
            })).collect();
            for mode in if (offset + round) % 2 == 0 {
                ["dense", "factored"]
            } else {
                ["factored", "dense"]
            } {
                let program = if mode == "dense" {
                    &pair.fixture.program
                } else {
                    &pair.factored
                };
                let started = Instant::now();
                let (proof, profile) = program.prove_profiled(&frames)?;
                let outer_ms = started.elapsed().as_secs_f64() * 1000.;
                let started = Instant::now();
                assert!(program.verify(&proof), "full proof rejected");
                let verify_ms = started.elapsed().as_secs_f64() * 1000.;
                if mode == "factored" {
                    assert_eq!(profile.opening.sumcheck_rounds, 0);
                    assert_eq!(profile.opening.sumcheck_table_capacity_bytes, 0);
                }
                std::fs::write(
                    out.join("proofs")
                        .join(format!("{}-{mode}-{round}.proof", pair.fixture.name)),
                    &proof,
                )?;
                let sample = json!({"fixture":pair.fixture.name,"group":pair.group,"mode":mode,"round":round,
                    "salt":round,"warmup":round==0,"checksum_noncryptographic":checksum,"generation_ms":generation_ms,
                    "outer_prove_ms":outer_ms,"verify_ms":verify_ms,"profile":profile,"proof_bytes":proof.len(),"accepted":true,
                    "family_totals":pair.fixture.totals,"occupancy":occupancy,"registered_components":pair.fixture.counts.len(),
                    "active_components":pair.fixture.counts.iter().filter(|&&n|n>0).count()});
                eprintln!(
                    "{}",
                    json!({"fixture":pair.fixture.name,"mode":mode,"round":round,"outer_ms":outer_ms,"verify_ms":verify_ms})
                );
                samples.push(sample);
                std::fs::write(
                    out.join("samples.json"),
                    serde_json::to_vec_pretty(&samples)?,
                )?;
            }
        }
    }
    let mut rejected = vec![];
    for pair in &fixtures {
        for (family, change) in [
            (0, "result"),
            (1, "result"),
            (2, "result"),
            (2, "final_carry"),
        ] {
            let mut bad = pair.fixture.frames(1);
            let per_family = pair.fixture.counts.len() / 3;
            let component = (family * per_family..(family + 1) * per_family)
                .find(|&c| !bad[c].is_empty())
                .unwrap();
            bad[component][0][if change == "result" { 2 } else { 3 }] ^= 1;
            for mode in ["dense", "factored"] {
                let program = if mode == "dense" {
                    &pair.fixture.program
                } else {
                    &pair.factored
                };
                let proof = program.prove(&bad)?;
                assert!(!program.verify(&proof), "malformed relation accepted");
                rejected.push(json!({"fixture":pair.fixture.name,"mode":mode,"family":family,"change":change,"rejected":true}));
            }
        }
    }
    std::fs::write(
        out.join("report.json"),
        serde_json::to_vec_pretty(&json!({
            "scope":"complete canonical arithmetic mock proofs, no resource/call permutation plan in either mode",
            "allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
            "registered_components_per_case":768,"warmups":1,"fresh_salted_measured_rounds":3,
            "same_logical_records_across_layouts_checked":true,"samples":samples,"rejections":rejected,
        }))?,
    )?;
    println!(
        "{}",
        json!({"sampled_valid_proofs":samples.len(),"all_verified":true,"rejected_controls":rejected.len()})
    );
    Ok(())
}
