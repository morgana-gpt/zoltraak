//! Exercise the real custom calls and their compact boundary frames.
use rcs::dsl::build::custom::{keccak, mul256};
use ruint::aliases::{U256, U512};

fn generate(x: U256, y: U256) -> (writer::Witness, Vec<u64>) {
    let args = [x.into_limbs(), y.into_limbs()];
    let expected = U512::from(x) * U512::from(y);
    let (records, out) =
        witness::wg1_at::<8>(&mut (), witness::id!(program::mixed), args.as_flattened());
    assert_eq!(out, expected.into_limbs());
    let result = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ));
    let mut tuple = args.as_flattened().to_vec();
    tuple.extend(out);
    let m = witness::component_index(witness::id!(mul256));
    let k = witness::component_index(witness::id!(keccak));
    let range = &result.components[m];
    assert_eq!((range.count, range.stride.witness), (1, 16));
    assert_eq!(&result.images.witness[range.base.witness..][..16], tuple);
    let caller = witness::component_index(witness::id!(program::mixed));
    let sent = result.permutation_instance(caller, 0, 0);
    assert_eq!(&sent[..2], &[0, m as u64]);
    assert_eq!(&sent[2..18], tuple);
    assert_eq!(&sent[18..20], &[0, k as u64]);
    assert_eq!(&sent[20..24], &out[4..]);
    (result, tuple)
}

#[test]
fn both_halves_and_dense_port_ids() {
    let alternating = U256::from_limbs([0, u64::MAX, 0, u64::MAX]);
    for x in [U256::ZERO, U256::ONE, U256::MAX, alternating, !alternating] {
        for y in [U256::MAX, alternating, !alternating] {
            generate(x, y);
        }
    }
}

#[test]
#[cfg(feature = "proof")]
fn mixed_generated_witness_verifies_and_binds_the_product() {
    use rcs::{
        Statement, Verifier,
        dsl::build::Program,
        verifier::{Profile, Wg2, pack_wg2},
    };
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let (w, tuple) = generate(U256::MAX, U256::MAX - U256::from(2));
    let mut st = Statement {
        counts: w.components.iter().map(|r| r.count as u32).collect(),
        left: vec![tuple],
        right: vec![],
        log_inv_rate: 1,
    };
    let key = Verifier::vspark(&built, Profile::default()).unwrap();
    let m = witness::component_index(witness::id!(mul256));
    let size = &key.program_stats().unwrap().components[m];
    assert_eq!((size.witness_bits, size.io_bits), (1024, 18 * 64));
    let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
    let proof = key
        .prove_wg2(
            &st,
            &h,
            words.clone(),
            Wg2 {
                components: &w.components,
                images: &w.images,
                tuple_bits: &writer::TUPLE_BITS,
            },
        )
        .unwrap();
    key.verify(&st, &h, &proof).unwrap();
    assert_eq!(proof, key.prove(&st, &h, &words).unwrap());
    let naive = Verifier::naive(built.lower_sparse(Profile::default()).unwrap()).unwrap();
    let ordinary = naive.prove(&st, &h, &words).unwrap();
    naive.verify(&st, &h, &ordinary).unwrap();
    for i in [0, 4, 8, 12] {
        st.left[0][i] ^= 1;
        assert!(key.verify(&st, &h, &proof).is_err());
        st.left[0][i] ^= 1;
    }
}
