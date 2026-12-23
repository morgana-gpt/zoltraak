use super::super::field::Definition;
use super::{BYTE, DESCRIPTOR, TILES, WALK, WORD};

pub(super) const BATCH: usize = 8;
pub(super) const BYTES: usize = 22;
// The statement ends on a word boundary. The fixed header prefix is followed
// by the two dimension bytes and the encoded u64 descriptor count.
const LEADING: usize = (8 - (crate::verifier::shape::HEADER_DOMAIN.len() + 10) % 8) % 8;

pub(super) fn edges(count: usize) -> impl Iterator<Item = (usize, usize)> {
    let limit = count * BYTES;
    let mut begin = 0;
    std::iter::from_fn(move || {
        if begin == limit {
            return None;
        }
        let whole = count == BATCH && begin >= LEADING && begin + 8 <= limit;
        let end = begin + if whole { 8 } else { 1 };
        let edge = (begin, end);
        begin = end;
        Some(edge)
    })
}

pub(super) fn position(first: usize, offset: usize) -> u64 {
    TILES | (((first + offset / BYTES) as u64) << 16) | (offset % BYTES) as u64
}

use super::super::field::{Builder, Expr, port, wires};
use crate::{E, description::WordSource::Constant as C};

pub(super) fn component(count: usize) -> Definition {
    assert!(count == 1 || count == BATCH);
    let n = 4 + count * 5;
    let mut b = Builder::new(n, edges(count).count());
    let w = wires(0, n);
    let next = b.add32(&w[1], &C(count as u64));
    if count == BATCH {
        let low = b.slice(&w[1], 0, BATCH.ilog2() as usize);
        b.zero(Expr::word(&low));
    }
    b.right.push(port(WALK, &[&w[..4]]));
    b.left.push(port(
        WALK,
        &[&w[..1], std::slice::from_ref(&next), &w[2..4]],
    ));
    let mut fields = Vec::new();
    let mut pos = 0;
    for (i, data) in w[4..].chunks_exact(5).enumerate() {
        let index = b.shifted(&w[1], 0, i as u64);
        for (word, width) in data.iter().zip([32, 8, 8, 64, 64]) {
            b.unsigned(word, width);
            let end = pos + width / 8;
            fields.push((pos, end, word));
            pos = end;
        }
        b.left
            .push(port(DESCRIPTOR, &[&w[..1], &[index], data, &w[2..4]]));
    }
    // Encode the same sequence of little-endian bytes as the native header.
    let mut from = b.shifted(&w[1], 16, TILES);
    let mut values = Vec::new();
    for (start, end) in edges(count) {
        let mut sum = Expr::default();
        for &(lo, hi, word) in &fields {
            let a = start.max(lo);
            let z = end.min(hi);
            if a < z {
                let part = b.slice(word, 8 * (a - lo), 8 * (z - a));
                sum = sum.add(&Expr::word(&part).scale(E::new(1 << (8 * (a - start)), 0)));
            }
        }
        let value = b.base(sum);
        let to = if end == count * BYTES {
            b.shifted(&next, 16, TILES)
        } else {
            b.shifted(&w[1], 16, position(0, end))
        };
        b.left.push(port(
            if end - start == 8 { WORD } else { BYTE },
            &[&w[..1], &[from, to.clone(), value.clone()]],
        ));
        values.push(value);
        from = to;
    }
    b.finish(None, values)
}

#[cfg(all(test, feature = "prover"))]
mod tests {
    use super::super::Assembly;
    use super::*;

    #[test]
    fn packed_edges_match_canonical_bytes_across_descriptors_and_at_last_ordinal() {
        for (count, first) in [(1, u32::MAX - 1), (BATCH, u32::MAX - 15)] {
            let kernel = Assembly::default().add("test", component(count));
            let mut args = vec![9, u64::from(first), 28, 12];
            let mut expected = vec![];
            for i in 0..count {
                let z = 0x89ab_cdef ^ i as u32;
                let local = 0x6745_2301_efcd_ab89 ^ i as u64;
                let src = 0xfedc_ba98_7654_3210 ^ i as u64;
                args.extend([z.into(), 17, 23, local, src]);
                expected.extend(z.to_le_bytes());
                expected.extend([17, 23]);
                expected.extend(local.to_le_bytes());
                expected.extend(src.to_le_bytes());
            }
            let (frame, outputs) = kernel.run(&args, &[], |_, _| unreachable!()).unwrap();
            let ports: Vec<_> = kernel
                .messages(&frame)
                .filter(|(p, _)| p[0] == C(BYTE) || p[0] == C(WORD))
                .collect();
            assert_eq!(ports.len(), outputs.len());
            for (((port, frame), &value), (lo, hi)) in ports.iter().zip(&outputs).zip(edges(count))
            {
                let mut bytes = [0; 8];
                bytes[..hi - lo].copy_from_slice(&expected[lo..hi]);
                assert_eq!(value, u64::from_le_bytes(bytes));
                assert_eq!(port[4].evaluate(frame), value);
                assert_eq!(port[2].evaluate(frame), position(first as usize, lo));
                assert_eq!(port[3].evaluate(frame), position(first as usize, hi));
                if hi - lo == 8 {
                    assert_eq!(
                        (lo + crate::verifier::shape::HEADER_DOMAIN.len() + 10) % 8,
                        0
                    );
                    assert_eq!(port[0], C(WORD));
                } else {
                    assert_eq!(port[0], C(BYTE));
                }
            }
        }
    }
}
