use super::super::field::{Builder, Expr, port, wires};
use crate::{description::WordSource::Constant as C, transcript::ONE};

pub(super) fn definition(l: Layout, kind: Kind) -> Definition {
    let descriptor = 4 + address::chunks(l).count().div_ceil(PER_WORD);
    let mut b = Builder::new(descriptor + 8, 8);
    let w = wires(0, descriptor + 8);
    let view = usize::from(!matches!(kind, Kind::Word));
    b.right.push(port(
        ADMISSIBLE,
        &[
            &w[..2],
            &[C(view as u64), C(matches!(kind, Kind::Keccak) as u64)],
            &w[2..descriptor],
        ],
    ));
    let mut sums = w[descriptor..].to_vec();
    b.right.push(port(CURSOR, &[&w[..2], &sums]));
    let mut keys: Vec<_> = address::chunks(l)
        .enumerate()
        .map(|(i, (axis, chunk))| {
            let addr = b.slice(
                &w[4 + i / PER_WORD],
                INDEX_BITS * (i % PER_WORD),
                INDEX_BITS,
            );
            [C(axis as u64), C(chunk as u64), addr]
        })
        .collect();
    let h = w[2].clone();
    let a = w[3].clone();
    match kind {
        Kind::Word => {
            let row = b.add32(&h, &C(6));
            keys.extend([[C(4), C(6), h], [C(5), row, a], [C(6), C(0), C(0)]]);
        }
        Kind::Bit => keys.extend([[C(5), C(0), C(6)], [C(4), C(6), h.clone()], [C(7), h, a]]),
        Kind::Keccak => keys.extend([[C(4), C(0), h.clone()], [C(5), h, a]]),
    }
    for &query in kind.queries() {
        let reads = b.advice(3 * keys.len());
        let mut product = Expr::lit(ONE);
        for (key, read) in keys.iter().zip(reads.chunks_exact(3)) {
            let prev = b.slice(&read[0], 0, 32);
            let next = b.slice(&read[0], 32, 32);
            b.check_sum(&prev, &C(1), &next);
            let cell = |time| {
                port(
                    CELL,
                    &[&w[..1], &[C(query as u64)], key, &[time], &read[1..]],
                )
            };
            b.right.push(cell(prev));
            b.left.push(cell(next));
            product = b.mul(product, Expr::pair(&read[1..]));
        }
        let slot = &mut sums[2 * query..2 * query + 2];
        slot.clone_from_slice(&b.field(Expr::pair(slot).add(&product)));
    }
    sums[6 + view] = C(1);
    let next = b.increment(&w[1]);
    b.left.push(port(CURSOR, &[&[w[0].clone(), next], &sums]));
    b.finish(None, sums)
}
