//! Constraint and permutation checks for generated EVM fixtures.
use rcs::dsl::build::{BuiltProgram, Program};
use witness::Instance;

#[path = "stack.rs"]
mod stack;
pub use stack::generated;

pub fn build() -> BuiltProgram {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    built
}

pub fn write(records: &[Instance], threads: usize) -> writer::Witness {
    writer::write(writer::allocate(
        records,
        threads,
        &writer::BalancedStaticScheduler,
    ))
}

pub fn balanced(
    built: &BuiltProgram,
    result: &writer::Witness,
    left: Vec<Vec<u64>>,
    right: Vec<Vec<u64>>,
) -> bool {
    built.check_witness(result, [left, right])
}
