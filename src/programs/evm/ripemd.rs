//! RIPEMD-160 compression through five fixed dual-line phase components.
//! Consecutive numeric u32 words share a u64 carrier, earlier word low.
//! Parsing, Merkle–Damgård padding and final digest serialization are external.
use crate::dsl::{Bit, Builder, Definition, Word};

pub const RIPEMD160_INITIAL_STATE: [u32; 5] =
    [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];

// Message permutations and rotations from the designers' RIPEMD-160
// pseudocode: https://homes.esat.kuleuven.be/~bosselae/ripemd/rmd160.txt
const LEFT_MESSAGE: [usize; 80] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 7, 4, 13, 1, 10, 6, 15, 3, 12, 0, 9, 5,
    2, 14, 11, 8, 3, 10, 14, 4, 9, 15, 8, 1, 2, 7, 0, 6, 13, 11, 5, 12, 1, 9, 11, 10, 0, 8, 12, 4,
    13, 3, 7, 15, 14, 5, 6, 2, 4, 0, 5, 9, 7, 12, 2, 10, 14, 1, 3, 8, 11, 6, 15, 13,
];
const RIGHT_MESSAGE: [usize; 80] = [
    5, 14, 7, 0, 9, 2, 11, 4, 13, 6, 15, 8, 1, 10, 3, 12, 6, 11, 3, 7, 0, 13, 5, 10, 14, 15, 8, 12,
    4, 9, 1, 2, 15, 5, 1, 3, 7, 14, 6, 9, 11, 8, 12, 2, 10, 0, 4, 13, 8, 6, 4, 1, 3, 11, 15, 0, 5,
    12, 2, 13, 9, 7, 10, 14, 12, 15, 10, 4, 1, 5, 8, 7, 6, 2, 13, 14, 0, 3, 9, 11,
];
const LEFT_ROTATION: [usize; 80] = [
    11, 14, 15, 12, 5, 8, 7, 9, 11, 13, 14, 15, 6, 7, 9, 8, 7, 6, 8, 13, 11, 9, 7, 15, 7, 12, 15,
    9, 11, 7, 13, 12, 11, 13, 6, 7, 14, 9, 13, 15, 14, 8, 13, 6, 5, 12, 7, 5, 11, 12, 14, 15, 14,
    15, 9, 8, 9, 14, 5, 6, 8, 6, 5, 12, 9, 15, 5, 11, 6, 8, 13, 12, 5, 12, 13, 14, 11, 8, 5, 6,
];
const RIGHT_ROTATION: [usize; 80] = [
    8, 9, 9, 11, 13, 15, 15, 5, 7, 7, 8, 11, 14, 14, 12, 6, 9, 13, 15, 7, 12, 8, 9, 11, 7, 7, 12,
    7, 6, 15, 13, 11, 9, 7, 15, 11, 8, 6, 6, 14, 12, 13, 5, 14, 13, 13, 7, 5, 15, 5, 8, 11, 14, 14,
    6, 14, 6, 9, 12, 9, 12, 5, 15, 8, 8, 5, 12, 9, 12, 5, 14, 6, 8, 13, 6, 5, 15, 13, 11, 11,
];
const LEFT_CONSTANT: [u32; 5] = [0, 0x5a827999, 0x6ed9eba1, 0x8f1bbcdc, 0xa953fd4e];
const RIGHT_CONSTANT: [u32; 5] = [0x50a28be6, 0x5c4dd124, 0x6d703ef3, 0x7a6d76e9, 0];

fn unpack32(builder: &mut Builder, first: usize, count: usize) -> Vec<Word> {
    (0..count)
        .map(|i| builder.slice(builder.input(first + i / 2), 32 * (i % 2) as u8, 32))
        .collect()
}

fn and32(builder: &mut Builder, left: Word, right: Word) -> Word {
    let bits: [Bit; 32] =
        std::array::from_fn(|i| builder.and_bits(left.bit(i as u8), right.bit(i as u8)));
    builder.pack_bits(&bits)
}

fn choose32(builder: &mut Builder, selector: Word, yes: Word, no: Word) -> Word {
    let difference = builder.xor(yes, no);
    let selected = and32(builder, selector, difference);
    builder.xor(no, selected)
}

/// Each nonlinear phase uses one Boolean product per bit; phase 0 is affine.
fn boolean_function(builder: &mut Builder, phase: usize, x: Word, y: Word, z: Word) -> Word {
    match phase {
        0 => {
            let xy = builder.xor(x, y);
            builder.xor(xy, z)
        }
        1 => choose32(builder, x, y, z),
        2 => {
            // x OR NOT(y) = (x AND y) XOR NOT(y).
            let selected = and32(builder, x, y);
            let complement = builder.xor(y, Word::constant(u32::MAX.into()));
            let combined = builder.xor(selected, complement);
            builder.xor(combined, z)
        }
        3 => choose32(builder, z, x, y),
        4 => {
            let selected = and32(builder, y, z);
            let complement = builder.xor(z, Word::constant(u32::MAX.into()));
            let combined = builder.xor(selected, complement);
            builder.xor(x, combined)
        }
        _ => unreachable!("fixed RIPEMD-160 phase"),
    }
}

