//! Targeted full-authentication controls for the factored cubic kernel.
//! Correctness and retained-byte evidence only; this executable is not a benchmark.
#[path = "arithmetic.rs"]
mod arithmetic;
#[allow(dead_code)]
#[path = "old_new_add.rs"]
mod fixture;
use rcs::word_chiplets::{matrix::*, protocol::*, tiling::*};
use serde_json::json;
use std::{alloc::System, path::PathBuf};
#[global_allocator]
static ALLOCATOR: System = System;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("FRESH_OUTPUT DIRECT_SALT1_ANCHOR".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let arithmetic = arithmetic::run()?;
    let mut mask_streams = Vec::new();
    for (id, retained) in [(MASK_LOW_PREFIX, false), (MASK_LEFT_RETAINED, true)] {
        for count in [1u32, 65, 129] {
            let component = ComponentImages {
                matrix: ComponentMatrix {
                    witness_words: 2,
                    rows: (0..2).map(AffineWord::column).collect(),
                },
                invocations: vec![Invocation {
                    chiplet: id,
                    image_rows: vec![0, 1],
                }],
            };
            let frames: Vec<_> = (0..count)
                .map(|i| {
                    let amount = u64::from(i) & 63;
                    let bits = if retained { 64 - amount } else { amount };
                    vec![
                        amount,
                        if bits == 64 {
                            u64::MAX
                        } else {
                            (1u64 << bits) - 1
                        },
                    ]
                })
                .collect();
            let program = WordProgram::new(vec![component], vec![count])?;
            let proof = program.prove(&[frames])?;
            assert!(program.verify(&proof));
            let name = format!(
                "mask-{}-{count}.proof",
                if retained { "retained" } else { "prefix" }
            );
            std::fs::write(out.join(&name), &proof)?;
            mask_streams.push(json!({"name":name,"count":count,"proof_bytes":proof.len()}));
        }
    }
    const COUNT: u32 = 1 << 20;
    let (key, _) = fixture::word_key(COUNT)?;
    let key = key.with_factored_opening();
    let (frames, checksum, _) = fixture::witness(COUNT, 1);
    let proof = key.prove(&frames)?;
    assert!(key.verify(&proof));
    assert_eq!(
        proof,
        std::fs::read(&args[1])?,
        "retained direct 1M Add anchor"
    );
    std::fs::write(out.join("direct-million-salt1.proof"), &proof)?;
    let report = json!({"scope":"full-authentication correctness and exact bytes, not timing",
        "arithmetic":arithmetic,"mask_streams":mask_streams,
        "retained_direct_add_streams_byte_identical":1,"direct_add_count":COUNT,
        "direct_add_checksum_noncryptographic":checksum,
        "native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads()});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"arithmetic_cases":report["arithmetic"]["verified_cases"].as_array().unwrap().len(),
        "arithmetic_negative_controls":report["arithmetic"]["negative_controls_rejected"],
        "mask_streams":6,"retained_direct_add_streams_byte_identical":1})
    );
    Ok(())
}
