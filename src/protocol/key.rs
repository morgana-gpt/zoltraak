//! Keccak-256 over little-endian words, with a separate domain for each
//! matrix encoding. The outer digest is shared by execution and folding.
use super::ProgramMatrix;
use crate::Digest;

pub(super) struct KeyHash(keccak256::Hasher);

impl KeyHash {
    pub(super) fn new(domain: &[u8; 8]) -> Self {
        let mut h = keccak256::Hasher::new();
        h.update(domain);
        Self(h)
    }

    pub(super) fn words(&mut self, words: &[u64]) {
        for word in words {
            self.0.update(&word.to_le_bytes());
        }
    }

    pub(super) fn finish(self) -> Digest {
        Digest(self.0.finalize())
    }
}

pub(super) fn identity(matrix: &dyn ProgramMatrix) -> Digest {
    let p = matrix.program();
    let profile = p.profile;
    let mut hash = KeyHash::new(b"RCSkey01");
    hash.words(&[
        profile.x_max.into(),
        profile.y_max.into(),
        profile.z_max.into(),
        profile.chunk_bits.into(),
        profile.boolean as u64,
        p.input_bits.into(),
        p.output_bits.into(),
        p.tuple_words.into(),
        p.components.len() as u64,
    ]);
    for c in &p.components {
        hash.words(&[
            u64::from(c.keccak) | (u64::from(c.mul256) << 1),
            c.slots[0].into(),
            c.slots[1].into(),
        ]);
    }
    hash.words(&matrix.matrix_digest().words());
    hash.finish()
}
