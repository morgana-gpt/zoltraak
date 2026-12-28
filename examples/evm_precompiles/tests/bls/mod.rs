use super::*;
use ark_bls12_381::{Fq, Fr, G1Affine, G1Projective, G2Affine, G2Projective};
use ark_ec::{CurveGroup, PrimeGroup};
use ark_ff::{BigInteger, PrimeField};

fn fq(x: Fq) -> Vec<u8> {
    let mut bytes = vec![0; 16];
    bytes.extend(x.into_bigint().to_bytes_be());
    bytes
}

fn g1(q: G1Affine) -> Vec<u8> {
    if q.infinity {
        return vec![0; 128];
    }
    [fq(q.x), fq(q.y)].concat()
}
fn g2(q: G2Affine) -> Vec<u8> {
    if q.infinity {
        return vec![0; 256];
    }
    [fq(q.x.c0), fq(q.x.c1), fq(q.y.c0), fq(q.y.c1)].concat()
}

fn point(second: bool, scalar: Fr) -> Vec<u8> {
    if second {
        g2((G2Projective::generator() * scalar).into_affine())
    } else {
        g1((G1Projective::generator() * scalar).into_affine())
    }
}

#[test]
fn additions_follow_arkworks_and_enforce_canonical_coordinates() {
    checks::generated(|| {
        let p = checks::build();
        for (second, which, gas) in [
            (false, Precompile::BlsG1Add, 375),
            (true, Precompile::BlsG2Add, 600),
        ] {
            let one = Fr::from(1);
            for (a, b) in [
                (Fr::from(0), one),
                (one, -one),
                (one, one),
                (Fr::from(2), one),
            ] {
                let input = [point(second, a), point(second, b)].concat();
                let expected = point(second, a + b);
                execute(&p, which, &input, gas + 2, 256, Some((2, &expected)));
            }
            let mut input = [point(second, one), point(second, one)].concat();
            execute(&p, which, &input, gas - 1, 256, None);
            execute(&p, which, &input[1..], gas, 256, None);
            input[0] = 1;
            execute(&p, which, &input, gas, 256, None);
            input[0] = 0;
            *input.last_mut().unwrap() ^= 1;
            execute(&p, which, &input, gas, 256, None);
            let last = input.len() - 48;
            input.fill(0);
            input[last..].copy_from_slice(&Fq::MODULUS.to_bytes_be());
            execute(&p, which, &input, gas, 256, None);
        }
    });
}

#[test]
fn only_msm_requires_a_subgroup_point_even_for_zero_scalars() {
    checks::generated(|| {
        let p = checks::build();
        let q = G1Affine::new_unchecked(Fq::from(0), Fq::from(2));
        assert!(q.is_on_curve());
        assert!(!q.is_in_correct_subgroup_assuming_on_curve());
        let input = [g1(q), vec![0; 128]].concat();
        execute(
            &p,
            Precompile::BlsG1Add,
            &input,
            375,
            128,
            Some((0, &g1(q))),
        );
        execute(&p, Precompile::BlsG1Msm, &input[..160], 12_000, 128, None);
    });
}

#[test]
fn msm_discounted_batches_validate_points_and_use_full_scalars() {
    checks::generated(|| {
        let p = checks::build();
        for (second, which, fee, two) in [
            (false, Precompile::BlsG1Msm, 12_000, 22_776),
            (true, Precompile::BlsG2Msm, 22_500, 45_000),
        ] {
            let generator = point(second, Fr::from(1));
            let size = generator.len();
            let scalar = if second {
                let mut k = [0; 32];
                k[31] = 3;
                k
            } else {
                [0xff; 32]
            };
            let expected = point(second, Fr::from_be_bytes_mod_order(&scalar));
            let input = [&generator[..], &scalar].concat();
            execute(&p, which, &[], fee, 256, None);
            execute(&p, which, &input[1..], fee, 256, None);
            execute(&p, which, &input, fee - 1, 256, None);
            let mut bad = input.clone();
            bad[0] = 1;
            execute(&p, which, &bad, fee, 256, None);
            let mut batch = vec![0; size + 32];
            batch.extend_from_slice(&input);
            execute(&p, which, &batch, two - 1, 256, None);
            execute(&p, which, &batch, two + 7, 256, Some((7, &expected)));
        }
        let triple = vec![0; 3 * 160];
        let fee = 3 * 12 * 848;
        execute(
            &p,
            Precompile::BlsG1Msm,
            &triple,
            fee,
            128,
            Some((0, &[0; 128])),
        );
    });
}

#[cfg(feature = "proof")]
#[test]
fn addition_proofs_bind_both_groups() {
    checks::generated(|| {
        let p = checks::build();
        for (second, which, fee) in [
            (false, Precompile::BlsG1Add, 375),
            (true, Precompile::BlsG2Add, 600),
        ] {
            let input = point(second, Fr::from(1)).repeat(2);
            let expected = point(second, Fr::from(2));
            let (w, st) = execute(&p, which, &input, fee, 256, Some((0, &expected)));
            prove(&p, w, st);
        }
    });
}

fn map_reference(real: Fq, imaginary: Option<Fq>) -> (Precompile, Vec<u8>, u64, Vec<u8>) {
    use ark_bls12_381::{Fq2, g1, g2};
    use ark_ec::{
        AffineRepr,
        hashing::{curve_maps::wb::WBMap, map_to_curve_hasher::MapToCurve},
    };
    if let Some(im) = imaginary {
        let q = WBMap::<g2::Config>::map_to_curve(Fq2::new(real, im))
            .unwrap()
            .clear_cofactor();
        (
            Precompile::BlsMapFp2ToG2,
            [fq(real), fq(im)].concat(),
            23800,
            self::g2(q),
        )
    } else {
        let q = WBMap::<g1::Config>::map_to_curve(real)
            .unwrap()
            .clear_cofactor();
        (Precompile::BlsMapFpToG1, fq(real), 5500, self::g1(q))
    }
}

#[test]
fn maps_match_arkworks_at_zero_and_with_both_signs() {
    checks::generated(|| {
        let p = checks::build();
        for (x, y) in [
            (0u64, None),
            (1, None),
            (2, None),
            (0, Some(0u64)),
            (0, Some(1)),
            (3, Some(5)),
        ] {
            let (which, input, fee, out) = map_reference(Fq::from(x), y.map(Fq::from));
            execute(&p, which, &input, fee - 1, 256, None);
            execute(&p, which, &input[1..], fee, 256, None);
            let mut bad = input.clone();
            let start = bad.len() - 48;
            bad[start..].copy_from_slice(&Fq::MODULUS.to_bytes_be());
            execute(&p, which, &bad, fee, 256, None);
            execute(&p, which, &input, fee + 3, 256, Some((3, &out)));
        }
    });
}
