#[path = "../common/overhead.rs"]
mod overhead;
use overhead::{Trace, record};
use program::{Memory, RamAccess};
use witness::Instance;

const ENTRY: usize = witness::id!(program::entry);
const RAM: usize = witness::id!(program::ram);
const OUTPUTS: usize = 0;
const CHECKS: [[u64; 0]; 0] = [];
const ACCESSES: [[u64; 4]; 2] = [[1, 20, 30, 1], [1, 30, 40, 2]];

fn run(mut visit: impl FnMut(&[u64], &[u64])) {
    // The example's two requests are fixed in the entry component.
    let mut memory = std::hint::black_box(Memory::default());
    for args @ [idx, r, w, time] in ACCESSES {
        let (previous, gap) = memory.access(idx as u32, r, w, time as u32);
        visit(&args, &[previous as u64, gap as u64]);
    }
    std::hint::black_box(memory);
}

fn native(_: [u64; 0]) -> [u64; 0] {
    run(|_, _| {});
    []
}

fn discover(_: [u64; 0]) -> Trace {
    let mut records = Vec::with_capacity(3);
    records.push(record(ENTRY, &[], &[]));
    run(|args, advice| records.push(record(RAM, args, advice)));
    (records, [])
}

fn pair(lo: u64, hi: u64) -> u64 {
    lo | (hi << 32)
}

fn write(records: &[Instance], dst: &mut writer::Witness) {
    let images = &mut dst.images;
    let [left, right] = &mut images.permutation;
    let id = RAM as u64;
    // Entry calls and memory boundaries, with all 32-bit lanes packed last.
    left[..16].copy_from_slice(&[
        0,
        id,
        20,
        30,
        0,
        id,
        30,
        40,
        1,
        0,
        10,
        1,
        1,
        20,
        pair(1, 1),
        pair(1, 2),
    ]);
    right[..6].copy_from_slice(&[1, 0, 10, 1, pair(1, 2), 40]);
    for (j, record) in records[1..].iter().enumerate() {
        let [idx, r, w, time] = record.inputs()[..] else {
            unreachable!()
        };
        let [previous, gap] = record.advice()[..] else {
            unreachable!()
        };
        let carry = previous ^ gap ^ time;
        let addr = pair(idx, time);
        images.witness[4 * j..][..4].copy_from_slice(&[r, w, addr, pair(previous, gap)]);
        images.boolean[0][j] = pair(carry, previous ^ carry);
        images.boolean[1][j] = pair(1, gap ^ carry);
        images.boolean[2][j] = pair(1, (carry >> 1) ^ carry);
        left[16 + 3 * j..][..3].copy_from_slice(&[1, addr, w]);
        right[6 + 8 * j..][..8].copy_from_slice(&[1, pair(idx, previous), r, 0, id, r, w, addr]);
    }
}
fn main() {
    overhead::run();
}
