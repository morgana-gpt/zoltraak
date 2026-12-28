use super::*;
mod kzg;
use ark_ec::{AffineRepr, CurveGroup, PrimeGroup};
use ark_ff::{BigInteger, PrimeField};

fn yes() -> [u8; 32] {
    let mut out = [0; 32];
    out[31] = 1;
    out
}

fn bn_tuple(a: i32, b: i32) -> Vec<u8> {
    use ark_bn254::{Fr, G1Projective, G2Projective};
    let p = (G1Projective::generator() * Fr::from(a)).into_affine();
    let q = (G2Projective::generator() * Fr::from(b)).into_affine();
    [p.x, p.y, q.x.c1, q.x.c0, q.y.c1, q.y.c0]
        .into_iter()
        .flat_map(|v| v.into_bigint().to_bytes_be())
        .collect()
}

fn bls_tuple(a: i32, b: i32) -> Vec<u8> {
    use ark_bls12_381::{Fr, G1Projective, G2Projective};
    let p = (G1Projective::generator() * Fr::from(a)).into_affine();
    let q = (G2Projective::generator() * Fr::from(b)).into_affine();
    [p.x, p.y, q.x.c0, q.x.c1, q.y.c0, q.y.c1]
        .into_iter()
        .flat_map(|v| [0; 16].into_iter().chain(v.into_bigint().to_bytes_be()))
        .collect()
}

#[test]
fn empty_product_neutral_pairs_bad_lengths_and_gas() {
    checks::generated(|| {
        let p = checks::build();
        let bn = Precompile::Bn254Pairing;
        let bls = Precompile::BlsPairing;
        execute(&p, bn, &[], 45000, 32, Some((0, &yes())));
        execute(&p, bn, &[], 44999, 32, None);
        execute(&p, bls, &[], 37700, 32, None);
        for (which, n, fee) in [(bn, 192, 79000), (bls, 384, 70300)] {
            let mut input = vec![0; n];
            execute(&p, which, &input, fee + 1, 32, Some((1, &yes())));
            execute(&p, which, &input, fee - 1, 32, None);
            execute(&p, which, &input[1..], fee, 32, None);
            input[n - 1] = 1;
            execute(&p, which, &input, fee, 32, None);
            input[n - 1] = 0;
            input[0] = 0xff;
            execute(&p, which, &input, fee, 32, None);
        }
    });
}

#[test]
fn neutral_partner_does_not_exempt_subgroup_checks() {
    checks::generated(|| {
        use ark_bn254::{Fq2, G2Affine};
        let p = checks::build();
        let q = (1u64..)
            .find_map(|x| {
                G2Affine::get_point_from_x_unchecked(Fq2::from(x), false)
                    .filter(|q| !q.is_zero() && !q.is_in_correct_subgroup_assuming_on_curve())
            })
            .unwrap();
        let mut input = vec![0; 64];
        for v in [q.x.c1, q.x.c0, q.y.c1, q.y.c0] {
            input.extend(v.into_bigint().to_bytes_be());
        }
        execute(&p, Precompile::Bn254Pairing, &input, 79000, 32, None);
        // (0,2) lies on E(Fp) but has order three.
        let mut input = [0; 384];
        input[127] = 2;
        execute(&p, Precompile::BlsPairing, &input, 70300, 32, None);
    });
}

#[test]
fn bn_product_distinguishes_false_from_a_bilinear_identity() {
    checks::generated(|| {
        let p = checks::build();
        let bn = Precompile::Bn254Pairing;
        let pair = bn_tuple(2, 3);
        execute(&p, bn, &pair, 79001, 32, Some((1, &[0; 32])));
        let pairs = [pair, bn_tuple(-1, 6)].concat();
        execute(&p, bn, &pairs, 113000, 32, Some((0, &yes())));
    });
}

#[test]
fn bls_product_distinguishes_false_from_a_bilinear_identity() {
    checks::generated(|| {
        let p = checks::build();
        let bls = Precompile::BlsPairing;
        let pair = bls_tuple(2, 3);
        execute(&p, bls, &pair, 70301, 32, Some((1, &[0; 32])));
        let pairs = [pair, bls_tuple(-1, 6)].concat();
        execute(&p, bls, &pairs, 102900, 32, Some((0, &yes())));
    });
}

#[cfg(feature = "proof")]
#[test]
fn neutral_pair_binds_its_return_word() {
    checks::generated(|| {
        let p = checks::build();
        let (w, st) = execute(
            &p,
            Precompile::BlsPairing,
            &[0; 384],
            70300,
            32,
            Some((0, &yes())),
        );
        prove(&p, w, st);
    });
}
