//! Exercise the real custom calls and their compact boundary frames.
use rcs::dsl::build::{
    BuiltProgram, Program,
    custom::{keccak, mul256},
};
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

fn program() -> BuiltProgram {
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    p
}

fn run<const N: usize>(
    p: &BuiltProgram,
    id: usize,
    inputs: &[U256],
    expected: &[U256],
    products: usize,
) -> (writer::Witness, Vec<u64>) {
    let mut tuple = inputs
        .iter()
        .flat_map(|x| x.into_limbs())
        .collect::<Vec<_>>();
    let (records, out) = witness::wg1_at::<N>(&mut (), id, &tuple);
    assert!(
        out.into_iter()
            .eq(expected.iter().flat_map(|x| x.into_limbs()))
    );
    tuple.extend(out);
    let w = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ));
    let m = witness::component_index(witness::id!(mul256));
    let range = &w.components[m];
    assert_eq!(range.count, products);
    let caller = witness::component_index(id);
    let c = &w.components[caller];
    assert!(
        p.components[caller].satisfies(&w.images.witness[c.base.witness..][..c.stride.witness])
    );
    for i in 0..products {
        let pos = range.base.witness + i * range.stride.witness;
        let frame = &w.images.witness[pos..][..16];
        let a = U512::from_limbs_slice(&frame[..4]);
        let b = U512::from_limbs_slice(&frame[4..8]);
        assert_eq!(&frame[8..], (a * b).as_limbs());
    }
    (w, tuple)
}

fn reductions(p: &BuiltProgram, x: U256, y: U256, d: U256) -> (writer::Witness, Vec<u64>) {
    let abs = |x: U256| if x.bit(255) { x.wrapping_neg() } else { x };
    let (mut sq, mut sr) = abs(x).div_rem(abs(y));
    if x.bit(255) != y.bit(255) {
        sq = sq.wrapping_neg();
    }
    if x.bit(255) {
        sr = sr.wrapping_neg();
    }
    let expected = [x / y, x % y, sq, sr, x.add_mod(y, d), x.mul_mod(y, d)];
    run::<24>(
        p,
        witness::id!(program::reductions),
        &[x, y, d],
        &expected,
        7,
    )
}

#[test]
fn signed_and_unsigned_reductions() {
    let p = program();
    let min = U256::ONE << 255_usize;
    let max = U256::MAX;
    let one = U256::ONE;
    let two = U256::from(2);
    for x in [
        U256::ZERO,
        one,
        U256::from(7),
        min - one,
        min,
        max - two,
        max,
    ] {
        for y in [one, two, min, max - two, max] {
            let high = (U512::from(x) * U512::from(y)) >> 256_usize;
            for d in [two, min - one, min, max] {
                reductions(&p, x, y, d);
                if high < U512::from(d) {
                    run::<4>(
                        &p,
                        witness::id!(program::short_product),
                        &[x, y, d],
                        &[x.mul_mod(y, d)],
                        2,
                    );
                }
            }
        }
    }
}

#[cfg(feature = "proof")]
fn prove(built: &BuiltProgram, (w, tuple): (writer::Witness, Vec<u64>)) {
    use rcs::{
        Statement, Verifier,
        verifier::{Profile, Wg2, pack_wg2},
    };
    let mut st = Statement {
        counts: w.components.iter().map(|r| r.count as u32).collect(),
        left: vec![tuple],
        right: vec![],
        log_inv_rate: 1,
    };
    let key = Verifier::vspark(built, Profile::default()).unwrap();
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
    for i in (0..st.left[0].len()).step_by(4) {
        st.left[0][i] ^= 1;
        assert!(key.verify(&st, &h, &proof).is_err());
        st.left[0][i] ^= 1;
    }
}

#[test]
#[cfg(feature = "proof")]
fn mixed_generated_witness_verifies_and_binds_the_product() {
    let p = program();
    prove(&p, generate(U256::MAX, U256::MAX - U256::from(2)));
}

#[test]
fn exp_forward_loop_uses_one_ticket_and_only_the_needed_products() {
    let p = program();
    let step = witness::component_index(witness::id!(program::power));
    let exit = witness::component_index(witness::id!(program::power_done));
    let entry = witness::component_index(witness::id!(program::power_entry));
    let base = U256::MAX - U256::from(8);
    for (x, exponent) in [
        (U256::ZERO, U256::ZERO),
        (base, U256::ZERO),
        (base, U256::ONE),
        (base, U256::from(2)),
        (base, U256::from(3)),
        (base, U256::ONE << 255_usize),
        (base, U256::from_limbs([0x21, 0, 1 << 60, 0xa501])),
        (base, U256::MAX),
    ] {
        let count = exponent.bit_len().saturating_sub(1) + exponent.count_ones().saturating_sub(1);
        let batch = run::<4>(
            &p,
            witness::id!(program::powers),
            &[x, exponent],
            &[x.wrapping_pow(exponent)],
            count,
        );
        let w = &batch.0;
        for (id, expected) in [(entry, 1), (step, count), (exit, 1)] {
            let c = &p.components[id];
            let frames = &w.components[id];
            assert_eq!(frames.count, expected);
            for i in 0..expected {
                let start = frames.base.witness + i * frames.stride.witness;
                let row = &w.images.witness[start..][..frames.stride.witness];
                assert!(c.satisfies(row));
                if id == entry {
                    continue;
                }
                let inputs = &c.permutation[1].tuples[0];
                let ticket = c.evaluate(inputs.last().unwrap().expression, row);
                assert_eq!(ticket, [(7 << 40) | 20]);
                if id == exit {
                    let reply = &c.permutation[0].tuples[0];
                    assert_eq!(c.evaluate(reply[1].expression, row), ticket);
                    assert_eq!(c.evaluate(reply[2].expression, row), [20]);
                    assert_eq!(c.evaluate(reply[3].expression, row), &batch.1[8..]);
                }
            }
        }
        // The public tuple contains base, exponent and result. prove() also
        // flips a bit in each of these words and requires rejection.
        #[cfg(feature = "proof")]
        prove(&p, batch);
    }
}

#[test]
#[cfg(feature = "proof")]
fn full_and_short_reductions_bind_all_inputs_and_results() {
    let p = program();
    let x = U256::MAX;
    let y = x - U256::from(2);
    prove(&p, reductions(&p, x, y, U256::from(3)));
    prove(
        &p,
        run::<4>(
            &p,
            witness::id!(program::short_product),
            &[x, y, x],
            &[U256::ZERO],
            2,
        ),
    );
}
