#[path = "../common/overhead.rs"]
mod overhead;
use overhead::{Trace, record};
use witness::Instance;

const A: usize = witness::id!(program::component_a);
const B: usize = witness::id!(program::component_b);
const C: usize = witness::id!(program::component_c);
const OUTPUTS: usize = 2;
const CHECKS: [[u64; 2]; 2] = [[0, 1], [u64::MAX, 1 << 63]];

fn exchange(input: u64, mask: u64) -> [u64; 3] {
    let x = input << 1;
    let y = x ^ mask;
    [x, y, x ^ y]
}

// With no observable messages the two XORs cancel. Let the optimizer
// exploit this in the minimal baseline. Discovery must retain x and y.
fn native([a, b]: [u64; 2]) -> [u64; 2] {
    [exchange(a, 3)[2] << 1, exchange(b, 5)[2] << 1]
}

fn discover(input @ [a, b]: [u64; 2]) -> Trace {
    let [x, y, z] = exchange(a, 3);
    let [u, v, w] = exchange(b, 5);
    (
        vec![
            record(A, &input, &[1, 2, 3, 4, 5, 6, x, z, u, w]),
            record(B, &[a, 1, 2, 3], &[y]),
            record(B, &[b, 4, 5, 6], &[v]),
            record(C, &[x, y, 3], &[]),
            record(C, &[u, v, 6], &[]),
        ],
        [z << 1, w << 1],
    )
}

fn write(records: &[Instance], dst: &mut writer::Witness) {
    let images = &mut dst.images;
    let [left, right] = &mut images.permutation;
    let msg = (1u64 << 63) | ((A as u64) << 2);
    let a = &records[0];
    images.witness[..2].copy_from_slice(a.inputs());
    images.witness[2..12].copy_from_slice(a.advice());
    for (i, mask) in [3, 5].into_iter().enumerate() {
        let [cx, cy, reply] = a.advice()[3 * i..][..3] else {
            unreachable!()
        };
        let x = a.advice()[6 + 2 * i];
        let z = a.advice()[7 + 2 * i];
        left[6 * i..][..6].copy_from_slice(&[5, B as u64, a.inputs()[i], cx, cy, reply]);
        left[12 + 3 * i..][..3].copy_from_slice(&[msg + 1, cy, x ^ mask]);
        right[6 * i..][..6].copy_from_slice(&[msg, cx, x, msg + 2, reply, z]);

        let b = &records[1 + i];
        let [input, cx, cy, reply] = b.inputs()[..] else {
            unreachable!()
        };
        let x = input << 1;
        let y = b.advice()[0];
        images.witness[12 + 5 * i..][..5].copy_from_slice(&[input, cx, cy, reply, y]);
        left[18 + 8 * i..][..8].copy_from_slice(&[msg, cx, x, 4, C as u64, x, y, reply]);
        right[12 + 9 * i..][..9].copy_from_slice(&[
            5,
            B as u64,
            input,
            cx,
            cy,
            reply,
            msg + 1,
            cy,
            y,
        ]);

        let c = &records[3 + i];
        let [x, y, reply] = c.inputs()[..] else {
            unreachable!()
        };
        images.witness[22 + 3 * i..][..3].copy_from_slice(c.inputs());
        left[34 + 3 * i..][..3].copy_from_slice(&[msg + 2, reply, x ^ y]);
        right[30 + 5 * i..][..5].copy_from_slice(&[4, C as u64, x, y, reply]);
    }
}
fn main() {
    overhead::run();
}
