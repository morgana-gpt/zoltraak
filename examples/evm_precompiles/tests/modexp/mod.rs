use super::*;
use num_bigint::BigUint;

fn encoded(base: &[u8], exponent: &[u8], modulus: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for x in [base, exponent, modulus] {
        bytes.extend([0; 24]);
        bytes.extend((x.len() as u64).to_be_bytes());
    }
    for x in [base, exponent, modulus] {
        bytes.extend(x);
    }
    bytes
}

fn fee(b: usize, e: &[u8], m: usize) -> u64 {
    let n = b.max(m) as u64;
    let complexity = if n <= 32 {
        16
    } else {
        2 * n.div_ceil(8).pow(2)
    };
    let prefix = BigUint::from_bytes_be(&e[..32.min(e.len())]);
    let steps = 16 * e.len().saturating_sub(32) as u64 + prefix.bits().saturating_sub(1);
    500.max(complexity * steps.max(1))
}

fn result(b: &[u8], e: &[u8], m: &[u8]) -> Vec<u8> {
    let mut out = vec![0; m.len()];
    let divisor = BigUint::from_bytes_be(m);
    if divisor.bits() > 0 {
        let x = BigUint::from_bytes_be(b);
        let e = BigUint::from_bytes_be(e);
        let r = x.modpow(&e, &divisor).to_bytes_be();
        out[m.len() - r.len()..].copy_from_slice(&r);
    }
    out
}

#[test]
fn padded_operands_header_bounds_and_empty_output() {
    checks::generated(|| {
        let p = checks::build();
        let which = Precompile::ModExp;
        execute(&p, which, &[], 500, 32, Some((0, &[])));
        execute(&p, which, &[], 499, 32, None);
        for i in 0..3 {
            for value in [1025u64, u64::MAX] {
                let mut input = encoded(&[], &[], &[]);
                input[i * 32 + 24..][..8].copy_from_slice(&value.to_be_bytes());
                execute(&p, which, &input, 1_000_000, 32, None);
            }
            let mut input = encoded(&[], &[], &[]);
            input[i * 32] = 1;
            execute(&p, which, &input, 1_000_000, 32, None);
        }
        for (b, e, m) in [
            (&[][..], &[][..], &[13][..]),
            (&[0], &[], &[1]),
            (&[2], &[0], &[0, 0]),
            (&[2], &[5], &[]),
            (&[0xff], &[1], &[19]),
            (&[3], &[5], &[0, 0, 18]),
        ] {
            let mut bytes = encoded(b, e, m);
            bytes.extend([0x42; 3]);
            execute(&p, which, &bytes, 509, 32, Some((9, &result(b, e, m))));
        }
        let mut padded = encoded(&[3], &[9], &[1, 0, 0]);
        padded.truncate(padded.len() - 2);
        execute(&p, which, &padded, 500, 32, Some((0, &[0, 0x4c, 0xe3])));
        let mut max = encoded(&[0; 1024], &[0; 1024], &[0; 1024]);
        max.truncate(96);
        let fee = 32768 * 16 * 992;
        execute(&p, which, &max, fee - 1, 32, None);
        execute(&p, which, &max, fee, 32, Some((0, &[0; 1024])));
    });
}

#[test]
fn osaka_prices_the_exponent_head_and_checks_even_moduli() {
    checks::generated(|| {
        let p = checks::build();
        let mut blank = vec![0; 34];
        blank[33] = 7;
        for (base, exp, modulus) in [
            (data(31), vec![0xff; 4], vec![0xff; 32]),
            (data(33), vec![0x80; 5], vec![0xfe; 33]),
            (vec![0xff; 64], vec![3], vec![0x88; 36]),
            (data(65), vec![1, 3], data(65)),
            (vec![7], blank, vec![101]),
            (vec![5], vec![1; 33], vec![0xff; 17]),
            (vec![2], vec![0x80; 32], vec![0x14; 32]),
        ] {
            let price = fee(base.len(), &exp, modulus.len());
            let input = encoded(&base, &exp, &modulus);
            let out = result(&base, &exp, &modulus);
            execute(&p, Precompile::ModExp, &input, price - 1, 99, None);
            execute(
                &p,
                Precompile::ModExp,
                &input,
                price + 7,
                99,
                Some((7, &out)),
            );
        }
    });
}

#[test]
fn high_words_are_preserved_through_the_1024_byte_limit() {
    checks::generated(|| {
        let p = checks::build();
        for n in [129, 257, 513, 1024] {
            // Virtual trailing zeroes allow the compact child fixture to
            // exercise every wide kernel. 2^(8n-2) mod 2^(8n-1) begins 40.
            let exp = ((8 * n - 2) as u16).to_be_bytes();
            let mut m = vec![0; n];
            m[0] = 0x80;
            let mut input = encoded(&[2], &exp, &m);
            input.truncate(100);
            let mut out = vec![0; n];
            out[0] = 0x40;
            execute(
                &p,
                Precompile::ModExp,
                &input,
                fee(1, &exp, n),
                127,
                Some((0, &out)),
            );
        }
    });
}

#[cfg(feature = "proof")]
#[test]
fn proof_binds_a_two_limb_residue() {
    checks::generated(|| {
        let p = checks::build();
        let base = [0xff; 33];
        let exp = [5];
        let modulus = [0xee; 33];
        let bytes = encoded(&base, &exp, &modulus);
        let out = result(&base, &exp, &modulus);
        let (w, st) = execute(&p, Precompile::ModExp, &bytes, 500, 33, Some((0, &out)));
        prove(&p, w, st);
    });
}
