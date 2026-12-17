//! Shared unsigned256 modular multiplication for fixed-prime callers.
//! Two genuine full integer-product receipts, an exact carry chain and r<p
//! authenticate quotient/remainder advice. No Boolean multiplier is built.
use super::integers::full_adder;
use crate::dsl::{Bit, Builder, Definition, Word};
use crate::{Error, ErrorPath, ErrorType, Result};

fn zero() -> Bit {
    Word::constant(0).bit(0)
}
fn one() -> Bit {
    Word::constant(1).bit(0)
}
fn invalid(reason: &'static str) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason.to_owned())
}

/// Pure12→4: p4,a4,b4→r4, all low64 limbs first. The caller supplies the
/// existing distinguished integer_mul256_wide ID, whose signature is8→8.
/// Completeness holds for p>1 and a,b<p; accepted visits always satisfy the
/// positive-modulus exact integer remainder relation, even outside that domain.
pub fn multiply(product_id: u32) -> Definition {
    let mut builder = Builder::new(12);
    let modulus: Vec<_> = (0..4).map(|i| builder.input(i)).collect();
    let factors: Vec<_> = (4..12).map(|i| builder.input(i)).collect();
    let target = Word::constant(u64::from(product_id));
    let numerator = builder.call(target, &factors, 8);
    let context: Vec<_> = modulus.iter().chain(&numerator).copied().collect();
    let advice = builder.advice("evm_field_mul256", &context, 8);
    let (quotient, remainder) = advice.split_at(4);
    let reconstruction_factors: Vec<_> = quotient.iter().chain(&modulus).copied().collect();
    let quotient_product = builder.call(target, &reconstruction_factors, 8);

    // For x+y=z, the carry INTO bit i is x_i XOR y_i XOR z_i.
    // Bind these carries to the actual full products, not extra carry advice.
    let carries: Vec<_> = (0..8)
        .map(|i| {
            let addend = if i < 4 { remainder[i] } else { Word::constant(0) };
            let difference = builder.xor(quotient_product[i], addend);
            builder.xor(difference, numerator[i])
        })
        .collect();
    builder.assert_bit_eq(carries[0].bit(0), zero());
    for bit in 0..512 {
        let limb = bit / 64;
        let offset = (bit % 64) as u8;
        let carry = carries[limb].bit(offset);
        let next = if bit == 511 {
            // The last equation checks the final carry against literal zero:
            // no overflow beyond the512-bit reconstruction is discarded.
            zero()
        } else {
            carries[(bit + 1) / 64].bit(((bit + 1) % 64) as u8)
        };
        let addend = if limb < 4 { remainder[limb].bit(offset) } else { zero() };
        let left = builder.xor_bits(quotient_product[limb].bit(offset), carry);
        let right = builder.xor_bits(addend, carry);
        let result = builder.xor_bits(next, carry);
        builder.assert_bit_product(left, right, result);
    }

    // r-p = r+NOT(p)+1; final carry is one iff r>=p. In particular p=0
    // cannot be accepted, independently of the host's advice error handling.
    let mut carry = one();
    for bit in 0..256 {
        let complement = builder.xor_bits(modulus[bit / 64].bit((bit % 64) as u8), one());
        (_, carry) = full_adder(
            &mut builder,
            remainder[bit / 64].bit((bit % 64) as u8),
            complement,
            carry,
        );
    }
    builder.assert_bit_eq(carry, zero());
    // Inputs a/b and quotient are used only as native-word receipt fields.
    // Keep those carriers native while the products/remainder have bit views.
    builder.finish(remainder).word_frame()
}

pub fn definitions(product_id: u32) -> Vec<(&'static str, Definition)> {
    vec![("field_mul256", multiply(product_id))]
}

/// Values only. Context is p4 followed by the first actual product's eight
/// limbs; advice is q4,r4. The relation and both product callees authenticate it.
pub fn witness_advice(site: &str, context: &[u64], count: usize) -> Result<Vec<u64>> {
    if site != "evm_field_mul256" || context.len() != 12 || count != 8 {
        return Err(invalid("field modular product advice arity or site"));
    }
    let modulus = &context[..4];
    if modulus.iter().all(|&limb| limb == 0) {
        return Err(invalid("field modular product has zero modulus"));
    }
    let (quotient, remainder) = super::modular_integers::divide256(&context[4..], 512, modulus);
    if quotient[4..].iter().any(|&limb| limb != 0) {
        return Err(invalid("field modular product quotient exceeds256 bits"));
    }
    Ok(quotient[..4].iter().copied().chain(remainder).collect())
}
