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

// The WG2 side is bit-tight, including between tuples. Extract exactly one
// tuple even when both ends share words with neighboring slots.
pub fn slot(image: &[u64], start: usize, bits: usize) -> Vec<u64> {
    let mut words = vec![0; bits.div_ceil(64)];
    for i in 0..bits {
        let pos = start + i;
        words[i / 64] |= ((image[pos / 64] >> (pos % 64)) & 1) << (i % 64);
    }
    words
}

pub fn balanced(
    built: &BuiltProgram,
    result: &writer::Witness,
    left: Vec<Vec<u64>>,
    right: Vec<Vec<u64>>,
) -> bool {
    let mut sides = [left, right];
    for (id, range) in result.components.iter().enumerate() {
        let component = &built.components[id];
        for i in 0..range.count {
            let start = range.base.witness + i * range.stride.witness;
            let w = &result.images.witness[start..start + range.stride.witness];
            if !component.satisfies(w) {
                return false;
            }
            if let Some(port) = component.custom() {
                let (input, output) = port.split_frame(w).unwrap();
                sides[1].push([&[0, id as u64][..], input, output].concat());
                continue;
            }
            for (side, tuples) in sides.iter_mut().enumerate() {
                let data = result.permutation_instance(id, i, side);
                let mut offset = 0;
                for &bits in writer::TUPLE_BITS[id][side] {
                    tuples.push(slot(data, offset, bits));
                    offset += bits;
                }
            }
        }
    }
    // Removing high zero words is equivalent to extending both sides to
    // the same width. Keep multiplicities, including all-zero tuples.
    for side in &mut sides {
        for tuple in &mut *side {
            while tuple.last() == Some(&0) {
                tuple.pop();
            }
        }
        side.sort_unstable();
    }
    sides[0] == sides[1]
}
