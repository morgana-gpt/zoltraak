use super::*;
use ruint::aliases::U256;

fn word(n: u64) -> [u8; 32] {
    U256::from(n).to_be_bytes()
}

fn point(scalar: U256) -> [u8; 64] {
    use ark_bn254::{Fr, G1Projective};
    use ark_ec::{CurveGroup, PrimeGroup};
    use ark_ff::{BigInteger, PrimeField};
    let s = Fr::from_be_bytes_mod_order(&scalar.to_be_bytes::<32>());
    let q = (G1Projective::generator() * s).into_affine();
    let mut out = [0; 64];
    if !q.infinity {
        out[..32].copy_from_slice(&q.x.into_bigint().to_bytes_be());
        out[32..].copy_from_slice(&q.y.into_bigint().to_bytes_be());
    }
    out
}

#[test]
fn bn254_addition_padding_opposites_and_range_checks() {
    checks::generated(|| {
        let p = checks::build();
        let g = point(U256::from(1));
        let double = point(U256::from(2));
        let sum = [g, g].concat();
        let m: U256 =
            "21888242871839275222246405745257275088696311157297823662689037894645226208583"
                .parse()
                .unwrap();
        let mut neg = g;
        neg[32..].copy_from_slice(&(m - U256::from(2)).to_be_bytes::<32>());
        let add = Precompile::Bn254Add;
        execute(&p, add, &[], 150, 64, Some((0, &[0; 64])));
        execute(&p, add, &g, 150, 64, Some((0, &g)));
        execute(&p, add, &[[0; 64], g].concat(), 150, 64, Some((0, &g)));
        execute(&p, add, &[g, neg].concat(), 150, 64, Some((0, &[0; 64])));
        execute(&p, add, &sum, 151, 64, Some((1, &double)));
        execute(
            &p,
            add,
            &[sum.as_slice(), &[17; 5]].concat(),
            150,
            27,
            Some((0, &double)),
        );
        execute(&p, add, &sum, 149, 64, None);
        for bad in [
            [word(1), word(1)],
            [m.to_be_bytes(), word(2)],
            [word(1), m.to_be_bytes()],
        ] {
            let bad = bad.concat();
            execute(&p, add, &bad, 151, 64, None);
            execute(&p, add, &[&g[..], &bad].concat(), 151, 64, None);
            execute(&p, Precompile::Bn254Mul, &bad, 6012, 64, None);
        }
    });
}

#[test]
fn bn254_multiplication_allows_full_width_scalars() {
    checks::generated(|| {
        let p = checks::build();
        let g = point(U256::from(1));
        let mul = Precompile::Bn254Mul;
        execute(&p, mul, &g, 6000, 64, Some((0, &[0; 64])));
        execute(&p, mul, &g, 5999, 64, None);
        for scalar in [U256::ZERO, U256::from(2), U256::from(13), U256::MAX] {
            let input = [&g[..], &scalar.to_be_bytes::<32>()].concat();
            execute(&p, mul, &input, 6012, 64, Some((12, &point(scalar))));
        }
    });
}

fn ethereum_address(uncompressed: &[u8]) -> [u8; 32] {
    use sha3::{Digest, Keccak256};
    assert_eq!(uncompressed[0], 4);
    let hash = Keccak256::digest(&uncompressed[1..]);
    let mut output = [0; 32];
    output[12..].copy_from_slice(&hash[12..]);
    output
}

#[test]
fn ecrecover_accepts_both_s_values_and_checks_the_entire_v_word() {
    checks::generated(|| {
        use k256::ecdsa::SigningKey;
        let p = checks::build();
        let key = SigningKey::from_slice(&[0x42; 32]).unwrap();
        let digest = [0xff; 32];
        let (sig, recovery) = key.sign_prehash_recoverable(&digest).unwrap();
        let parity = u64::from(recovery.to_byte());
        assert!(parity <= 1);
        let r: [u8; 32] = sig.r().to_bytes().into();
        let s: [u8; 32] = sig.s().to_bytes().into();
        let addr = ethereum_address(key.verifying_key().to_encoded_point(false).as_bytes());
        let n: U256 = "0xfffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141"
            .parse()
            .unwrap();
        let high_s = (n - U256::from_be_bytes(s)).to_be_bytes();
        let recover = Precompile::EcRecover;
        let input = [digest, word(27 + parity), r, s];
        execute(&p, recover, &input.concat(), 2999, 32, None);
        execute(
            &p,
            recover,
            &[input.concat(), vec![0xff; 17]].concat(),
            3005,
            32,
            Some((5, &addr)),
        );
        let high = [digest, word(27 + (parity ^ 1)), r, high_s];
        execute(&p, recover, &high.concat(), 3000, 32, Some((0, &addr)));
        for (i, bad) in [
            (1, word(29)),
            (1, word(0)),
            (2, word(0)),
            (3, word(0)),
            (2, n.to_be_bytes()),
            (3, n.to_be_bytes()),
            (2, word(5)),
        ] {
            let mut malformed = input;
            malformed[i] = bad;
            execute(&p, recover, &malformed.concat(), 3005, 32, Some((5, &[])));
        }
        let mut alias = input.concat();
        alias[32] = 1;
        execute(&p, recover, &alias, 3000, 32, Some((0, &[])));
        execute(&p, recover, &alias[..10], 3000, 32, Some((0, &[])));
    });
}

