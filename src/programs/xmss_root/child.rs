//! Standalone XMSS proofs have no incoming claim. Hard-code the digests
//! of the two neutral openings in the key and accept no advice for them.
use super::{
    field::{Assembly, Builder, Kernel, port, wires},
    fold,
};
use crate::{
    description::WordSource::Constant as C,
    verifier::{MatrixPair, accumulation::record_digest},
};
pub(super) const END: usize = fold::END + 1;
pub(super) const PUBLIC: u64 = u64::from_le_bytes(*b"RCSpubl1");
pub(super) const INPUT: u64 = u64::from_le_bytes(*b"XMSSkid1");

pub(super) fn build(p: &mut Assembly, neutral: &MatrixPair) -> Kernel {
    assert_eq!(p.len(), fold::END);
    let mut b = Builder::new(6, 0);
    let w = wires(0, 6);
    b.right.push(port(INPUT, &[&w]));
    b.left.push(port(super::sponge::START, &[&w[..1], &w[2..]]));
    b.left.push(port(PUBLIC, &[&w[..2]]));
    for step in 0..13 {
        b.left
            .push(port(super::keccak::RUN, &[&w[..1], &[C(step)]]));
    }
    let t = &neutral.tensor;
    for (kind, v) in [
        (0, [&t.point[..], &[t.value]].concat()),
        (
            2,
            [&neutral.keccak_point[..], &[neutral.keccak_value]].concat(),
        ),
    ] {
        let digest = record_digest(kind, &v).words().map(C);
        b.left
            .push(port(fold::RECORD, &[&w[..1], &[C(kind as u64)], &digest]));
    }
    p.add("child.start", b.finish(None, vec![]))
}
