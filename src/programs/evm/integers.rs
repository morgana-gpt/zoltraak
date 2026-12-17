//! Bounded integer arithmetic, distinct from the backend's binary-field products.
//! Limbs and bits are little endian. The EVM linker selects native full-product
//! adapters; legacy Boolean factories remain available for reference only.
//! Division advice is authenticated by reconstruction and a remainder bound.
use crate::dsl::{Bit, Builder, Definition, Word};
use crate::{Error, ErrorPath, Result};

fn zero() -> Bit {
    Word::constant(0).bit(0)
}

/// Sum three bits into a sum bit and a carry bit, using one Boolean product.
pub(crate) fn full_adder(builder: &mut Builder, first: Bit, second: Bit, carry: Bit) -> (Bit, Bit) {
    let difference = builder.xor_bits(first, second);
    let sum = builder.xor_bits(difference, carry);
    let first_carry = builder.xor_bits(first, carry);
    let selected = builder.and_bits(difference, first_carry);
    let next = builder.xor_bits(first, selected);
    (sum, next)
}

/// Carry-save column reduction followed by a single ripple-carry addition.
/// Columns outside the requested result width are intentionally discarded.
pub(crate) fn sum_columns(builder: &mut Builder, mut columns: Vec<Vec<Bit>>) -> Vec<Word> {
    let width = columns.len();
    for column in 0..width {
        while columns[column].len() > 2 {
            let carry = columns[column].pop().unwrap();
            let second = columns[column].pop().unwrap();
            let first = columns[column].pop().unwrap();
            let (sum, next) = full_adder(builder, first, second, carry);
            columns[column].push(sum);
            if column + 1 < width {
                columns[column + 1].push(next);
            }
        }
    }
    let mut carry = zero();
    let bits: Vec<_> = columns
        .into_iter()
        .map(|column| {
            let first = column.first().copied().unwrap_or_else(zero);
            let second = column.get(1).copied().unwrap_or_else(zero);
            let (sum, next) = full_adder(builder, first, second, carry);
            carry = next;
            sum
        })
        .collect();
    bits.chunks(64)
        .map(|chunk| builder.pack_bits(chunk))
        .collect()
}

/// One argument packs two unsigned 32-bit factors. Return their full 64-bit
/// integer product. Partial products, carries and result bits are constrained.
pub fn multiply32() -> Definition {
    let mut builder = Builder::new(1);
    let factors = builder.input(0);
    let mut columns = vec![Vec::new(); 64];
    for first in 0..32u8 {
        for second in 0..32u8 {
            columns[usize::from(first + second)]
                .push(builder.and_bits(factors.bit(first), factors.bit(32 + second)));
        }
    }
    let output = sum_columns(&mut builder, columns);
    builder.finish(&output)
}

/// Quotient and remainder are advice, but the relation enforces their unique
/// Euclidean values. A zero divisor is replaced by one and its numerator by
/// zero, giving the EVM's zero quotient and zero remainder without a loophole.
fn divide_limbs(bits: usize, product_id: u32, advice_site: &'static str) -> Definition {
    let limbs = bits / 64;
    let mut builder = Builder::new(2 * limbs);
    let original: Vec<_> = (0..2 * limbs).map(|i| builder.input(i)).collect();
    let output = builder.advice(advice_site, &original, 2 * limbs);
    let (quotient, remainder) = output.split_at(limbs);
    let mut divisor_zero = Word::constant(1).bit(0);
    for divisor in &original[limbs..] {
        for bit in 0..64 {
            let inverted = builder.xor_bits(divisor.bit(bit), Word::constant(1).bit(0));
            divisor_zero = builder.and_bits(divisor_zero, inverted);
        }
    }
    let nonzero = builder.xor_bits(divisor_zero, Word::constant(1).bit(0));
    let mut divisor = original[limbs..].to_vec();
    let correction = builder.pack_bits(&[divisor_zero]);
    divisor[0] = builder.xor(divisor[0], correction);
    let arguments: Vec<_> = quotient.iter().chain(&divisor).copied().collect();
    let product = builder.call(Word::constant(u64::from(product_id)), &arguments, 2 * limbs);
    let mut columns = vec![Vec::new(); 2 * bits];
    for bit in 0..2 * bits {
        columns[bit].push(product[bit / 64].bit((bit % 64) as u8));
        if bit < bits {
            columns[bit].push(remainder[bit / 64].bit((bit % 64) as u8));
        }
    }
    // The maximum possible product plus remainder is below 2^(2*bits).
    // Checking every high result bit prevents a modular-overflow witness.
    let reconstructed = sum_columns(&mut builder, columns);
    for bit in 0..2 * bits {
        let expected = if bit < bits {
            builder.and_bits(nonzero, original[bit / 64].bit((bit % 64) as u8))
        } else {
            zero()
        };
        builder.assert_bit_eq(reconstructed[bit / 64].bit((bit % 64) as u8), expected);
    }
    // r - d, computed as r + NOT d + 1. The final carry is one iff r >= d.
    let mut carry = Word::constant(1).bit(0);
    for bit in 0..bits {
        let inverted = builder.xor_bits(
            divisor[bit / 64].bit((bit % 64) as u8),
            Word::constant(1).bit(0),
        );
        (_, carry) = full_adder(
            &mut builder,
            remainder[bit / 64].bit((bit % 64) as u8),
            inverted,
            carry,
        );
    }
    builder.assert_bit_eq(carry, zero());
    builder.finish(&output)
}

