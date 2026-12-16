//! Recursive integer products using the existing Boolean32×32 leaf.
//! Full products use Karatsuba; truncated products omit high cross terms.
//! No binary-field multiplication is used as integer multiplication.
use super::integers::{full_adder, sum_columns};
use crate::dsl::{Bit, Builder, Definition, Word};

fn zero() -> Bit {
    Word::constant(0).bit(0)
}
fn one() -> Bit {
    Word::constant(1).bit(0)
}
fn word_bits(words: &[Word], width: usize) -> Vec<Bit> {
    (0..width)
        .map(|index| words[index / 64].bit((index % 64) as u8))
        .collect()
}
fn pack_words(builder: &mut Builder, bits: &[Bit]) -> Vec<Word> {
    bits.chunks(64)
        .map(|chunk| builder.pack_bits(chunk))
        .collect()
}
fn input_factors(builder: &Builder, width: usize) -> (Vec<Bit>, Vec<Bit>) {
    let bits: Vec<_> = (0..2 * width)
        .map(|index| builder.input(index / 64).bit((index % 64) as u8))
        .collect();
    (bits[..width].to_vec(), bits[width..].to_vec())
}
fn add_bits(builder: &mut Builder, left: &[Bit], right: &[Bit], mut carry: Bit) -> (Vec<Bit>, Bit) {
    assert_eq!(left.len(), right.len());
    let result = left
        .iter()
        .zip(right)
        .map(|(&first, &second)| {
            let (sum, next_carry) = full_adder(builder, first, second, carry);
            carry = next_carry;
            sum
        })
        .collect();
    (result, carry)
}
fn conditional_negate(builder: &mut Builder, value: &[Bit], negative: Bit) -> Vec<Bit> {
    let flipped: Vec<_> = value
        .iter()
        .map(|&bit| builder.xor_bits(bit, negative))
        .collect();
    add_bits(builder, &flipped, &vec![zero(); value.len()], negative).0
}
/// Difference magnitude fits the same half width. Borrow determines its sign.
fn absolute_difference(builder: &mut Builder, upper: &[Bit], lower: &[Bit]) -> (Vec<Bit>, Bit) {
    let inverted: Vec<_> = lower
        .iter()
        .map(|&bit| builder.xor_bits(bit, one()))
        .collect();
    let (difference, no_borrow) = add_bits(builder, upper, &inverted, one());
    let negative = builder.xor_bits(no_borrow, one());
    (conditional_negate(builder, &difference, negative), negative)
}
fn half_product(builder: &mut Builder, target: u32, left: &[Bit], right: &[Bit]) -> Vec<Bit> {
    assert_eq!(left.len(), right.len());
    let mut argument_bits = left.to_vec();
    argument_bits.extend_from_slice(right);
    let arguments = pack_words(builder, &argument_bits);
    let product = builder.call(
        Word::constant(u64::from(target)),
        &arguments,
        (2 * left.len()).div_ceil(64),
    );
    word_bits(&product, 2 * left.len())
}

