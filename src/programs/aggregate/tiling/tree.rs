//! Expanding a suffix computes both child weights. Register a terminal child
//! here and pass a tree edge only to a child that will itself expand.
use super::{CELL, COORD, Definition, TREE, W};

const HEAP_BITS: u8 = (W + 1) as u8;
const BASE_SHIFT: u8 = 38;
const POS_SHIFT: u8 = BASE_SHIFT + HEAP_BITS;
const _: () = assert!(POS_SHIFT + HEAP_BITS <= 64);

#[cfg(feature = "prover")]
pub(super) fn key(header: &[u64], depth: usize, pos: usize) -> u64 {
    let [child, query, axis, chunk] = header[..4] else {
        unreachable!()
    };
    debug_assert!(child <= u64::from(u32::MAX) && query < 4 && axis < 4 && chunk < 4);
    child
        | (query << 32)
        | (axis << 34)
        | (chunk << 36)
        | ((1 << depth) << BASE_SHIFT)
        | ((pos as u64) << POS_SHIFT)
}

circuit_part!("tree");
