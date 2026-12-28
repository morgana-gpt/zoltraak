use std::time::Instant;

fn main() {
    let start = Instant::now();
    let (records, []) = witness::generate();
    let discovered = start.elapsed();
    let prepared = writer::allocate(&records, 1, &writer::BalancedStaticScheduler);
    let start = Instant::now();
    let result = writer::write(prepared);
    println!(
        "WG1 {discovered:?}, WG2 {:?}, {} records and {} witness words",
        start.elapsed(),
        records.len(),
        result.images.witness.len()
    );
}
