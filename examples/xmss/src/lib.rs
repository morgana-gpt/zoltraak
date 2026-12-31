//! Single-layer XMSS application. The verifier receives only public claims
//! and the component counts. The signature stays in the execution state.
mod input;
use input::signature;
pub use input::{Claim, Input};
use program::Target;
use rcs::{Statement, Verifier, dsl::build::Program, verifier::Profile};

pub mod fixture;

const _: () = {
    use rcs::programs::ranges::{PERM, SHORT_HASH, XMSS_COMPONENTS, XMSS_ENTRY};
    assert!(wg1::COMPONENT_IDS.len() == XMSS_COMPONENTS);
    assert!(wg1::id!(program::verify) == XMSS_ENTRY as usize);
    assert!(wg1::id!(program::short_hash) == SHORT_HASH);
    assert!(wg1::id!(rcs::dsl::build::custom::keccak) == PERM);
};

pub fn verifier(profile: Profile) -> rcs::Result<Verifier> {
    let built = Target::build();
    built
        .install_extraction(&affine_kernels::extract().expect("affine extraction"))
        .expect("generated kernels match program");
    Verifier::vspark(&built, profile)
}

/// Benchmark key. Keep `verifier(profile)` available for direct tensor comparisons.
pub fn wg2_verifier() -> rcs::Result<Verifier> {
    #[cfg(feature = "generated-vspark")]
    {
        Ok(Verifier::load_vspark(prepared::VERIFIER, prepared::PROVER)?.0)
    }
    #[cfg(not(feature = "generated-vspark"))]
    {
        verifier(Profile::default())
    }
}

/// Reuse discovery storage and image buffers across independent proofs.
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
            let roots = width.min(inputs.len() - i * width);
            wg2::reserve_records(records, Target::allocation_hints(), roots);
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
fn path_passes_the_context_once_per_chunk() {
    let (claim, sig) = fixture::known_answer();
    let words = claim.words();
    let mut state = signature(&sig);
    let index = state.index;
    let (records, []) = wg1::wg1(&mut state, &words);
    let path = wg1::id!(program::path);
    let last = wg1::id!(program::check_root);
    let chunks = records
        .iter()
        .filter(|r| r.component == path || r.component == last)
        .collect::<Vec<_>>();
    assert_eq!(chunks.len() * program::PATH_CHUNK, 32);
    for (i, record) in chunks.iter().enumerate() {
        let height = i * program::PATH_CHUNK;
        assert_eq!(
            record.component,
            if i + 1 == chunks.len() { last } else { path }
        );
        let args = record.inputs();
        assert_eq!(&args[..2], &words[..2]); // public root
        assert_eq!(&args[4..6], &words[2..4]); // public parameter
        assert_eq!(args[6], u64::from(index >> height));
        assert_eq!(args[7], height as u64);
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
