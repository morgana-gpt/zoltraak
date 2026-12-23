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

use super::super::field::{Builder, Expr, port, wires};
use crate::description::WordSource::{self, Constant as C};

fn register(b: &mut Builder, prefix: &[WordSource], pos: &WordSource, value: &[WordSource]) {
    let end = b.advice(1);
    let cell =
        |clock: &[WordSource]| port(CELL, &[prefix, std::slice::from_ref(pos), clock, value]);
    b.left.push(cell(&[C(0)]));
    b.right.push(cell(&end));
}
pub(super) fn node(expanded: Option<u8>) -> Definition {
    let mut b = Builder::new(3, 0);
    let w = wires(0, 3);
    let prefix = [
        b.slice(&w[0], 0, 32),
        b.slice(&w[0], 32, 2),
        b.slice(&w[0], 34, 2),
        b.slice(&w[0], 36, 2),
    ];
    let base = b.slice(&w[0], BASE_SHIFT as usize, HEAP_BITS as usize);
    let pos = b.slice(&w[0], POS_SHIFT as usize, HEAP_BITS as usize);
    b.right.push(port(
        TREE,
        &[&prefix, &[base.clone(), pos.clone()], &w[1..]],
    ));
    register(&mut b, &prefix, &pos, &w[1..]);
    if let Some(mask) = expanded {
        let a = b.advice(3);
        let coord = |t| port(COORD, &[&prefix, &[base.clone(), t], &a[..2]]);
        let next = b.increment(&a[2]);
        b.right.push(coord(a[2].clone()));
        b.left.push(coord(next));
        let parent = Expr::pair(&w[1..]);
        let high = b.mul(parent.clone(), Expr::pair(&a[..2]));
        let child_base = b.shifted(&base, 1, 0);
        for (j, weight) in [parent.add(&high), high].into_iter().enumerate() {
            let child = b.shifted(&pos, 1, j as u64);
            let weight = b.field(weight);
            if mask & (1 << j) != 0 {
                b.left.push(port(
                    TREE,
                    &[&prefix, &[child_base.clone(), child], &weight],
                ));
            } else {
                register(&mut b, &prefix, &child, &weight);
            }
        }
    }
    b.finish(None, vec![])
}
