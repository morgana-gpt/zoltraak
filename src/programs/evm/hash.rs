//! Keccak rate blocks use the backend's actual Keccak-f relation.
//! Inputs use little-endian Keccak lanes. The byte loader must perform
//! the static byte permutation from EVM memory words.
use crate::description::Relation;
use crate::dsl::typed::NativeDefinition;
use crate::dsl::{Bit, Builder, Definition, Word};

pub fn permutation() -> NativeDefinition {
    NativeDefinition::from_relation(
        Relation::Keccak,
        25..50,
        0..25,
        crate::native_witness!(zoltraak_witness_runtime::keccak_f_frame),
    )
}

pub fn full_block(target: u32) -> Definition {
    let mut b = Builder::new(43);
    let token = b.input(0);
    let mut state: Vec<_> = (0..25).map(|i| b.input(1 + i)).collect();
    let request: Vec<_> = (0..43).map(|i| b.input(i)).collect();
    // CALL control owns tags 30/31. Tuple arity does not separate channels:
    // the permutation bus pads short messages with zeros.
    b.receive(64, &request);
    for (i, lane) in state.iter_mut().take(17).enumerate() {
        *lane = b.xor(*lane, b.input(26 + i));
    }
    let outputs = b.call(Word::constant(u64::from(target)), &state, 25);
    let mut reply = vec![token];
    reply.extend_from_slice(&outputs);
    b.send(65, &reply);
    b.finish_permutation(&outputs)
}

fn parity(b: &mut Builder, bits: impl Iterator<Item = Bit>) -> Bit {
    let word = bits.fold(Word::constant(0), |acc, bit| {
        let next = b.pack_bits(&[bit]);
        b.xor(acc, next)
    });
    word.bit(0)
}

/// The same component handles all 136 final lengths. Decoder constraints
/// reject length >= 136. Data past the declared length are masked out.
pub fn final_block(target: u32) -> Definition {
    let mut b = Builder::new(43);
    let length = b.input(42);
    b.assert_unsigned(length, 8);
    let whole = b.slice(length, 3, 5);
    let tail = b.slice(length, 0, 3);
    let word_decoded = b.decode(whole, 5);
    let byte_decoded = b.decode(tail, 3);
    let words: [u64; 32] = std::array::from_fn(|i| 1 << i);
    let bytes: [u64; 8] = std::array::from_fn(|i| 1 << i);
    let word_selector = b.lookup(word_decoded, &words);
    let byte_selector = b.lookup(byte_decoded, &bytes);
    let allowed = parity(&mut b, (0..17).map(|i| word_selector.bit(i)));
    b.assert_bit_eq(allowed, Word::constant(1).bit(0));
    let mut state: Vec<_> = (0..25).map(|i| b.input(i)).collect();
    for word in 0..17 {
        let full = parity(&mut b, ((word + 1)..17).map(|i| word_selector.bit(i)));
        let current = word_selector.bit(word);
        let mut packed = Word::constant(0);
        for byte in 0..8 {
            let prefix = parity(&mut b, ((byte + 1)..8).map(|i| byte_selector.bit(i)));
            let partial = b.and_bits(current, prefix);
            let active = parity(&mut b, [full, partial].into_iter());
            let input = b.slice(b.input(25 + usize::from(word)), 8 * byte, 8);
            let bits: [Bit; 8] = std::array::from_fn(|i| b.and_bits(active, input.bit(i as u8)));
            let masked = b.pack_bits(&bits);
            let start = b.and_bits(current, byte_selector.bit(byte));
            let pad = b.pack_bits(&[start]);
            let padded = b.xor(masked, pad);
            let positioned = b.rotate_left(padded, 8 * u32::from(byte));
            packed = b.xor(packed, positioned);
        }
        if word == 16 {
            packed = b.xor(packed, Word::constant(1 << 63));
        }
        state[usize::from(word)] = b.xor(state[usize::from(word)], packed);
    }
    let outputs = b.call(Word::constant(u64::from(target)), &state, 25);
    b.finish(&outputs[..4])
}
