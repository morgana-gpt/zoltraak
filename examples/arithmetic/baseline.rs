#[path = "../common/overhead.rs"]
mod overhead;
use overhead::{Trace, record};
use witness::Instance;

const OUTPUTS: usize = 2;
const CHECKS: [[u64; 3]; 5] = [
    [0, 0, 0],
    [0, 0, 1],
    [u64::MAX, 0, 1],
    [u64::MAX, u64::MAX, 1],
    [0x5555555555555555, 0xaaaaaaaaaaaaaaaa, 0],
];

fn native([x, y, cin]: [u64; 3]) -> [u64; 2] {
    let (sum, c) = x.carrying_add(y, cin != 0);
    [sum, c as u64]
}

fn discover(input: [u64; 3]) -> Trace {
    (vec![record(0, &input, &[])], native(input))
}

fn write(records: &[Instance], dst: &mut writer::Witness) {
    let [x, y, cin] = records[0].inputs()[..] else {
        unreachable!()
    };
    let [sum, carry] = native([x, y, cin]);
    let incoming = sum ^ x ^ y;
    let outgoing = (incoming >> 1) | (carry << 63);
    dst.images.witness.copy_from_slice(&[x, y, outgoing, cin]);
    let [a, b, c] = &mut dst.images.boolean;
    a[0] = x ^ incoming;
    b[0] = y ^ incoming;
    c[0] = outgoing ^ incoming;
}

fn main() {
    overhead::run();
    overhead::component(
        "GF64 product",
        witness::id!(program::base_product),
        [0x8000_0000_0000_0003, 0xdead_beef_0123_4567],
        |[x, y]| [(rcs::K(x) * rcs::K(y)).0],
    );
    overhead::component(
        "mul21",
        witness::id!(program::mul21),
        [0x1fffff, 0x123456],
        |[x, y]| [x * y],
    );
    overhead::component(
        "mul64",
        witness::id!(program::mul64),
        [u64::MAX, 0xdeadbeef01234567],
        |[x, y]| {
            let p = x as u128 * y as u128;
            [p as u64, (p >> 64) as u64]
        },
    );
    overhead::component(
        "mul65",
        witness::id!(program::mul65),
        [u64::MAX, 1, 0xdeadbeef01234567, 1],
        |[a, h, b, k]| {
            let p = a as u128 * b as u128;
            let mid = (p >> 64) + a as u128 * k as u128 + b as u128 * h as u128;
            [p as u64, mid as u64, (mid >> 64) as u64 + h * k]
        },
    );
}
