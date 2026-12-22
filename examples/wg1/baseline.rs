#[path = "../common/overhead.rs"]
mod overhead;
use overhead::{Trace, record};
use witness::Instance;

const ROOT: usize = witness::id!(program::components::root);
const BRANCH: usize = witness::id!(wg1::branch);
const LEAF: usize = witness::id!(wg1::leaf);
const OUTPUTS: usize = 3;
const CHECKS: [[u64; 2]; 2] = [[BRANCH as u64, 0], [BRANCH as u64, u64::MAX]];

fn run([target, x]: [u64; 2]) -> ([u64; 3], [u64; 2]) {
    assert_eq!(target, BRANCH as u64);
    let mut log = Vec::new();
    let mut append = |value| {
        log.push(value);
        log.len() as u64
    };
    let a = append(x << 1);
    let b = append(x << 1);
    let sum = a ^ b;
    let last = append(sum);
    std::hint::black_box(log);
    ([sum, sum, last], [a, b])
}

fn native(input: [u64; 2]) -> [u64; 3] {
    run(input).0
}

fn discover(input: [u64; 2]) -> Trace {
    let ([sum, _, last], [a, b]) = run(input);
    let x = input[1];
    (
        vec![
            record(ROOT, &input, &[sum, last]),
            record(BRANCH, &[x], &[a, b]),
            record(LEAF, &[x << 1], &[a]),
            record(LEAF, &[x << 1], &[b]),
        ],
        [sum, sum, last],
    )
}

// The target and terminator occupy the final 24 bits of each call.
fn call(target: u64, arg: u64, result: u64) -> [u64; 3] {
    [arg, result, target | (1 << 16)]
}

fn write(records: &[Instance], dst: &mut writer::Witness) {
    let [root, branch, first, second] = records else {
        unreachable!()
    };
    let x = root.inputs()[1];
    let y = branch.inputs()[0];
    let twice = y << 1;
    let [a, b] = branch.advice()[..] else {
        unreachable!()
    };
    let images = &mut dst.images;
    images.witness.copy_from_slice(&[
        x,
        x,
        root.advice()[0],
        root.inputs()[0],
        y,
        twice,
        a,
        b,
        first.inputs()[0],
        first.advice()[0],
        second.inputs()[0],
        second.advice()[0],
    ]);
    for lane in &mut images.boolean {
        lane.copy_from_slice(&[x, twice]);
    }
    let leaf = LEAF as u64;
    let [left, right] = &mut images.permutation;
    left[..3].copy_from_slice(&call(root.inputs()[0], x, root.advice()[0]));
    // Both outgoing calls belong to the branch instance, with no gap between them.
    let suffix = leaf | (1 << 16);
    left[3..].copy_from_slice(&[
        twice,
        a,
        suffix | (twice << 24),
        (twice >> 40) | (b << 24),
        (b >> 40) | (suffix << 24),
    ]);
    right[..3].copy_from_slice(&call(BRANCH as u64, y, a ^ b));
    right[3..6].copy_from_slice(&call(leaf, first.inputs()[0], first.advice()[0]));
    right[6..].copy_from_slice(&call(leaf, second.inputs()[0], second.advice()[0]));
}
fn main() {
    overhead::run();
}
