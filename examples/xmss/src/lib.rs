//! Single-layer XMSS application. The verifier receives only public claims
//! and the component counts. The signature stays in the execution state.
mod input;
use input::signature;
pub use input::{Claim, Input};
use program::Target;
use rcs::{Statement, Verifier, dsl::build::Program, verifier::Profile};

pub mod fixture;

pub fn verifier(profile: Profile) -> rcs::Result<Verifier> {
    let built = Target::build();
    built
        .install_extraction(&affine_kernels::extract().expect("affine extraction"))
        .expect("generated kernels match program");
    Verifier::new(built.lower_sparse(profile)?)
}

/// Reuse discovery storage and the nine images across independent proofs.
#[derive(Default)]
pub struct WitnessGenerator {
    groups: Vec<wg2::Records>,
    output: Option<wg2::Witness>,
}

impl WitnessGenerator {
    /// `threads` sizes the work groups. The application configures the
    /// parallel worker pool once, before the first batch.
    pub fn generate(&mut self, inputs: &[Input], threads: usize) -> &wg2::Witness {
        assert!(threads > 0, "expected at least one worker");
        // A signature produces about 78 KB of records. Keep groups small
        // enough to distribute the two large hash components across workers.
        let width = inputs.len().div_ceil(threads).clamp(1, 8);
        self.groups
            .resize_with(inputs.len().div_ceil(width), Default::default);
        parallel::chunks_mut(&mut self.groups, 1, |i, group| {
            let records = &mut group[0];
            records.clear();
            for (claim, sig) in inputs[i * width..].iter().take(width) {
                wg1::wg1_into(&mut signature(sig), &claim.words(), records);
            }
        });
        let result = wg2::write_groups(&self.groups, self.output.take(), |jobs| {
            parallel::chunks_mut(jobs, 1, |_, job| job[0].run());
        });
        self.output.insert(result)
    }
}

/// Single proof with fresh storage.
pub fn witness(inputs: &[Input], threads: usize) -> wg2::Witness {
    let mut generator = WitnessGenerator::default();
    generator.generate(inputs, threads);
    generator.output.unwrap()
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

#[test]
fn grouped_output_matches_flat_records_across_batches() {
    parallel::set_num_threads(2);
    let mut generator = WitnessGenerator::default();
    let mut last = None;
    for (start, count) in [(1, 17), (18, 17), (35, 1), (36, 0), (36, 9)] {
        let inputs = fixture::batch_from(start, count);
        let flat: Vec<_> = inputs
            .iter()
            .flat_map(|(claim, sig)| wg1::wg1(&mut signature(sig), &claim.words()).0)
            .collect();
        let expected = wg2::write(wg2::allocate(&flat, 1, &wg2::BalancedStaticScheduler));
        let actual = generator.generate(&inputs, 2);
        assert_eq!(actual.components, expected.components);
        assert!(
            actual.images == expected.images,
            "batch starting at {start}"
        );
        if start == 18 {
            assert_eq!(last, Some(actual.images.witness.as_ptr()));
        }
        last = Some(actual.images.witness.as_ptr());
    }
}
