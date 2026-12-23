use super::super::{field::Definition, fold::Layout, shape::ADMISSIBLE};
use super::{
    CELL, CURSOR,
    address::{self, INDEX_BITS, PER_WORD},
};

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Word,
    Bit,
    Keccak,
}
impl Kind {
    fn queries(self) -> &'static [usize] {
        match self {
            Self::Word => &[0],
            Self::Bit => &[0],
            Self::Keccak => &[0, 1, 2],
        }
    }
    #[cfg(feature = "prover")]
    pub(super) fn id(self) -> usize {
        match self {
            Self::Word => super::WORD_TILE,
            Self::Bit => super::BIT_TILE,
            Self::Keccak => super::KECCAK_TILE,
        }
    }
}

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

#[cfg(feature = "prover")]
pub(super) fn witness(
    l: Layout,
    kind: Kind,
    packed: &[u64],
    h: u8,
    a: u8,
    cells: &mut super::lookup::Tables<'_>,
) -> crate::Result<Vec<u64>> {
    let mut advice =
        Vec::with_capacity(3 * kind.queries().len() * (address::chunks(l).count() + 2));
    let (h, a) = (usize::from(h), usize::from(a));
    for &q in kind.queries() {
        let chunks = address::chunks(l).enumerate().map(|(i, (axis, j))| {
            let addr =
                packed[i / PER_WORD] >> (INDEX_BITS * (i % PER_WORD)) & ((1 << INDEX_BITS) - 1);
            [q, axis, j, addr as usize]
        });
        let prefixes: &[_] = match kind {
            Kind::Word => &[[q, 4, 6, h], [q, 5, h + 6, a], [q, 6, 0, 0]],
            Kind::Bit => &[[q, 5, 0, 6], [q, 4, 6, h], [q, 7, h, a]],
            Kind::Keccak => &[[q, 4, 0, h], [q, 5, h, a]],
        };
        for key in chunks.chain(prefixes.iter().copied()) {
            advice.extend(cells.read(key)?);
        }
    }
    Ok(advice)
}
