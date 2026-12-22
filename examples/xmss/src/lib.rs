//! Single-layer XMSS application. The verifier receives only public claims
//! and the component counts. The signature stays in the execution state.
use lean_xmss::{
    LeanXmssSignature,
    internals::{sig_chain_values, sig_path, sig_randomizer},
};
use program::{Target, signature::Signature};
use rcs::{Statement, Verifier, dsl::build::Program, verifier::Profile};

pub mod fixture;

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

pub fn verifier(profile: Profile) -> rcs::Result<Verifier> {
    let built = Target::build();
    built
        .install_extraction(&affine_kernels::extract().expect("affine extraction"))
        .expect("generated kernels match program");
    Verifier::new(built.lower_sparse(profile)?)
}

pub fn witness(inputs: &[Input], threads: usize) -> wg2::Witness {
    let groups = parallel::map_collect(inputs.len(), |i| {
        let (claim, sig) = &inputs[i];
        let mut signature = Signature {
            index: sig.leaf_index(),
            randomizer: u128::from_le_bytes(*sig_randomizer(sig)),
            chains: sig_chain_values(sig).map(u128::from_le_bytes),
            path: sig_path(sig).map(u128::from_le_bytes),
        };
        wg1::wg1(&mut signature, &claim.words()).0
    });
    let records: Vec<_> = groups.into_iter().flatten().collect();
    wg2::write(wg2::allocate(
        &records,
        threads,
        &wg2::BalancedStaticScheduler,
    ))
}

pub fn statement(claims: impl IntoIterator<Item = Claim>, counts: Vec<u32>) -> Statement {
    Statement {
        counts,
        left: claims
            .into_iter()
            .map(|claim| program::public_tuple(claim.words()))
            .collect(),
        right: vec![],
        log_inv_rate: 1,
    }
}

pub fn images(w: &wg2::Witness) -> rcs::verifier::Wg2<'_> {
    rcs::verifier::Wg2 {
        components: &w.components,
        images: &w.images,
        tuple_bits: &wg2::TUPLE_BITS,
    }
}
