//! Measure one key build and repeated verification of already produced block proofs.
//! Run with TRIALS followed by one or more PARENT CHILD PROOF.json triples.
//! Supply the expected hashes separately. Trial zero is a warm-up for each proof.
//! With `--features profile-verifier`, the additional columns are inclusive
//! milliseconds. Tiling and PCS contains the matrix evaluations and WHIR.
//! BitZ contains GKR. The verifier runs the checks in the same order either way.
use evm_block::{BlockProof, Key};
use std::{env, error::Error, fs, num::NonZeroUsize, time::Instant};

#[cfg(feature = "profile-verifier")]
#[path = "support/phases.rs"]
mod phases;

#[cfg(feature = "profile-verifier")]
const NAMES: [&str; 17] = [
    "Verify tiled header",
    "Hash tiled header",
    "Verify BitZ",
    "BitZ weights",
    "BitZ reconstruction",
    "BitZ images",
    "Verify GKR",
    "BitZ terminal",
    "Verify BitZ row opening",
    "Verify Keccak prefix",
    "Verify common quadratic layer",
    "Verify affine contraction",
    "Verify tiling and PCS",
    "Evaluate tiling matrix",
    "Verify WHIR opening",
    "Decide program tensor",
    "Evaluate V-SPARK opening",
];

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let usage = "expected TRIALS PARENT CHILD PROOF.json [PARENT CHILD PROOF.json ...]";
    let trials: NonZeroUsize = args.next().ok_or(usage)?.parse()?;
    let mut inputs = Vec::new();
    while let Some(parent) = args.next() {
        let child = args.next().ok_or(usage)?;
        let path = args.next().ok_or(usage)?;
        inputs.push((
            const_hex::decode_to_array::<_, 32>(parent)?,
            const_hex::decode_to_array::<_, 32>(child)?,
            fs::read(path)?,
        ));
    }
    if inputs.is_empty() {
        return Err(usage.into());
    }
    let source = if cfg!(feature = "generated-vspark") {
        "load"
    } else {
        "build"
    };
    let start = Instant::now();
    let key = Key::new()?;
    eprintln!(
        "key_{source}_ms={:.6}",
        start.elapsed().as_secs_f64() * 1000.0
    );
    #[cfg(feature = "profile-verifier")]
    let timers = phases::install()?;
    print!("case,trial,proof_bytes,json_bytes,decode_ms,verify_ms");
    #[cfg(feature = "profile-verifier")]
    print!(",{}", NAMES.join(","));
    println!();
    for trial in 0..=trials.get() {
        for (case, (parent, child, bytes)) in inputs.iter().enumerate() {
            let start = Instant::now();
            let proof: BlockProof = serde_json::from_slice(bytes)?;
            let decode_ms = start.elapsed().as_secs_f64() * 1000.0;
            let start = Instant::now();
            key.verify(*parent, *child, &proof)?;
            let verify_ms = start.elapsed().as_secs_f64() * 1000.0;
            print!(
                "{case},{trial},{},{},{decode_ms:.6},{verify_ms:.6}",
                proof.proof.len(),
                bytes.len()
            );
            #[cfg(feature = "profile-verifier")]
            for ms in timers.take_ms() {
                print!(",{ms:.6}");
            }
            println!();
        }
    }
    Ok(())
}
