//! Secure MPT keys. Fixed 20/32-byte inputs have fixed Keccak padding;
//! only the distinguished Keccak-f component performs a permutation.
use crate::dsl::{Bit, Builder, Definition, Word};

pub const NAMES: [&str; 2] = ["trie_hash_address", "trie_hash_slot"];

fn reverse_bytes(builder: &mut Builder, word: Word) -> Word {
    let bits: [Bit; 64] = std::array::from_fn(|bit| word.bit((8 * (7 - bit / 8) + bit % 8) as u8));
    builder.pack_bits(&bits)
}

/// Numeric EVM limbs are low-first; the hash preimage is big-endian bytes.
/// The address's third limb is canonical32-bit. A slot uses four full limbs.
pub fn hash_key(permutation: u32, address: bool) -> Definition {
    let byte_count = if address { 20 } else { 32 };
    let mut builder = Builder::new(if address { 3 } else { 4 });
    if address {
        builder.assert_unsigned(builder.input(2), 32);
    }
    let mut lanes = [Word::constant(0); 25];
    for position in 0..byte_count {
        let source_bit = 8 * (byte_count - 1 - position);
        let byte = builder.slice(builder.input(source_bit / 64), (source_bit % 64) as u8, 8);
        let shifted = builder.rotate_left(byte, 8 * (position % 8) as u32);
        lanes[position / 8] = builder.xor(lanes[position / 8], shifted);
    }
    lanes[byte_count / 8] = builder.xor(
        lanes[byte_count / 8],
        Word::constant(1 << (8 * (byte_count % 8))),
    );
    lanes[16] = Word::constant(1 << 63);
    let permuted = builder.call(Word::constant(u64::from(permutation)), &lanes, 25);
    let digest: Vec<_> = permuted[..4]
        .iter()
        .rev()
        .map(|&word| reverse_bytes(&mut builder, word))
        .collect();
    builder.finish(&digest)
}

pub fn definitions(permutation: u32) -> Vec<(&'static str, Definition)> {
    vec![
        (NAMES[0], hash_key(permutation, true)),
        (NAMES[1], hash_key(permutation, false)),
    ]
}
