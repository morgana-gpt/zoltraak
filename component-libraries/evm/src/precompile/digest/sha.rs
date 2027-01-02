//! SHA-256 compression, FIPS 180-4 sections 4.1.2 and 6.2.
use super::*;

pub(crate) const IV: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sigma(b: &mut Builder<impl Config>, x: Wire, [i, j, k]: [usize; 3], small: bool) -> Wire {
    let left = ror(b, x, i);
    let mid = ror(b, x, j);
    let right = if small {
        b.apply(shift_down, (x, k))
    } else {
        ror(b, x, k)
    };
    xor3(b, left, mid, right)
}

#[scoped]
fn schedule(b: &mut Builder, x: Wire, y: Wire, z: Wire, w: Wire) -> Wire {
    let s0 = sigma(b, y, [7, 18, 3], true);
    let s1 = sigma(b, w, [17, 19, 10], true);
    sum(b, &[x, s0, z, s1])
}

#[scoped]
fn round(b: &mut Builder, state: [Wire; 8], input: Wire, constant: Wire) -> [Wire; 8] {
    let [a, x, c, d, e, f, g, h] = state;
    let ch = choose(b, e, f, g);
    // The majority is a when x and c disagree and x otherwise.
    let diff = b.apply(xor, (x, c));
    let maj = choose(b, diff, a, x);
    let s0 = sigma(b, a, [2, 13, 22], false);
    let s1 = sigma(b, e, [6, 11, 25], false);
    let t1 = sum(b, &[h, s1, ch, constant, input]);
    let t2 = word_sum(b, s0, maj);
    [word_sum(b, t1, t2), a, x, c, word_sum(b, d, t1), e, f, g]
}

#[component(wtns_inputs=crate::tail_only::<Compression>())]
pub fn compress(b: &mut Builder) {
    let Compression { state, block } = b.input_lanes(0);
    let original = unpack::<8>(b, state.untyped());
    let mut state = original;
    let mut w = unpack::<16>(b, block.untyped()).map(|v| b.apply(swap32, v));
    for (i, k) in K.into_iter().enumerate() {
        let j = i % 16;
        if i >= 16 {
            w[j] = schedule(b, w[j], w[(j + 1) % 16], w[(j + 9) % 16], w[(j + 14) % 16]);
        }
        let k = b.constant(32, &[k.into()]);
        state = round(b, state, w[j], k);
    }
    for (v, orig) in state.iter_mut().zip(original) {
        *v = word_sum(b, *v, orig);
    }
    let result = join_words(b, &state);
    TailOnly::receive(b).reply([result]);
}
