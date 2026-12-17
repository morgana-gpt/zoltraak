//! Exact EVM ADDMOD/MULMOD. Quotient/remainder advice is constrained by
//! existing integer-wide multiplication calls, a complete reconstruction
//! and r<divisor. These are not binary-field multiplication relations.
use super::integers::{full_adder, sum_columns};
use crate::dsl::{Bit, Builder, Definition, Word};
use crate::{Error, ErrorPath, Result};

fn zero() -> Bit {
    Word::constant(0).bit(0)
}
fn one() -> Bit {
    Word::constant(1).bit(0)
}
fn invalid(text: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, text)
}

fn modular(bits: usize, multiply: bool, product_id: u32, site: &'static str) -> Definition {
    let limbs = bits / 64;
    let mut builder = Builder::new(3 * limbs);
    let input: Vec<_> = (0..3 * limbs).map(|i| builder.input(i)).collect();
    let quotient_limbs = if multiply { 2 * limbs } else { limbs };
    let advice = builder.advice(site, &input, quotient_limbs + limbs);
    let (quotient, remainder) = advice.split_at(quotient_limbs);
    // m>=2 iff any modulus bit above bit0 is nonzero. For m0/1 the
    // unique normalized relation is q*1+r=0 and r<1, hence q=r=0.
    let mut small = one();
    for bit in 1..bits {
        let inverted = builder.xor_bits(input[2 * limbs + bit / 64].bit((bit % 64) as u8), one());
        small = builder.and_bits(small, inverted);
    }
    let active = builder.xor_bits(small, one());
    let mut divisor: Vec<_> = input[2 * limbs..]
        .iter()
        .map(|&word| builder.mask(active, word))
        .collect();
    let correction = builder.pack_bits(&[small]);
    divisor[0] = builder.xor(divisor[0], correction);
    let numerator = if multiply {
        builder.call(
            Word::constant(u64::from(product_id)),
            &input[..2 * limbs],
            2 * limbs,
        )
    } else {
        let mut columns = vec![Vec::new(); 2 * bits];
        for bit in 0..bits {
            columns[bit].extend([
                input[bit / 64].bit((bit % 64) as u8),
                input[limbs + bit / 64].bit((bit % 64) as u8),
            ]);
        }
        sum_columns(&mut builder, columns)
    };
    let low_arguments: Vec<_> = quotient[..limbs].iter().chain(&divisor).copied().collect();
    let low_product = builder.call(
        Word::constant(u64::from(product_id)),
        &low_arguments,
        2 * limbs,
    );
    let width = if multiply { 3 * bits } else { 2 * bits };
    let mut columns = vec![Vec::new(); width];
    for bit in 0..2 * bits {
        columns[bit].push(low_product[bit / 64].bit((bit % 64) as u8));
    }
    if multiply {
        let high_arguments: Vec<_> = quotient[limbs..].iter().chain(&divisor).copied().collect();
        let high_product = builder.call(
            Word::constant(u64::from(product_id)),
            &high_arguments,
            2 * limbs,
        );
        for bit in 0..2 * bits {
            columns[bits + bit].push(high_product[bit / 64].bit((bit % 64) as u8));
        }
    }
    for bit in 0..bits {
        columns[bit].push(remainder[bit / 64].bit((bit % 64) as u8));
    }
    // q*m+r <2^(2bits) for ADD and <2^(3bits) for MUL even before
    // r<m, since q,m,r have their explicit limb widths. No carry beyond
    // this width is possible. EVERY reconstructed bit is compared.
    let reconstructed = sum_columns(&mut builder, columns);
    for bit in 0..width {
        let expected = if bit < 2 * bits {
            builder.and_bits(active, numerator[bit / 64].bit((bit % 64) as u8))
        } else {
            zero()
        };
        builder.assert_bit_eq(reconstructed[bit / 64].bit((bit % 64) as u8), expected);
    }
    let mut carry = one();
    for bit in 0..bits {
        let inverted = builder.xor_bits(divisor[bit / 64].bit((bit % 64) as u8), one());
        (_, carry) = full_adder(
            &mut builder,
            remainder[bit / 64].bit((bit % 64) as u8),
            inverted,
            carry,
        );
    }
    builder.assert_bit_eq(carry, zero());
    builder.finish(remainder)
}

/// The original six integer helpers retain their IDs/signatures. The caller
/// supplies the IDs of the existing64/256 full integer products.
pub fn definitions(multiply64_id: u32, multiply256_id: u32) -> Vec<(&'static str, Definition)> {
    vec![
        (
            "helper_ADDMOD_0x08_integer_64",
            modular(64, false, multiply64_id, "evm_addmod64"),
        ),
        (
            "helper_ADDMOD_0x08_integer_256",
            modular(256, false, multiply256_id, "evm_addmod256"),
        ),
        (
            "helper_MULMOD_0x09_integer_64",
            modular(64, true, multiply64_id, "evm_mulmod64"),
        ),
        (
            "helper_MULMOD_0x09_integer_256",
            modular(256, true, multiply256_id, "evm_mulmod256"),
        ),
    ]
}

