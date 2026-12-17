//! Concrete compression kernels for precompiles without integer multiplication.
//! Numeric 32-bit words are packed in pairs, the earlier word in the low half.
//! Byte parsing, padding, gas and memory ports belong to the precompile driver.
use crate::dsl::{Bit, Builder, Definition, Word};

fn unpack32(builder: &mut Builder, first: usize, count: usize) -> Vec<Word> {
    (0..count)
        .map(|i| builder.slice(builder.input(first + i / 2), 32 * (i % 2) as u8, 32))
        .collect()
}

fn pack32(builder: &mut Builder, words: &[Word]) -> Vec<Word> {
    words
        .chunks(2)
        .map(|pair| {
            let high = pair.get(1).copied().unwrap_or(Word::constant(0));
            let high = builder.rotate_left(high, 32);
            builder.xor(pair[0], high)
        })
        .collect()
}

fn add32(builder: &mut Builder, a: Word, c: Word) -> Word {
    builder.wrapping_add32(a, c)
}

fn sum32(builder: &mut Builder, words: &[Word]) -> Word {
    words
        .iter()
        .copied()
        .reduce(|sum, x| add32(builder, sum, x))
        .unwrap_or(Word::constant(0))
}

fn xor(builder: &mut Builder, words: &[Word]) -> Word {
    words
        .iter()
        .copied()
        .fold(Word::constant(0), |sum, x| builder.xor(sum, x))
}

fn and32(builder: &mut Builder, a: Word, c: Word) -> Word {
    let bits: [Bit; 32] = std::array::from_fn(|i| builder.and_bits(a.bit(i as u8), c.bit(i as u8)));
    builder.pack_bits(&bits)
}

fn rotate32(builder: &mut Builder, a: Word, right: usize) -> Word {
    let bits: [Bit; 32] = std::array::from_fn(|i| a.bit(((i + right) % 32) as u8));
    builder.pack_bits(&bits)
}

/// z XOR (x AND (y XOR z)). One Boolean product per bit.
fn choose32(builder: &mut Builder, x: Word, y: Word, z: Word) -> Word {
    let difference = builder.xor(y, z);
    let selected = and32(builder, x, difference);
    builder.xor(z, selected)
}

/// x XOR ((x XOR y) AND (x XOR z)). One Boolean product per bit.
fn majority32(builder: &mut Builder, x: Word, y: Word, z: Word) -> Word {
    let xy = builder.xor(x, y);
    let xz = builder.xor(x, z);
    let selected = and32(builder, xy, xz);
    builder.xor(x, selected)
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// FIPS 180-4 compression, including the message schedule and feed-forward.
/// Inputs are four packed state words followed by eight packed message words.
/// The result is four packed state words. Each addition wraps modulo 2^32.
pub fn sha256_compress() -> Definition {
    let mut builder = Builder::new(12);
    let initial = unpack32(&mut builder, 0, 8);
    let mut schedule = unpack32(&mut builder, 4, 16);
    for i in 16..64 {
        let a = schedule[i - 15];
        let c = schedule[i - 2];
        let r0 = rotate32(&mut builder, a, 7);
        let r1 = rotate32(&mut builder, a, 18);
        let r2 = builder.slice(a, 3, 29);
        let s0 = xor(&mut builder, &[r0, r1, r2]);
        let r0 = rotate32(&mut builder, c, 17);
        let r1 = rotate32(&mut builder, c, 19);
        let r2 = builder.slice(c, 10, 22);
        let s1 = xor(&mut builder, &[r0, r1, r2]);
        let next = sum32(&mut builder, &[schedule[i - 16], s0, schedule[i - 7], s1]);
        schedule.push(next);
    }
    let mut state: [Word; 8] = std::array::from_fn(|i| initial[i]);
    for i in 0..64 {
        // FIPS working words a through h, in specification order.
        let [a, b, c, d, e, f, g, h] = state;
        let r0 = rotate32(&mut builder, e, 6);
        let r1 = rotate32(&mut builder, e, 11);
        let r2 = rotate32(&mut builder, e, 25);
        let sigma1 = xor(&mut builder, &[r0, r1, r2]);
        let choice = choose32(&mut builder, e, f, g);
        let t1 = sum32(
            &mut builder,
            &[
                h,
                sigma1,
                choice,
                Word::constant(u64::from(SHA256_K[i])),
                schedule[i],
            ],
        );
        let r0 = rotate32(&mut builder, a, 2);
        let r1 = rotate32(&mut builder, a, 13);
        let r2 = rotate32(&mut builder, a, 22);
        let sigma0 = xor(&mut builder, &[r0, r1, r2]);
        let majority = majority32(&mut builder, a, b, c);
        let t2 = add32(&mut builder, sigma0, majority);
        let next_a = add32(&mut builder, t1, t2);
        let next_e = add32(&mut builder, d, t1);
        state = [next_a, a, b, c, next_e, e, f, g];
    }
    let output: Vec<_> = (0..8)
        .map(|i| add32(&mut builder, initial[i], state[i]))
        .collect();
    let packed = pack32(&mut builder, &output);
    builder.finish(&packed)
}

pub fn definitions() -> Vec<(&'static str, Definition)> {
    vec![("sha256_compress", sha256_compress())]
}
