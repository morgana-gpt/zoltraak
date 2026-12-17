//! A call carries two 256-bit integers followed by their full 512-bit
//! product. All three are represented by little-endian u64 limbs.
use crate::description::{Component, Relation, WordSource};

pub fn callable(id: usize) -> Component {
    let port = [WordSource::Constant(0), WordSource::Constant(id as u64)]
        .into_iter()
        .chain((0..16).map(WordSource::Witness))
        .collect();
    Component {
        subcircuits: vec![],
        witness_words: 16,
        relation: Relation::Mul256,
        left: vec![],
        right: vec![port],
    }
}

/// Deterministic CPU witness recipe. The distinguished relation and committed
/// BitZ proof, rather than this recipe, authenticate the full integer product.
pub use zoltraak_witness_runtime::mul256_frame as frame;

/// Ordinary8→8 call: a4,b4→c4,d4. The complete16-word frame has the
/// canonical public Mul256 layout, with no Boolean multiplication rows.
pub fn definition() -> crate::dsl::typed::NativeDefinition {
    crate::dsl::typed::NativeDefinition::from_relation(
        Relation::Mul256,
        0..8,
        8..16,
        crate::native_witness!(zoltraak_witness_runtime::mul256_frame),
    )
}
