#[path = "../../common/stack.rs"]
mod stack;

use rcs::dsl::build::{BuiltComponent, BuiltProgram, Program};
use ruint::aliases::U256;

fn circuit() -> BuiltProgram {
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    p
}

// Independent native oracle in EVM pop order. BYTE selects from the left,
// SIGNEXTEND takes its sign bit from the right.
fn expected(x: U256, y: U256) -> [U256; 18] {
    let flag = |x: bool| U256::from(u8::from(x));
    let negative = x.bit(255) != y.bit(255);
    let k = usize::try_from(x).unwrap_or(256).min(256);
    let byte = if k < 32 {
        U256::from(y.byte(31 - k))
    } else {
        U256::ZERO
    };
    let extended = if k < 31 {
        let mask = U256::MAX << (8 * (k + 1));
        if y.bit(8 * k + 7) {
            y | mask
        } else {
            y & !mask
        }
    } else {
        y
    };
    [
        x.wrapping_add(y),
        x.wrapping_sub(y),
        flag(x < y),
        flag(x > y),
        flag((x < y) ^ negative),
        flag((x > y) ^ negative),
        flag(x == y),
        x & y,
        x | y,
        x ^ y,
        byte,
        y << x,
        y >> x,
        y.arithmetic_shr(k),
        flag(x.is_zero()),
        !x,
        extended,
        U256::from(x.leading_zeros()),
    ]
}

fn check(p: &BuiltProgram, x: U256, y: U256) -> (&BuiltComponent, Box<[u64]>) {
    let mut inputs = [0; 8];
    inputs[..4].copy_from_slice(x.as_limbs());
    inputs[4..].copy_from_slice(y.as_limbs());
    let expected = expected(x, y).map(U256::into_limbs);
    let (records, out) = witness::wg1(&mut (), &inputs);
    assert_eq!(records.len(), 1);
    let c = &p.components[records[0].component];
    let result = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ));
    let [a, b, z] = &result.images.boolean;
    assert!(
        a.iter()
            .zip(b.iter())
            .zip(z.iter())
            .all(|((&a, &b), &z)| a & b == z)
    );
    let w = result.images.witness;
    assert!(c.satisfies(&w));
    let outputs = c.evaluate_outputs(&w);
    assert_eq!(outputs.len(), expected.len() + 1);
    let fee = 10 + 50 * (x.bit_len() as u64).div_ceil(8);
    assert_eq!(out[72], fee);
    assert_eq!(outputs[18].as_deref(), Some(&[fee][..]));
    for (i, answer) in expected.iter().enumerate() {
        assert_eq!(
            &out[4 * i..4 * i + 4],
            answer,
            "WG1 result {i} on {x:#x}, {y:#x}"
        );
        assert_eq!(
            outputs[i].as_deref(),
            Some(answer.as_slice()),
            "WG2 result {i} on {x:#x}, {y:#x}"
        );
    }
    (c, w)
}

#[test]
fn boundaries_and_high_limbs() {
    stack::generated(check_boundaries);
}

fn check_boundaries() {
    let c = circuit();
    let sign = U256::ONE << 255_usize;
    let word = U256::from_limbs([
        0x8706123483867788,
        0xff0000ff11223344,
        0x789abcdef0123456,
        0x8071625344352617,
    ]);
    for x in [
        U256::ZERO,
        U256::ONE,
        sign - U256::ONE,
        sign,
        sign + U256::ONE,
        U256::MAX,
    ] {
        for y in [U256::ZERO, x, sign, U256::MAX, word] {
            check(&c, x, y);
        }
    }
    for k in 0..=257 {
        let x = U256::from(k);
        check(&c, x, word);
        check(&c, x, !word);
        check(&c, (U256::ONE << 64_usize) | x, word);
    }
}

#[test]
fn each_byte_is_independently_addressable_from_both_ends() {
    stack::generated(check_byte_addresses);
}

fn check_byte_addresses() {
    let c = circuit();
    for i in 0..32_usize {
        // The sign of the selected byte disagrees with every other byte.
        // Read the same byte from the other end with BYTE.
        let bit = U256::ONE << (8 * i + 7);
        for value in [bit, !bit] {
            check(&c, U256::from(i), value);
            check(&c, U256::from(31 - i), value);
        }
    }
}

#[test]
fn leading_zero_count_and_tamper_detection() {
    stack::generated(check_leading_zeros);
}

fn check_leading_zeros() {
    let c = circuit();
    for bit in 0..256_usize {
        let x = U256::ONE << bit;
        check(&c, x, x - U256::ONE);
    }
    let (c, mut w) = check(&c, U256::from(7), U256::MAX);
    // The final advice witness is the CLZ suffix mask. Alter an interior bit.
    let mask = c.witnesses().last().unwrap();
    assert_eq!(mask.expression.bits(), 256);
    let pos = c.witness.bit_offset(mask.location, 1);
    w[pos / 64] ^= 1 << (pos % 64);
    assert!(!c.satisfies(&w));
}