/// Deterministic host recipe for the checked division advice. This computes
/// values only; acceptance is controlled by divide_limbs and its callees.
/// The 256-bit recipe uses four limbs and a fifth temporary remainder limb.
pub fn witness_advice(site: &str, context: &[u64], count: usize) -> Result<Vec<u64>> {
    match (site, context, count) {
        ("evm_field_mul256", context, count) => {
            super::field_arithmetic::witness_advice(site, context, count)
        }
        ("evm_addmod64" | "evm_addmod256" | "evm_mulmod64" | "evm_mulmod256", _, _) => {
            super::modular_integers::witness_advice(site, context, count)
        }
        ("evm_divrem64", [numerator, divisor], 2) => Ok(if *divisor == 0 {
            vec![0, 0]
        } else {
            vec![numerator / divisor, numerator % divisor]
        }),
        ("evm_divrem256", [numerator @ .., _, _, _, _], 8) if numerator.len() == 4 => {
            let divisor = &context[4..];
            if divisor.iter().all(|&limb| limb == 0) {
                return Ok(vec![0; 8]);
            }
            let mut quotient = [0u64; 4];
            let mut remainder = [0u64; 5];
            for bit in (0..256).rev() {
                let mut carry = numerator[bit / 64] >> (bit % 64) & 1;
                for limb in &mut remainder {
                    let next = *limb >> 63;
                    *limb = (*limb << 1) | carry;
                    carry = next;
                }
                let greater_equal = remainder[4] != 0
                    || remainder[..4]
                        .iter()
                        .rev()
                        .cmp(divisor.iter().rev())
                        .is_ge();
                if greater_equal {
                    let mut borrow = false;
                    for (limb, &subtrahend) in remainder[..4].iter_mut().zip(divisor) {
                        let (difference, first_borrow) = limb.overflowing_sub(subtrahend);
                        let (difference, second_borrow) =
                            difference.overflowing_sub(u64::from(borrow));
                        *limb = difference;
                        borrow = first_borrow || second_borrow;
                    }
                    remainder[4] -= u64::from(borrow);
                    quotient[bit / 64] |= 1u64 << (bit % 64);
                }
            }
            Ok(quotient
                .into_iter()
                .chain(remainder[..4].iter().copied())
                .collect())
        }
        ("evm_divrem256_bucket_1", context, count) => {
            super::division_buckets::witness_advice(1, context, count)
        }
        ("evm_divrem256_bucket_2", context, count) => {
            super::division_buckets::witness_advice(2, context, count)
        }
        ("evm_divrem256_bucket_3", context, count) => {
            super::division_buckets::witness_advice(3, context, count)
        }
        ("evm_divrem256_bucket_4", context, count) => {
            super::division_buckets::witness_advice(4, context, count)
        }
        _ => Err(Error::must_not_happen(
            ErrorPath::Witness,
            "unknown EVM arithmetic advice request",
        )),
    }
}

pub fn definitions(first_id: u32) -> Vec<(&'static str, Definition)> {
    let mut definitions = vec![
        ("integer_mul32", multiply32()),
        (
            "integer_mul64_wide",
            super::integer_products::wide_product(64, first_id),
        ),
        (
            "integer_mul256_low",
            super::integer_products::low_product(256, first_id + 6, first_id + 9),
        ),
        (
            "integer_mul256_wide",
            super::integer_products::wide_product(256, first_id + 6),
        ),
        (
            "integer_divrem64",
            divide_limbs(64, first_id + 1, "evm_divrem64"),
        ),
        (
            "integer_divrem256",
            divide_limbs(256, first_id + 3, "evm_divrem256"),
        ),
    ];
    definitions.extend(super::integer_products::extra_definitions(first_id));
    definitions
}

/// Preserve the ten historical names/positions, replacing the full256 slot
/// itself by the distinguished native relation. All width wrappers call it.
pub(crate) fn native_definitions(first_id: u32) -> Vec<(&'static str, crate::dsl::LinkComponent)> {
    use crate::dsl::LinkComponent::{Dsl, Native};
    use super::native_products::{packed32, product};
    let target = first_id + 3;
    vec![
        ("integer_mul32", Dsl(packed32(target, false))),
        ("integer_mul64_wide", Dsl(product(64, false, target))),
        ("integer_mul256_low", Dsl(product(256, true, target))),
        ("integer_mul256_wide", Native(crate::programs::mul256::definition())),
        ("integer_divrem64", Dsl(divide_limbs(64, first_id + 1, "evm_divrem64"))),
        ("integer_divrem256", Dsl(divide_limbs(256, target, "evm_divrem256"))),
        ("integer_mul128_wide", Dsl(product(128, false, target))),
        ("integer_mul32_low", Dsl(packed32(target, true))),
        ("integer_mul64_low", Dsl(product(64, true, target))),
        ("integer_mul128_low", Dsl(product(128, true, target))),
    ]
}