/// For x=x0+2^h*x1 and y=y0+2^h*y1, compute p0=x0*y0,
/// p2=x1*y1 and pd=|x1-x0|*|y1-y0|. The middle coefficient is
/// p0+p2-(x1-x0)*(y1-y0), which fits width+1 bits.
pub(crate) fn wide_product(width: usize, half_product_id: u32) -> Definition {
    assert!(matches!(width, 64 | 128 | 256));
    let mut builder = Builder::new(width / 32);
    let (multiplicand, multiplier) = input_factors(&builder, width);
    let half = width / 2;
    let lower_product = half_product(
        &mut builder,
        half_product_id,
        &multiplicand[..half],
        &multiplier[..half],
    );
    let upper_product = half_product(
        &mut builder,
        half_product_id,
        &multiplicand[half..],
        &multiplier[half..],
    );
    let (first_difference, first_negative) =
        absolute_difference(&mut builder, &multiplicand[half..], &multiplicand[..half]);
    let (second_difference, second_negative) =
        absolute_difference(&mut builder, &multiplier[half..], &multiplier[..half]);
    let difference_product = half_product(
        &mut builder,
        half_product_id,
        &first_difference,
        &second_difference,
    );
    let difference_negative = builder.xor_bits(first_negative, second_negative);
    let subtract_difference = builder.xor_bits(difference_negative, one());
    let mut lower_extended = lower_product.clone();
    lower_extended.push(zero());
    let mut upper_extended = upper_product.clone();
    upper_extended.push(zero());
    let mut difference_extended = difference_product;
    difference_extended.push(zero());
    let signed_correction =
        conditional_negate(&mut builder, &difference_extended, subtract_difference);
    let partial_cross = add_bits(&mut builder, &lower_extended, &upper_extended, zero()).0;
    let cross_terms = add_bits(&mut builder, &partial_cross, &signed_correction, zero()).0;
    // All intermediate arithmetic is modulo2^(width+1); the exact nonnegative
    // cross coefficient fits that width, so the final representation is exact.
    let mut result_columns = vec![Vec::new(); 2 * width];
    for index in 0..width {
        result_columns[index].push(lower_product[index]);
        result_columns[width + index].push(upper_product[index]);
    }
    for (index, bit) in cross_terms.into_iter().enumerate() {
        result_columns[half + index].push(bit);
    }
    let result = sum_columns(&mut builder, result_columns);
    builder.finish(&result)
}

/// Low product modulo2^width: x0*y0 plus the low half of both cross
/// products, shifted by half. The upper x1*y1 term cannot affect the result.
pub(crate) fn low_product(width: usize, full_half_id: u32, low_half_id: u32) -> Definition {
    assert!(matches!(width, 64 | 128 | 256));
    let mut builder = Builder::new(width / 32);
    let (multiplicand, multiplier) = input_factors(&builder, width);
    let half = width / 2;
    let lower_product = half_product(
        &mut builder,
        full_half_id,
        &multiplicand[..half],
        &multiplier[..half],
    );
    let mut first_bits = multiplicand[..half].to_vec();
    first_bits.extend_from_slice(&multiplier[half..]);
    let first_arguments = pack_words(&mut builder, &first_bits);
    let first_cross = builder.call(
        Word::constant(u64::from(low_half_id)),
        &first_arguments,
        half.div_ceil(64),
    );
    let mut second_bits = multiplicand[half..].to_vec();
    second_bits.extend_from_slice(&multiplier[..half]);
    let second_arguments = pack_words(&mut builder, &second_bits);
    let second_cross = builder.call(
        Word::constant(u64::from(low_half_id)),
        &second_arguments,
        half.div_ceil(64),
    );
    let first_cross = word_bits(&first_cross, half);
    let second_cross = word_bits(&second_cross, half);
    let mut result_columns = vec![Vec::new(); width];
    for index in 0..width {
        result_columns[index].push(lower_product[index]);
    }
    for index in 0..half {
        result_columns[half + index].push(first_cross[index]);
        result_columns[half + index].push(second_cross[index]);
    }
    let result = sum_columns(&mut builder, result_columns);
    builder.finish(&result)
}

/// Packed32-bit factors; return their low32 product bits, with zero high bits.
fn low_product32() -> Definition {
    let mut builder = Builder::new(1);
    let factors = builder.input(0);
    let mut result_columns = vec![Vec::new(); 32];
    for first in 0..32u8 {
        for second in 0..32 - first {
            result_columns[usize::from(first + second)]
                .push(builder.and_bits(factors.bit(first), factors.bit(32 + second)));
        }
    }
    let result = sum_columns(&mut builder, result_columns);
    builder.finish(&result)
}

/// The original six integer IDs stay fixed. Four internal helpers follow;
/// every subsequent builtin is still assigned from the actual vector length.
pub(crate) fn extra_definitions(first_id: u32) -> Vec<(&'static str, Definition)> {
    vec![
        ("integer_mul128_wide", wide_product(128, first_id + 1)),
        ("integer_mul32_low", low_product32()),
        ("integer_mul64_low", low_product(64, first_id, first_id + 7)),
        (
            "integer_mul128_low",
            low_product(128, first_id + 1, first_id + 8),
        ),
    ]
}
