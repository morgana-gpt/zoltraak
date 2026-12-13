//! Identical deterministic inputs for each (log_count, run) pair.
//! SplitMix64, with a separate 2^32-word interval for each run.
pub const SEED: u64 = 0x6b65_6363_616b_3236;
pub fn states(log_count: usize, run: usize) -> Vec<[u64; 25]> {
    const STEP: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut x = SEED.wrapping_add(STEP.wrapping_mul((run as u64) << 32));
    (0..1usize << log_count)
        .map(|_| {
            std::array::from_fn(|_| {
                x = x.wrapping_add(STEP);
                let z = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                z ^ (z >> 31)
            })
        })
        .collect()
}

pub fn digest(states: &[[u64; 25]]) -> String {
    let bytes: Vec<u8> = states
        .iter()
        .flatten()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    keccak256::hash(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