/// Fixed 32-bit rotation is a permutation of bit wires, with zero high bits.
fn rotate32(builder: &mut Builder, value: Word, amount: usize) -> Word {
    let bits: [Bit; 32] = std::array::from_fn(|i| value.bit(((i + 32 - amount) % 32) as u8));
    builder.pack_bits(&bits)
}

fn step(
    builder: &mut Builder,
    state: [Word; 5],
    phase: usize,
    message: Word,
    constant: u32,
    rotation: usize,
) -> [Word; 5] {
    let [a, b, c, d, e] = state;
    let function = boolean_function(builder, phase, b, c, d);
    let sum = builder.wrapping_add32(a, function);
    let sum = builder.wrapping_add32(sum, message);
    let sum = if constant == 0 {
        sum
    } else {
        builder.wrapping_add32(sum, Word::constant(constant.into()))
    };
    let rotated = rotate32(builder, sum, rotation);
    let next_b = builder.wrapping_add32(rotated, e);
    [e, next_b, b, rotate32(builder, c, 10), d]
}

fn sum3(builder: &mut Builder, first: Word, second: Word, third: Word) -> Word {
    let sum = builder.wrapping_add32(first, second);
    builder.wrapping_add32(sum, third)
}

fn pack32(builder: &mut Builder, words: &[Word]) -> Vec<Word> {
    words
        .chunks(2)
        .map(|pair| {
            if let Some(&high) = pair.get(1) {
                let high = builder.rotate_left(high, 32);
                builder.xor(pair[0], high)
            } else {
                pair[0]
            }
        })
        .collect()
}

/// Sixteen fixed steps of both RIPEMD lines. The first phase takes the initial
/// five u32 words in three carriers, followed by eight message carriers; it
/// duplicates that initial state into both lines. Other phases take ten working
/// u32 words packed into five carriers, followed by the same eight message
/// carriers. Every phase returns both five-word states packed into five u64s.
/// Message positions, additive constants and rotations are fixed by the phase.
fn phase(phase: usize) -> Definition {
    assert!(phase < 5);
    let mut builder = Builder::new(if phase == 0 { 11 } else { 13 });
    builder.pack_wrapping_add32_results();
    let (mut left, mut right, message) = if phase == 0 {
        let initial = unpack32(&mut builder, 0, 5);
        let state: [Word; 5] = std::array::from_fn(|i| initial[i]);
        (state, state, unpack32(&mut builder, 3, 16))
    } else {
        let states = unpack32(&mut builder, 0, 10);
        (
            std::array::from_fn(|i| states[i]),
            std::array::from_fn(|i| states[i + 5]),
            unpack32(&mut builder, 5, 16),
        )
    };
    for round in phase * 16..phase * 16 + 16 {
        left = step(
            &mut builder,
            left,
            phase,
            message[LEFT_MESSAGE[round]],
            LEFT_CONSTANT[phase],
            LEFT_ROTATION[round],
        );
        right = step(
            &mut builder,
            right,
            4 - phase,
            message[RIGHT_MESSAGE[round]],
            RIGHT_CONSTANT[phase],
            RIGHT_ROTATION[round],
        );
    }
    let working: Vec<_> = left.into_iter().chain(right).collect();
    let packed = pack32(&mut builder, &working);
    builder.finish(&packed)
}

/// Original public eleven-input/three-output compression ABI. Input 2's high
/// half is checked zero. The wrapper retains the five initial chaining words,
/// calls all five fixed phases, then applies cross-line feed-forward.
pub fn ripemd160_compress(first_phase_id: u32) -> Definition {
    let mut builder = Builder::new(11);
    builder.pack_wrapping_add32_results();
    builder.assert_unsigned(builder.input(2), 32);
    let initial = unpack32(&mut builder, 0, 5);
    let inputs: Vec<_> = (0..11).map(|i| builder.input(i)).collect();
    let mut working = builder.call(Word::constant(first_phase_id.into()), &inputs, 5);
    for phase in 1..5 {
        let mut arguments = working;
        arguments.extend((3..11).map(|i| builder.input(i)));
        working = builder.call(
            Word::constant(u64::from(first_phase_id) + phase),
            &arguments,
            5,
        );
    }
    let states: Vec<_> = (0..10)
        .map(|i| builder.slice(working[i / 2], 32 * (i % 2) as u8, 32))
        .collect();
    let (left, right) = states.split_at(5);
    let result = [
        sum3(&mut builder, initial[1], left[2], right[3]),
        sum3(&mut builder, initial[2], left[3], right[4]),
        sum3(&mut builder, initial[3], left[4], right[0]),
        sum3(&mut builder, initial[4], left[0], right[1]),
        sum3(&mut builder, initial[0], left[1], right[2]),
    ];
    let packed = pack32(&mut builder, &result);
    builder.finish(&packed)
}

pub fn definitions(first_phase_id: u32) -> Vec<(&'static str, Definition)> {
    vec![("ripemd160_compress", ripemd160_compress(first_phase_id))]
}

pub fn internal_definitions() -> Vec<(&'static str, Definition)> {
    [
        "ripemd160_phase0",
        "ripemd160_phase1",
        "ripemd160_phase2",
        "ripemd160_phase3",
        "ripemd160_phase4",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, name)| (name, phase(index)))
    .collect()
}
