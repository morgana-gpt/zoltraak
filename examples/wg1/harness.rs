//! Run both phases without depending on program state.
use witness::Instance;

pub fn run(
    discover: impl FnOnce() -> (Vec<Instance>, Vec<u64>),
    threads: usize,
    scheduler: &impl writer::Scheduler,
) {
    let start = std::time::Instant::now();
    let (records, outputs) = discover();
    let discovered = std::time::Instant::now();
    let prepared = writer::allocate(&records, threads, scheduler);
    let allocated = std::time::Instant::now();
    #[cfg(feature = "no-alloc")]
    let result = crate::no_alloc::check(|| writer::write(prepared));
    #[cfg(not(feature = "no-alloc"))]
    let result = writer::write(prepared);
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
            record.component, record.inputs, record.advice
        );
    }
    println!("outputs {outputs:?}");
}
