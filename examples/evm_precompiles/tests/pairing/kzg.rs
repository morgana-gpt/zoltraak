use super::*;
use ark_bls12_381::{Fq, Fr};
use ark_ff::Field;
use sha2::{Digest, Sha256};

// First two G1 monomials from the Ethereum trusted setup.
fn setup(which: usize) -> [u8; 48] {
    let hex = [
        "97f1d3a73197d7942695638c4fa9ac0fc3688c4f9774b905a14e3a3f171bac586c55e83ff97a1aeffb3af00adb22c6bb",
        "ad3eb50121139aa34db1d545093ac9374ab7bca2c0f3bf28e27c8dcd8fc7cb42d25926fc0c97b336e9f0fb35e5a04c81",
    ][which];
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..][..2], 16).unwrap())
}

fn infinity() -> [u8; 48] {
    let mut point = [0; 48];
    point[0] = 0xc0;
    point
}

fn opening(commitment: [u8; 48], z: Fr, y: Fr, proof: [u8; 48]) -> Vec<u8> {
    let mut bytes = Sha256::digest(commitment).to_vec();
    bytes[0] = 1;
    for value in [z, y] {
        bytes.extend(value.into_bigint().to_bytes_be());
    }
    bytes.extend(commitment);
    bytes.extend(proof);
    bytes
}

fn answer() -> Vec<u8> {
    let mut out = vec![0; 32];
    out[30] = 0x10;
    out.extend(Fr::MODULUS.to_bytes_be());
    out
}

#[test]
fn versioned_hash_gas_encoding_and_scalar_bounds() {
    checks::generated(|| {
        let p = checks::build();
        let which = Precompile::PointEvaluation;
        let zero = Fr::from(0);
        let z = Fr::from(17);
        let empty = infinity();
        let input = opening(empty, z, zero, empty);
        execute(&p, which, &input, 50001, 64, Some((1, &answer())));
        execute(&p, which, &input[1..], 50000, 64, None);
        execute(&p, which, &input, 49999, 64, None);
        for idx in [0, 31, 96, 191] {
            let mut bad = input.clone();
            bad[idx] ^= 1;
            execute(&p, which, &bad, 50000, 64, None);
        }
        for offset in [32, 64] {
            let mut bad = input.clone();
            bad[offset..offset + 32].copy_from_slice(&Fr::MODULUS.to_bytes_be());
            execute(&p, which, &bad, 50000, 64, None);
        }
        let mut outside: [u8; 48] = Fq::MODULUS.to_bytes_be().try_into().unwrap();
        outside[0] |= 0x80;
        let mut sign = empty;
        sign[0] |= 0x20;
        let mut trailing = empty;
        trailing[47] = 1;
        let mut torsion = [0; 48];
        torsion[0] = 0x80;
        let mut nonsquare = torsion;
        nonsquare[47] = (1u8..)
            .find(|x| (Fq::from(*x).pow([3]) + Fq::from(4)).sqrt().is_none())
            .unwrap();
        for point in [outside, sign, trailing, torsion, nonsquare, [0; 48]] {
            let input = opening(point, z, zero, empty);
            execute(&p, which, &input, 50000, 64, None);
        }
    });
}

#[test]
fn constant_and_linear_openings_use_both_signs_and_the_trusted_setup() {
    checks::generated(|| {
        let p = checks::build();
        let which = Precompile::PointEvaluation;
        let z = Fr::from(7);
        let mut negative = setup(0);
        negative[0] ^= 0x20;
        let constant = opening(negative, z, -Fr::from(1), infinity());
        execute(&p, which, &constant, 50000, 64, Some((0, &answer())));
        // f(X) = X, so C = sG1, y = z and the quotient is one.
        let input = opening(setup(1), z, z, setup(0));
        execute(&p, which, &input, 50000, 64, Some((0, &answer())));
        let wrong = opening(setup(1), z, z + Fr::from(1), setup(0));
        execute(&p, which, &wrong, 50000, 64, None);
    });
}

#[cfg(feature = "proof")]
#[test]
fn zero_polynomial_proof_binds_the_output() {
    checks::generated(|| {
        let p = checks::build();
        let input = opening(infinity(), Fr::from(9), Fr::from(0), infinity());
        let (w, st) = execute(
            &p,
            Precompile::PointEvaluation,
            &input,
            50000,
            64,
            Some((0, &answer())),
        );
        prove(&p, w, st);
    });
}
