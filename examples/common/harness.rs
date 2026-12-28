//! Run both phases without depending on program state.
use witness::Instance;

fn write(prepared: writer::Prepared<'_>) -> writer::Witness {
    #[cfg(feature = "no-alloc")]
    return crate::no_alloc::check(|| writer::write(prepared));
    #[cfg(not(feature = "no-alloc"))]
    writer::write(prepared)
}

pub fn run<const M: usize>(
    discover: impl Fn() -> (Vec<Instance>, [u64; M]),
    threads: usize,
    scheduler: &impl writer::Scheduler,
) {
    let start = std::time::Instant::now();
    let (records, outputs) = discover();
    let discovered = std::time::Instant::now();
    let prepared = writer::allocate(&records, threads, scheduler);
    let allocated = std::time::Instant::now();
    let result = write(prepared);
    println!(
        "threads {threads}  discovery {:?}  allocation {:?}  WG2 {:?}",
        discovered - start,
        allocated - discovered,
        allocated.elapsed()
    );
    println!("witness words {}", result.images.witness.len());
    for (index, record) in records.iter().enumerate() {
        println!(
            "instance {index}  component {}  inputs {:?}  stateful advice {:?}",
            record.component,
            record.inputs(),
            record.advice()
        );
    }
    println!("outputs {outputs:?}");
    if std::env::args().nth(2).as_deref() == Some("--bench") {
        benchmark(discover, threads, scheduler);
    }
}

fn benchmark<const M: usize>(
    discover: impl Fn() -> (Vec<Instance>, [u64; M]),
    threads: usize,
    scheduler: &impl writer::Scheduler,
) {
    let repeats = if threads == 1 { 10_000 } else { 100 };
    let sample = || {
        let start = std::time::Instant::now();
        for _ in 0..repeats {
            let (records, outputs) = discover();
            let prepared = writer::allocate(&records, threads, scheduler);
            let result = write(prepared);
            std::hint::black_box((outputs, result));
        }
        start.elapsed().as_secs_f64() * 1e9 / repeats as f64
    };
    sample();
    let samples = [(); 10].map(|_| sample());
    let mean = samples.iter().sum::<f64>() / samples.len() as f64;
    let variance =
        samples.iter().map(|t| (t - mean).powi(2)).sum::<f64>() / (samples.len() - 1) as f64;
    println!(
        "WG1 + allocation + WG2, 10 batches of {repeats}: {mean:.1} ± {:.1} ns/trace (sample SD)",
        variance.sqrt()
    );
}
