//! Fixed leanXMSS v3 lane encodings, least significant word first.
use rcs::dsl::build::{U, affine};

#[affine]
pub fn digit_blocks(x: U<128>) -> [U<16>; 8] {
    std::array::from_fn(|i| (x >> (16 * i)).low())
}

#[affine]
pub fn base_four(x: U<16>) -> [U<2>; 8] {
    std::array::from_fn(|i| (x >> (2 * i)).low())
}

#[affine]
pub fn words(x: U<1024>) -> [U<64>; 16] {
    x.words().map(|word| U::from_words([word]))
}

#[affine]
pub fn pack_chains(values: [U<128>; 8]) -> U<1024> {
    U::from_words(std::array::from_fn(|i| values[i / 2].words()[i % 2]))
}

#[affine]
pub fn address(index: U<32>, #[constant] kind: usize, #[constant] step: usize) -> U<64> {
    U::from_words([index.words()[0] ^ (kind as u64) << 56 ^ (step as u64) << 61])
}

#[affine]
pub fn parent_address(index: U<31>, height: U<6>) -> U<64> {
    U::from_words([index.words()[0] ^ height.words()[0] << 32 ^ 3 << 56])
}

#[affine]
pub fn message_payload(msg: U<256>, r: U<128>) -> U<448> {
    let [a, b, c, d] = msg.words();
    let [x, y] = r.words();
    U::from_words([a, b, c, d, x, y, 1])
}

#[affine]
pub fn chain_payload(value: U<128>, ordinal: U<6>) -> U<448> {
    let [a, b] = value.words();
    U::from_words([a, b, ordinal.words()[0], 0, 1, 0, 0])
}

#[affine]
pub fn node_payload(left: U<128>, right: U<128>) -> U<448> {
    let [a, b] = left.words();
    let [c, d] = right.words();
    U::from_words([a, b, c, d, 1, 0, 0])
}

#[affine]
pub fn short_state(pp: U<128>, addr: U<64>, payload: U<448>) -> U<1600> {
    let mut lanes = [0; 25];
    lanes[..2].copy_from_slice(&pp.words());
    lanes[2] = addr.words()[0];
    lanes[4..11].copy_from_slice(&payload.words());
    lanes[16] = 1 << 63;
    U::from_words(lanes)
}

#[affine]
pub fn absorb(state: U<1600>, rate: [U<64>; 17]) -> U<1600> {
    let mut lanes = state.words();
    for (lane, word) in lanes.iter_mut().zip(rate) {
        *lane ^= word.words()[0];
    }
    U::from_words(lanes)
}
