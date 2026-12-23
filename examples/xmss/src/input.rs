use lean_xmss::{
    LeanXmssSignature,
    internals::{sig_chain_values, sig_path, sig_randomizer},
};
use program::signature::Signature;
#[derive(Clone)]
pub struct Claim {
    pub public_key: [u8; 32],
    pub message: [u8; 32],
}
impl Claim {
    pub fn words(&self) -> [u64; 8] {
        let parts = [&self.public_key, &self.message];
        std::array::from_fn(|i| u64::from_le_bytes(parts[i / 4].as_chunks::<8>().0[i % 4]))
    }
}

pub type Input = (Claim, LeanXmssSignature);

pub(crate) fn signature(sig: &LeanXmssSignature) -> Signature {
    Signature {
        index: sig.leaf_index(),
        randomizer: u128::from_le_bytes(*sig_randomizer(sig)),
        chains: sig_chain_values(sig).map(u128::from_le_bytes),
        path: sig_path(sig).map(u128::from_le_bytes),
    }
}
