//! Compile the generated kernels and both witness passes in one test crate.
extern crate self as affine_kernels;
extern crate self as program;
mod kernels;
mod loops;
mod wg1;
mod wg2;

pub use kernels::*;
pub use loops::Target;
use rcs::dsl::build::{Image, Program};

fn main() {
    let p = Target::build();
    p.install_extraction(&extract().unwrap()).unwrap();
    let _key = rcs::Verifier::vspark(&p, Default::default()).unwrap();
    for (n, bit) in [(0, 0), (2, 1), (4, 0)] {
        let (records, []) = wg1::wg1(&mut (), &[n, bit, 1]);
        assert_eq!(records.len(), (n + bit + 3) as usize);
        assert_eq!(records.last().unwrap().inputs(), [0x1234, 1, 0]);
        let written = wg2::write(wg2::allocate(&records, 1, &wg2::BalancedStaticScheduler));
        let mut offsets = [0; 3];
        let mut previous = None;
        for record in &records {
            let id = record.component;
            let r = written.components[id];
            let i = offsets[id];
            offsets[id] += 1;
            let start = r.base.witness + i * r.stride.witness;
            let w = &written.images.witness[start..start + r.stride.witness];
            let c = &p.components[id];
            assert!(c.satisfies(w));
            let [send, receive] = [0, 1].map(|side| {
                let stride = r.stride.permutation[side];
                let start = r.base.permutation[side] + i * stride;
                let tuple = &written.images.permutation[side][start..start + stride];
                let image = [Image::Left, Image::Right][side];
                assert_eq!(tuple, c.declaration().evaluate(image, w));
                let mut padded = [0; 3];
                padded[..stride].copy_from_slice(tuple);
                padded
            });
            if let Some(expected) = previous {
                assert_eq!(expected, receive);
            }
            previous = Some(send);
        }
        assert_eq!(offsets, [n as usize + 1, bit as usize + 1, 1]);
    }
    // A recursive call per iteration would exhaust the stack.
    let (records, []) = wg1::wg1(&mut (), &[30_000, 0, 1]);
    assert_eq!(records.len(), 30_003);
}