fn sum256(a: &[u64], b: &[u64]) -> Result<[u64; 5]> {
    let mut result = [0; 5];
    let mut carry = 0u128;
    for limb in 0..4 {
        let total = u128::from(a[limb])
            .checked_add(u128::from(b[limb]))
            .and_then(|x| x.checked_add(carry))
            .ok_or_else(|| invalid("ADDMOD limb sum overflow"))?;
        result[limb] = total as u64;
        carry = total >> 64;
    }
    result[4] = carry as u64;
    Ok(result)
}
fn product256(a: &[u64], b: &[u64]) -> Result<[u64; 8]> {
    let mut result = [0u64; 8];
    for first in 0..4 {
        let mut carry = 0u128;
        for second in 0..4 {
            let index = first + second;
            let total = u128::from(a[first])
                .checked_mul(u128::from(b[second]))
                .and_then(|x| x.checked_add(u128::from(result[index])))
                .and_then(|x| x.checked_add(carry))
                .ok_or_else(|| invalid("MULMOD limb accumulation overflow"))?;
            result[index] = total as u64;
            carry = total >> 64;
        }
        if result[first + 4] != 0 {
            return Err(invalid("MULMOD high accumulation slot is not fresh"));
        }
        result[first + 4] = carry as u64;
    }
    Ok(result)
}

/// Restoring division with five remainder limbs. Before subtraction the
/// remainder is at most257bits, and after subtraction it is below divisor.
pub(crate) fn divide256(numerator: &[u64], numerator_bits: usize, divisor: &[u64]) -> (Vec<u64>, [u64; 4]) {
    let mut quotient = vec![0u64; numerator.len()];
    let mut remainder = [0u64; 5];
    for bit in (0..numerator_bits).rev() {
        let mut carry = numerator[bit / 64] >> (bit % 64) & 1;
        for limb in &mut remainder {
            let next = *limb >> 63;
            *limb = (*limb << 1) | carry;
            carry = next;
        }
        if remainder[4] != 0
            || remainder[..4]
                .iter()
                .rev()
                .cmp(divisor.iter().rev())
                .is_ge()
        {
            let mut borrow = false;
            for (limb, &subtrahend) in remainder[..4].iter_mut().zip(divisor) {
                let (difference, first_borrow) = limb.overflowing_sub(subtrahend);
                let (difference, second_borrow) = difference.overflowing_sub(u64::from(borrow));
                *limb = difference;
                borrow = first_borrow || second_borrow;
            }
            remainder[4] -= u64::from(borrow);
            quotient[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    (quotient, remainder[..4].try_into().unwrap())
}

/// Values only: the DSL relation and its existing integer-product callees
/// constrain the advice. No host quotient/remainder is an acceptance oracle.
pub fn witness_advice(site: &str, context: &[u64], count: usize) -> Result<Vec<u64>> {
    let (bits, multiply) = match site {
        "evm_addmod64" => (64, false),
        "evm_addmod256" => (256, false),
        "evm_mulmod64" => (64, true),
        "evm_mulmod256" => (256, true),
        _ => return Err(invalid("unknown modular integer advice site")),
    };
    let limbs = bits / 64;
    let quotient_limbs = if multiply { 2 * limbs } else { limbs };
    if context.len() != 3 * limbs || count != quotient_limbs + limbs {
        return Err(invalid("modular integer advice arity"));
    }
    let modulus = &context[2 * limbs..];
    if modulus[0] <= 1 && modulus[1..].iter().all(|&word| word == 0) {
        return Ok(vec![0; count]);
    }
    if bits == 64 {
        let numerator = if multiply {
            u128::from(context[0]) * u128::from(context[1])
        } else {
            u128::from(context[0]) + u128::from(context[1])
        };
        let q = numerator / u128::from(modulus[0]);
        let r = (numerator % u128::from(modulus[0])) as u64;
        return Ok(if multiply {
            vec![q as u64, (q >> 64) as u64, r]
        } else {
            vec![q as u64, r]
        });
    }
    let (a, b) = (&context[..4], &context[4..8]);
    let (quotient, remainder) = if multiply {
        divide256(&product256(a, b)?, 512, modulus)
    } else {
        divide256(&sum256(a, b)?, 257, modulus)
    };
    if quotient[quotient_limbs..].iter().any(|&word| word != 0) {
        return Err(invalid("modular quotient exceeds its constrained width"));
    }
    Ok(quotient[..quotient_limbs]
        .iter()
        .copied()
        .chain(remainder)
        .collect())
}
