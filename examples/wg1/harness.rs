//! Run both phases without depending on program state.
use witness::Instance;

pub fn run(discover: impl FnOnce() -> (Vec<Instance>, Vec<u64>)) {
    let (records, outputs) = discover();
    let prepared = writer::allocate(&records);
    #[cfg(feature = "no-alloc")]
    let result = crate::no_alloc::check(|| writer::write(prepared));
    #[cfg(not(feature = "no-alloc"))]
    let result = writer::write(prepared);
    println!("witness words {}", result.images.witness.len());
    for (index, record) in records.iter().enumerate() {
        println!(
            "instance {index}  component {}  inputs {:?}  stateful advice {:?}",
            record.component, record.inputs, record.advice
        );
    }
    println!("outputs {outputs:?}");
}
