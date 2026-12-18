//! Native midpoint/output orientation against the pinned optimized trace.
//! This is not a Keccak chiplet proof or a circuit.
#[path = "../../src/word_chiplets/keccak_state.rs"]
#[allow(dead_code)]
mod keccak_state;
use std::mem::MaybeUninit;

fn main() {
    let mut inputs = vec![[0u64; 25], [u64::MAX; 25]];
    for bit in 0..1600 {
        let mut state = [0; 25];
        state[bit / 64] = 1 << (bit % 64);
        inputs.push(state);
    }
    let mut seed = 0x9e3779b97f4a7c15u64;
    for _ in 0..256 {
        inputs.push(std::array::from_fn(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        }));
    }
    let mut trace = vec![MaybeUninit::uninit(); inputs.len() * keccak256::ROUNDS];
    keccak256::__trace_native(&inputs, &mut trace);
    for (index, &input) in inputs.iter().enumerate() {
        let (midpoint, output) = keccak_state::half_states(input);
        let mut native_output = input;
        keccak256::keccak_f(&mut native_output);
        assert_eq!(output, native_output, "final output for state {index}");
        // The native trace API initializes every advertised pre-chi state.
        let before_chi = unsafe { trace[11 * inputs.len() + index].assume_init() };
        let mut native_midpoint = std::array::from_fn(|lane| {
            let row = lane / 5 * 5;
            before_chi[lane]
                ^ (!before_chi[row + (lane + 1) % 5] & before_chi[row + (lane + 2) % 5])
        });
        native_midpoint[0] ^= keccak256::RC[11];
        assert_eq!(
            midpoint, native_midpoint,
            "round-12 midpoint for state {index}"
        );
    }
    println!(
        "{{\"native_states\":{},\"midpoints_match\":true,\"outputs_match\":true,\"scope\":\"native witness values only; no cryptographic acceptance claim\"}}",
        inputs.len()
    );
}
