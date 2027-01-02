//! Boundary shared by the source program, DSL and proof system.
//!
//! A custom component receives one call tuple. The caller supplies the input
//! and expected output. The backend owns the relation and any private state.
use crate::description::{Component, Relation, WordSource};

/// Fixed relations supported by the protocol. Discriminants are part of the
/// key identity. Zero is reserved for ordinary DSL components.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CustomComponent {
    /// `Keccak-f[1600]` with a private midpoint in the commitment.
    Keccak = 1,
    /// Two 256-bit integers and their full 512-bit product, checked by BitZ.
    Mul256 = 2,
}

impl CustomComponent {
    /// Each port has one input and one output of this width.
    pub const fn port_bits(self) -> usize {
        match self {
            Self::Keccak => 1600,
            Self::Mul256 => 512,
        }
    }

    /// Number of 64-bit words passed from WG2 to the prover.
    pub const fn frame_words(self) -> usize {
        2 * (self.port_bits() / 64)
    }

    /// The call tag and dense component index precede the two endpoints.
    pub const fn tuple_words(self) -> usize {
        2 + self.frame_words()
    }

    // The call always carries input first. A Keccak frame stores output
    // first. Swapping the halves is its own inverse.
    pub(crate) fn frame_order<T>(self, input: T, output: T) -> [T; 2] {
        match self {
            Self::Keccak => [output, input],
            Self::Mul256 => [input, output],
        }
    }

    /// Borrow (input, output) from an exact WG2 boundary frame.
    pub fn split_frame(self, frame: &[u64]) -> Option<(&[u64], &[u64])> {
        if frame.len() != self.frame_words() {
            return None;
        }
        let (first, second) = frame.split_at(frame.len() / 2);
        let [input, output] = self.frame_order(first, second);
        Some((input, output))
    }

    /// Build the ordinary RCS description of this fixed call port.
    pub fn callable(self, id: usize) -> Component {
        let words = self.frame_words() as u32;
        let indices = self.frame_order(0..words / 2, words / 2..words);
        let port = [WordSource::Constant(0), WordSource::Constant(id as u64)]
            .into_iter()
            .chain(indices.into_iter().flatten().map(WordSource::Witness))
            .collect();
        Component {
            witness_words: words,
            relation: match self {
                Self::Keccak => Relation::Keccak,
                Self::Mul256 => Relation::Mul256,
            },
            left: vec![],
            right: vec![port],
        }
    }
}
