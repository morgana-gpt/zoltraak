//! Display a discovery trace without depending on the program's state.
use rcs::dsl::build::Instance;

pub fn run(discover: impl FnOnce() -> (Vec<Instance>, Vec<u64>)) {
    let (records, outputs) = discover();
    for (index, record) in records.iter().enumerate() {
        println!(
            "instance {index}  component {}  inputs {:?}  stateful advice {:?}",
            record.component, record.inputs, record.advice
        );
    }
    println!("outputs {outputs:?}");
}
