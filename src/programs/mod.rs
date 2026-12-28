#[cfg(feature = "recursion")]
pub mod aggregate;
pub mod keccak;
pub mod mul256;
pub mod ranges;

#[cfg(feature = "xmss-root")]
pub mod xmss_root;

#[cfg(any(feature = "recursion", feature = "xmss-root"))]
mod node {
    use crate::{
        Digest, Proof, Statement,
        verifier::{Header, MatrixPair},
    };

    pub type Claim = [u64; 8];

    #[derive(Clone)]
    pub struct NodeProof {
        pub statement: Statement,
        pub header: Header,
        pub proof: Proof,
    }

    pub(super) fn public_input(id: Digest, n: u32, pair: &MatrixPair) -> Vec<u64> {
        [u64::from(n)]
            .into_iter()
            .chain(id.words())
            .chain(
                pair.tensor
                    .point
                    .iter()
                    .chain([&pair.tensor.value])
                    .chain(&pair.keccak_point)
                    .chain([&pair.keccak_value])
                    .flat_map(|x| [x.c0, x.c1]),
            )
            .collect()
    }
}
