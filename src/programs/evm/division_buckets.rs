//! Total unsigned divrem functions restricted by a checked divisor interval.
//! A caller implementing ordinary division must enforce the selected interval.
//! Outside it, this function returns zero quotient AND zero remainder.
use super::integers::{full_adder, sum_columns};
use crate::dsl::{Bit, Builder, Definition, Word};
use crate::{Error, ErrorPath, Result};

fn zero() -> Bit {
    Word::constant(0).bit(0)
}
fn one() -> Bit {
    Word::constant(1).bit(0)
}

pub const NAMES: [&str; 4] = [
    "integer_divrem256_bucket_1",
    "integer_divrem256_bucket_2",
    "integer_divrem256_bucket_3",
    "integer_divrem256_bucket_4",
];
const ADVICE: [&str; 4] = [
    "evm_divrem256_bucket_1",
    "evm_divrem256_bucket_2",
    "evm_divrem256_bucket_3",
    "evm_divrem256_bucket_4",
];

/// Eight input words are original numerator4/divisor4. The highest nonzero
/// divisor limb must be bucket-1. Then quotient uses5-bucket words and
/// remainder uses bucket words; their full result ABI pads each to four.
fn division_bucket(bucket: usize, product_id: u32, native: bool) -> Definition {
    let quotient_words = 5 - bucket;
    let mut builder = Builder::new(8);
    let original: Vec<_> = (0..8).map(|index| builder.input(index)).collect();
    let mut top_zero = one();
    for bit in 0..64 {
        let inverse = builder.xor_bits(original[4 + bucket - 1].bit(bit), one());
        top_zero = builder.and_bits(top_zero, inverse);
    }
    let mut valid = builder.xor_bits(top_zero, one());
    for divisor in &original[4 + bucket..] {
        for bit in 0..64 {
            let inverse = builder.xor_bits(divisor.bit(bit), one());
            valid = builder.and_bits(valid, inverse);
        }
    }
    // Invalid intervals normalize to N=0,D=1. These are arithmetic
    // constraints, not an assumption made by the CPU advice provider.
    let invalid = builder.xor_bits(valid, one());
    let numerator: Vec<_> = original[..4]
        .iter()
        .map(|&word| builder.mask(valid, word))
        .collect();
    let mut divisor: Vec<_> = original[4..4 + bucket]
        .iter()
        .map(|&word| builder.mask(valid, word))
        .collect();
    let correction = builder.pack_bits(&[invalid]);
    divisor[0] = builder.xor(divisor[0], correction);
    let advice = builder.advice(ADVICE[bucket - 1], &original, 5);
    let (quotient, remainder) = advice.split_at(quotient_words);
    let product = if native {
        let mut arguments = quotient.to_vec();
        arguments.resize(4, Word::constant(0));
        arguments.extend_from_slice(&divisor);
        arguments.resize(8, Word::constant(0));
        // Qwidth+Dwidth=320, so the native512-bit product has zero high192
        // bits structurally. Retain every potentially nonzero product bit.
        builder.call(Word::constant(u64::from(product_id)), &arguments, 8)[..5].to_vec()
    } else {
        let quotient_digits: Vec<_> = (0..2 * quotient_words)
            .map(|digit| builder.slice(quotient[digit / 2], (32 * (digit % 2)) as u8, 32))
            .collect();
        let divisor_digits: Vec<_> = (0..2 * bucket)
            .map(|digit| builder.slice(divisor[digit / 2], (32 * (digit % 2)) as u8, 32))
            .collect();
        let mut product_columns = vec![vec![]; 320];
        for (first, &factor) in quotient_digits.iter().enumerate() {
            for (second, &other) in divisor_digits.iter().enumerate() {
                let upper = builder.rotate_left(other, 32);
                let packed = builder.xor(factor, upper);
                let product = builder.call(Word::constant(u64::from(product_id)), &[packed], 1)[0];
                for bit in 0..64 {
                    product_columns[32 * (first + second) + bit].push(product.bit(bit as u8));
                }
            }
        }
        sum_columns(&mut builder, product_columns)
    };
    let mut reconstruction = vec![vec![]; 320];
    for bit in 0..320 {
        reconstruction[bit].push(product[bit / 64].bit((bit % 64) as u8));
        if bit < 64 * bucket {
            reconstruction[bit].push(remainder[bit / 64].bit((bit % 64) as u8));
        }
    }
    let reconstructed = sum_columns(&mut builder, reconstruction);
    // Qwidth+Dwidth=320 and R fits Dwidth. Their maximum possible
    // qD+r is below2^320. Check ALL320 bits, not just the low256.
    for bit in 0..320 {
        let expected = if bit < 256 {
            numerator[bit / 64].bit((bit % 64) as u8)
        } else {
            zero()
        };
        builder.assert_bit_eq(reconstructed[bit / 64].bit((bit % 64) as u8), expected);
    }
    let mut carry = one();
    for bit in 0..64 * bucket {
        let inverse = builder.xor_bits(divisor[bit / 64].bit((bit % 64) as u8), one());
        (_, carry) = full_adder(
            &mut builder,
            remainder[bit / 64].bit((bit % 64) as u8),
            inverse,
            carry,
        );
    }
    builder.assert_bit_eq(carry, zero());
    let mut result = quotient.to_vec();
    result.resize(4, Word::constant(0));
    result.extend_from_slice(remainder);
    result.resize(8, Word::constant(0));
    builder.finish(&result)
}

/// Fixed functions with fixed multiply32 targets; no witness-selected IDs.
pub fn definitions(multiply32_id: u32) -> Vec<(&'static str, Definition)> {
    (1..=4)
        .map(|bucket| {
            (
                NAMES[bucket - 1],
                division_bucket(bucket, multiply32_id, false),
            )
        })
        .collect()
}

/// CPU recipe only. Base divrem256 advice is dispatched before these
/// sites by integers::witness_advice, so this known-base call cannot recur.
pub(crate) fn witness_advice(bucket: usize, context: &[u64], count: usize) -> Result<Vec<u64>> {
    if !(1..=4).contains(&bucket) || context.len() != 8 || count != 5 {
        return Err(Error::must_not_happen(
            ErrorPath::Witness,
            "invalid bounded division advice layout",
        ));
    }
    if context[4 + bucket - 1] == 0 || context[4 + bucket..].iter().any(|&word| word != 0) {
        return Ok(vec![0; 5]);
    }
    let original = super::integers::witness_advice("evm_divrem256", context, 8)?;
    Ok(original[..5 - bucket]
        .iter()
        .chain(&original[4..4 + bucket])
        .copied()
        .collect())
}

/// Same total bucket functions and8→8 results, with one fixed full-product
/// native call instead of rectangular Boolean leaf products.
pub(crate) fn native_definitions(full_product_id: u32) -> Vec<(&'static str, Definition)> {
    (1..=4)
        .map(|bucket| {
            (
                NAMES[bucket - 1],
                division_bucket(bucket, full_product_id, true),
            )
        })
        .collect()
}
