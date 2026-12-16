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

/// Deterministic CPU witness recipe. The distinguished relation and committed
/// BitZ proof, rather than this recipe, authenticate the full integer product.
pub fn frame(arguments: [u64; 8]) -> [u64; 16] {
    let mut frame = [0u64; 16];
    frame[..8].copy_from_slice(&arguments);
    for first in 0..4 {
        let mut carry = 0u128;
        for second in 0..4 {
            // This sum is at most2^128-1, so no host carry is discarded.
            let value = u128::from(arguments[first]) * u128::from(arguments[4 + second])
                + u128::from(frame[8 + first + second])
                + carry;
            frame[8 + first + second] = value as u64;
            carry = value >> 64;
        }
        frame[12 + first] = carry as u64;
    }
    frame
}

/// Ordinary8→8 call: a4,b4→c4,d4. The complete16-word frame has the
/// canonical public Mul256 layout, with no Boolean multiplication rows.
pub fn definition() -> crate::dsl::typed::NativeDefinition {
    crate::dsl::typed::NativeDefinition::from_relation(
        Relation::Mul256,
        0..8,
        8..16,
        crate::native_witness!(crate::programs::mul256::frame),
    )
}
