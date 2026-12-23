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
