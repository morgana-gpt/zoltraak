#[path = "../common/overhead.rs"]
mod overhead;
use overhead::{Trace, record};
use witness::Instance;
const OUTPUTS: usize = 1;
const CHECKS: [[u64; 2]; 64] = {
    let mut inputs = [[u64::MAX, 0]; 64];
    let mut i = 0;
    while i < 64 {
        inputs[i][1] = i as u64;
        i += 1;
    }
    inputs
};

fn native([value, shift]: [u64; 2]) -> [u64; 1] {
    [value << shift]
}

fn discover(input: [u64; 2]) -> Trace {
    (vec![record(0, &input, &[])], native(input))
}

fn write(records: &[Instance], dst: &mut writer::Witness) {
    let [x, s] = records[0].inputs()[..] else {
        unreachable!()
    };
    let factor = 1u64 << s;
    let mask = factor - 1;
    let keep = u64::MAX >> s;
    let cleared = x & keep;
    let result = x << s;
    let images = &mut dst.images;
    images
        .witness
        .copy_from_slice(&[x, s, result, mask, cleared]);
    let [a, b, c] = &mut images.boolean;
    a.copy_from_slice(&[s, 0, x, 0]);
    b.copy_from_slice(&[!63, 0, keep, 0]);
    c.copy_from_slice(&[0, 0, cleared, 0]);
    // The two rows at each width share a word. A valid mask leaves
    // a mask of the low i shift bits after each halving.
    let mut remaining = mask;
    for i in (0..6).rev() {
        let width = 1 << i;
        let ones = (1u64 << width) - 1;
        let select = 0u64.wrapping_sub((s >> i) & 1) & ones;
        // The first scoped pair forms a 64-bit bag before the clearing row.
        // The smaller pairs share the last word.
        let word = if width == 32 { 1 } else { 3 };
        let offset = (128 - 4 * width) % 64;
        let hi = remaining >> width;
        a[word] |= (select | ((ones ^ select) << width)) << offset;
        b[word] |= ((!remaining & ones) | (hi << width)) << offset;
        remaining = (remaining & ones) ^ hi ^ select;
    }
    for (out, word) in images.field.iter_mut().zip([cleared, factor, result]) {
        out.copy_from_slice(&[word, 0]);
    }
}
fn main() {
    overhead::run();
    word_operations();
}

// Compare all four operations on the same six-bit count. WG2 includes the
// complete witness and images. Native and WG1 produce the same trace records.
fn word_operations() {
    overhead::component(
        "shl, shr, rotate_left and rotate_right together",
        witness::id!(program::six_bit),
        [0x0123_4567_89ab_cdef, 13],
        |[x, s]| {
            [
                x << s,
                x >> s,
                x.rotate_left(s as u32),
                x.rotate_right(s as u32),
            ]
        },
    );
}
