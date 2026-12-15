//! EIP-152 round loop. Each physical worker performs one BLAKE2b round,
//! with a fixed SIGMA phase and sparse modulo-2^64 additions. Input loading,
//! gas, initialization, feed-forward and output memory belong to the Lean
//! driver. The message and original chaining state travel on the cursor.
use crate::dsl::{Builder, Definition, Word};

const SIGMA: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

fn mix(builder: &mut Builder, state: &mut [Word; 16], [a, b, c, d]: [usize; 4], x: Word, y: Word) {
    let sum = builder.wrapping_add64(state[a], state[b]);
    state[a] = builder.wrapping_add64(sum, x);
    let xor = builder.xor(state[d], state[a]);
    state[d] = builder.rotate_left(xor, 32);
    state[c] = builder.wrapping_add64(state[c], state[d]);
    let xor = builder.xor(state[b], state[c]);
    state[b] = builder.rotate_left(xor, 40);
    let sum = builder.wrapping_add64(state[a], state[b]);
    state[a] = builder.wrapping_add64(sum, y);
    let xor = builder.xor(state[d], state[a]);
    state[d] = builder.rotate_left(xor, 48);
    state[c] = builder.wrapping_add64(state[c], state[d]);
    let xor = builder.xor(state[b], state[c]);
    state[b] = builder.rotate_left(xor, 1);
}

/// Inputs 0..46 are the cursor payload: run, frame, clock, gas, remaining
/// rounds, unused phase slot, h[8], m[16], v[16]. Input 46 is the claimed
/// remaining count after this round. The addition equation enforces a strict
/// decrement and excludes a round at zero. Phase is a constant receive field.
pub fn round(phase: usize) -> Definition {
    assert!(phase < 10);
    let mut b = Builder::new(47);
    let remaining = b.slice(b.input(4), 0, 32);
    let next_remaining = b.slice(b.input(46), 0, 32);
    b.assert_add(next_remaining, Word::constant(1), remaining, 32);
    let next_clock = b.add_bounded(b.input(2), Word::constant(1), 64);
    let gas = b.slice(b.input(3), 0, 32);
    let h: Vec<_> = (6..14).map(|i| b.input(i)).collect();
    let m: [Word; 16] = std::array::from_fn(|i| b.input(14 + i));
    let mut v: [Word; 16] = std::array::from_fn(|i| b.input(30 + i));
    let mut incoming = vec![
        b.input(0),
        b.input(1),
        b.input(2),
        gas,
        remaining,
        Word::constant(phase as u64),
    ];
    incoming.extend_from_slice(&h);
    incoming.extend_from_slice(&m);
    incoming.extend_from_slice(&v);
    b.receive(70, &incoming);

    let pairs = [
        [0, 4, 8, 12],
        [1, 5, 9, 13],
        [2, 6, 10, 14],
        [3, 7, 11, 15],
        [0, 5, 10, 15],
        [1, 6, 11, 12],
        [2, 7, 8, 13],
        [3, 4, 9, 14],
    ];
    for (i, indices) in pairs.into_iter().enumerate() {
        mix(
            &mut b,
            &mut v,
            indices,
            m[SIGMA[phase][2 * i]],
            m[SIGMA[phase][2 * i + 1]],
        );
    }
    let mut outgoing = vec![
        b.input(0),
        b.input(1),
        next_clock,
        gas,
        next_remaining,
        Word::constant(((phase + 1) % 10) as u64),
    ];
    outgoing.extend_from_slice(&h);
    outgoing.extend_from_slice(&m);
    outgoing.extend_from_slice(&v);
    b.send(70, &outgoing);
    b.finish_permutation(&[])
}

pub fn definitions() -> Vec<(&'static str, Definition)> {
    [
        "native_blake2f_round_0",
        "native_blake2f_round_1",
        "native_blake2f_round_2",
        "native_blake2f_round_3",
        "native_blake2f_round_4",
        "native_blake2f_round_5",
        "native_blake2f_round_6",
        "native_blake2f_round_7",
        "native_blake2f_round_8",
        "native_blake2f_round_9",
    ]
    .into_iter()
    .enumerate()
    .map(|(phase, name)| (name, round(phase)))
    .collect()
}
