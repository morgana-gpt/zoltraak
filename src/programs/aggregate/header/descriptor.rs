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

circuit_part!("descriptor");
