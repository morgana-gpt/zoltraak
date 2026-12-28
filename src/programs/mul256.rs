//! A call carries two 256-bit integers followed by their full 512-bit
//! product. All three are represented by little-endian u64 limbs.
use crate::description::{Component, Relation, WordSource};

pub fn callable(id: usize) -> Component {
    let port = [WordSource::Constant(0), WordSource::Constant(id as u64)]
        .into_iter()
        .chain((0..16).map(WordSource::Witness))
        .collect();
    Component {
        witness_words: 16,
        relation: Relation::Mul256,
        left: vec![],
        right: vec![port],
    }
}
