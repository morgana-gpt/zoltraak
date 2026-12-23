//! Compare point decisions for the same XMSS program and the same claims.
//! After generating XMSS, run with cargo run --release --example vspark
//! from examples/xmss. Preparation is timed separately. Each timed decision
//! includes building equality tables at a fresh point.
use rcs::{
    E, Result, Verifier,
    dsl::build::Program,
    verifier::{Accumulator, Profile, VsparkMatrix},
};
use std::{hint::black_box, time::Instant};

fn median_us(claims: &[Accumulator], check: impl Fn(&Accumulator) -> Result<()>) -> Result<f64> {
    let mut samples = Vec::new();
    for q in &claims[..3] {
        check(q)?;
    }
    for q in claims {
        let start = Instant::now();
        check(black_box(q))?;
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    Ok(samples[samples.len() / 2].as_secs_f64() * 1e6)
}

fn main() -> Result<()> {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let profile = Profile::default();
    let start = Instant::now();
    let sparse = Verifier::naive(built.lower_sparse(profile)?)?;
    let setup = start.elapsed();
    let dim = sparse.program().tensor_dimension();

    // Reproducible challenges. The sparse verifier independently checks
    // every claimed value before we compare the various chunk sizes.
    let reference = Verifier::vspark(&built, profile)?;
    let mut state = 0xb5ae_d42b_4dee_1c23u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut claims = Vec::new();
    for _ in 0..31 {
        let point: Vec<_> = (0..dim).map(|_| E::new(next(), next())).collect();
        claims.push(Accumulator {
            program_id: sparse.program_id(),
            value: reference.matrix().eval(&point)?,
            point,
        });
    }

    println!(
        "XMSS tensor, {dim} coordinates, {} measured decisions",
        claims.len()
    );
    println!("method\tchunk_bits\tsetup_ms\tarena_KiB\ttable_mul\tother_mul\tmedian_us\tspeedup");
    let base = median_us(&claims, |q| sparse.decide_accumulator(q))?;
    println!(
        "sparse\t-\t{:.3}\t-\t-\t-\t{base:.2}\t1.00",
        setup.as_secs_f64() * 1e3
    );
    // Every V-SPARK table size uses the same key and the same points.
    for q in &mut claims {
        q.program_id = reference.program_id();
    }
    for bits in [1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 16] {
        let start = Instant::now();
        let matrix = VsparkMatrix::new(&built, profile, bits)?;
        let stats = matrix.stats();
        let v = Verifier::new(matrix)?;
        let setup_ms = start.elapsed().as_secs_f64() * 1e3;
        let kib = stats.arena_elements * size_of::<E>() / 1024;
        let us = median_us(&claims, |q| v.decide_accumulator(q))?;
        println!(
            "vspark\t{bits}\t{setup_ms:.3}\t{kib}\t{}\t{}\t{us:.2}\t{:.2}",
            stats.table_products,
            stats.products,
            base / us
        );
    }
    Ok(())
}
