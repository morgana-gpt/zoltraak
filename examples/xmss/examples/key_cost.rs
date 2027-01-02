//! Measure setup only. Each sample creates a new key and excludes destruction.
use rcs::{Protocol, Result, dsl::build::Program};
use std::time::Instant;

fn build() -> Result<Protocol> {
    let built = program::Target::build();
    let terms = affine_kernels::extract().map_err(|e| rcs::Error::Description(e.to_string()))?;
    built.install_extraction(&terms)?;
    Protocol::vspark_wg2_only(&built, Default::default())
}

fn main() -> Result<()> {
    println!("trial,build_us,load_us,verifier_bytes,prover_bytes");
    for trial in 0..=10 {
        let start = Instant::now();
        let reference = build()?;
        let built = start.elapsed();
        let start = Instant::now();
        let loaded = xmss::wg2_protocol()?;
        let loaded_time = start.elapsed();
        assert_eq!(reference.program_id(), loaded.program_id());
        assert_eq!(reference.program_stats()?, loaded.program_stats()?);
        assert_eq!(reference.channel_stats()?, loaded.channel_stats()?);
        println!(
            "{trial},{},{},{},{}",
            built.as_micros(),
            loaded_time.as_micros(),
            prepared::VERIFIER.len(),
            prepared::PROVER.len()
        );
    }
    Ok(())
}