#[test]
fn p256verify_checks_length_signature_and_public_key() {
    checks::generated(|| {
        use p256::ecdsa::{Signature, SigningKey, signature::hazmat::PrehashSigner};
        let p = checks::build();
        let key = SigningKey::from_slice(&[0x53; 32]).unwrap();
        let digest = [0xff; 32];
        let sig: Signature = key.sign_prehash(&digest).unwrap();
        let public = key.verifying_key().to_encoded_point(false);
        let input = [
            digest,
            sig.r().to_bytes().into(),
            sig.s().to_bytes().into(),
            public.as_bytes()[1..33].try_into().unwrap(),
            public.as_bytes()[33..].try_into().unwrap(),
        ];
        let verify = Precompile::P256Verify;
        let valid = input.concat();
        execute(&p, verify, &valid, 6899, 32, None);
        execute(&p, verify, &valid, 6912, 32, Some((12, &word(1))));
        execute(&p, verify, &valid[..159], 6900, 32, Some((0, &[])));
        execute(
            &p,
            verify,
            &[valid, vec![0]].concat(),
            6900,
            32,
            Some((0, &[])),
        );
        let n: U256 = "0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551"
            .parse()
            .unwrap();
        let prime: U256 = "0xffffffff00000001000000000000000000000000ffffffffffffffffffffffff"
            .parse()
            .unwrap();
        for (i, bad) in [
            (0, word(1)),
            (1, word(0)),
            (2, word(0)),
            (1, n.to_be_bytes()),
            (2, n.to_be_bytes()),
            (3, prime.to_be_bytes()),
            (4, word(1)),
        ] {
            let mut malformed = input;
            malformed[i] = bad;
            execute(&p, verify, &malformed.concat(), 6907, 32, Some((7, &[])));
        }
        let mut infinity = input;
        infinity[3..].fill([0; 32]);
        execute(&p, verify, &infinity.concat(), 6900, 32, Some((0, &[])));
    });
}

#[cfg(feature = "proof")]
#[test]
fn proofs_bind_the_group_result_and_both_signature_outputs() {
    checks::generated(|| {
        let p = checks::build();
        let g = point(U256::from(1));
        let double = point(U256::from(2));
        let (w, st) = execute(
            &p,
            Precompile::Bn254Mul,
            &[&g[..], &word(2)].concat(),
            6000,
            64,
            Some((0, &double)),
        );
        prove(&p, w, st);

        // For the public generator, digest 0 and r = s = G.x give
        // 0·G + 1·G. This exercises the full proof path with one scalar step.
        let key = k256::ecdsa::SigningKey::from_slice(&word(1)).unwrap();
        let k = key.verifying_key().to_encoded_point(false);
        let address = ethereum_address(k.as_bytes());
        let r = k.as_bytes()[1..33].try_into().unwrap();
        let v = word(27 + u64::from(k.as_bytes()[64] & 1));
        let (w, st) = execute(
            &p,
            Precompile::EcRecover,
            &[word(0), v, r, r].concat(),
            3000,
            32,
            Some((0, &address)),
        );
        prove(&p, w, st);

        let key = p256::ecdsa::SigningKey::from_slice(&word(1)).unwrap();
        let k = key.verifying_key().to_encoded_point(false);
        let r = k.as_bytes()[1..33].try_into().unwrap();
        let y = k.as_bytes()[33..].try_into().unwrap();
        let (w, st) = execute(
            &p,
            Precompile::P256Verify,
            &[word(0), r, r, r, y].concat(),
            6900,
            32,
            Some((0, &word(1))),
        );
        prove(&p, w, st);
    });
}
