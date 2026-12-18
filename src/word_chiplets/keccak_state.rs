//! Native Keccak-f witness values, not a circuit or a verifier predicate.
//!
//! The specialized two-segment protocol commits the state after round 12.
//! Lane x + 5*y has its 64 z bits in the ordinary Keccak little-endian word.

pub const LANES: usize = 25;
pub const HALF_ROUNDS: usize = 12;

fn apply_rounds(state: &mut [u64; LANES], constants: &[u64]) {
    for &round_constant in constants {
        let column_parities: [u64; 5] = std::array::from_fn(|column| {
            (0..5).fold(0, |parity, row| parity ^ state[column + 5 * row])
        });
        let theta_corrections: [u64; 5] = std::array::from_fn(|column| {
            column_parities[(column + 4) % 5] ^ column_parities[(column + 1) % 5].rotate_left(1)
        });
        let mut before_chi = [0; LANES];
        for lane in 0..LANES {
            before_chi[keccak256::PI[lane]] =
                (state[lane] ^ theta_corrections[lane % 5]).rotate_left(keccak256::RHO[lane]);
        }
        for lane in 0..LANES {
            let row_start = lane / 5 * 5;
            let column = lane % 5;
            state[lane] = before_chi[lane]
                ^ (!before_chi[row_start + (column + 1) % 5]
                    & before_chi[row_start + (column + 2) % 5]);
        }
        state[0] ^= round_constant;
    }
}

/// Return the state after rounds 0..11 and the final state after rounds 12..23.
/// Both are computed in one pass without allocating an intermediate trace.
pub fn half_states(mut input: [u64; LANES]) -> ([u64; LANES], [u64; LANES]) {
    apply_rounds(&mut input, &keccak256::RC[..HALF_ROUNDS]);
    let midpoint = input;
    apply_rounds(&mut input, &keccak256::RC[HALF_ROUNDS..]);
    (midpoint, input)
}

/// Diagnostic native semantics for [input 25, midpoint 25, output 25].
/// Cryptographic acceptance requires the specialized protocol and transport.
pub fn relation_holds(ports: &[u64]) -> bool {
    if ports.len() != 3 * LANES {
        return false;
    }
    let (midpoint, output) = half_states(ports[..LANES].try_into().unwrap());
    ports[LANES..2 * LANES] == midpoint && ports[2 * LANES..] == output
}

/// BE boundary only: convert exposed words to native lanes, run the same
/// rounds, then convert each output/midpoint lane back. No byte-order flag
/// occurs in the witness; the operation and arithmetic family key select it.
pub fn half_states_be(input: [u64; LANES]) -> ([u64; LANES], [u64; LANES]) {
    let (midpoint, output) = half_states(input.map(u64::swap_bytes));
    (midpoint.map(u64::swap_bytes), output.map(u64::swap_bytes))
}

/// Diagnostic BE oracle. Actual acceptance requires the ordered donor IOP
/// and the global committed-word transport, not this native computation.
pub fn relation_holds_be(ports: &[u64]) -> bool {
    if ports.len() != 3 * LANES {
        return false;
    }
    let (midpoint, output) = half_states_be(ports[..LANES].try_into().unwrap());
    ports[LANES..2 * LANES] == midpoint && ports[2 * LANES..] == output
}
