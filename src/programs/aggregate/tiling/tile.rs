use super::{
    CELL, CURSOR,
    address::{self, INDEX_BITS, PER_WORD},
};
use super::super::{field::Definition, fold::Layout, shape::ADMISSIBLE};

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

circuit_part!("tile");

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
