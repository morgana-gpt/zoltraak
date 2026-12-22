//! The cursor partitions a public list into locally verified signatures and
//! contiguous child proofs. The child verifier uses zero-based row addresses.
use rcs::dsl::build::{
    helpers::{checked_add, checked_sub},
    primitives::{shift_up, split, xor, zero_ext_high},
    *,
};
use rcs::programs::ranges::*;
pub use xmss_program::*;

component_registry!(pub RECURSION: [...COMPONENTS, single, done, span, row, absorb, last_block]);

pub struct Target;
impl Program for Target {
    type Config = Xmss;
    type State = signature::Signature;
    type Inputs = [u64; 16];
    fn build() -> BuiltProgram {
        RECURSION.target(single::ID).build(&Xmss).unwrap()
    }
    fn inputs() -> Self::Inputs {
        [0; 16]
    }
}

type B<'a> = Builder<'a, Xmss>;
type Wire = AffineUN;

fn inputs<const N: usize>(b: &mut B) -> [Wire; N] {
    std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)))
}

fn word(b: &mut B, x: Wire) -> Wire {
    b.apply(zero_ext_high, (x, 64))
}

fn advance(b: &mut B, x: Wire) -> Wire {
    let one = b.constant(32, &[1]);
    checked_add(b, x, one)
}

fn cursor(b: &mut B, values: [Wire; 4], key: Wire) -> [Wire; 6] {
    let [n, start, ordinal, total] = values.map(|x| word(b, x));
    [b.constant(64, &[CURSOR]), n, start, ordinal, total, key]
}

fn claim(b: &mut B, address: Wire, [root, pp, message]: [Wire; 3]) {
    let tag = b.constant(64, &[2]);
    let address = word(b, address);
    b.right(&[tag, address, root, pp, message]);
}

#[component(unconstr_inputs = [32,32,32,32,256,128,128,256])]
pub fn single(b: &mut Builder<Xmss>) {
    let [n, start, ordinal, total, key, root, pp, message] = inputs(b);
    let before = cursor(b, [n, start, ordinal, total], key);
    b.right(&before);
    let next = advance(b, start);
    let after = cursor(b, [n, next, ordinal, total], key);
    b.left(&after);
    let data = [root, pp, message];
    claim(b, start, data);
    let [] = b.call_sync(id!(verify), &data, []);
}

#[component(unconstr_inputs = [32,32,256])]
pub fn done(b: &mut Builder<Xmss>) {
    let [n, total, key] = inputs(b);
    let end = cursor(b, [n, n, total, total], key);
    b.right(&end);
}

#[component(unconstr_inputs = [32,32,32,32,256,32])]
pub fn span(b: &mut Builder<Xmss>) {
    let [n, start, ordinal, total, key, end] = inputs(b);
    let before = cursor(b, [n, start, ordinal, total], key);
    b.right(&before);

    // A child must cover at least two rows and strictly fewer than its parent.
    let len = checked_sub(b, end, start);
    let two = b.constant(32, &[2]);
    checked_sub(b, len, two);
    checked_sub(b, n, end);
    let smaller = advance(b, len);
    checked_sub(b, n, smaller);

    let next = advance(b, ordinal);
    let after = cursor(b, [n, end, next, total], key);
    b.left(&after);
    let tag = b.constant(64, &[CHILD_INPUT]);
    let [start, end, ordinal] = [start, end, ordinal].map(|x| word(b, x));
    b.left(&[tag, start, end, ordinal, key]);
}

#[component(unconstr_inputs = [32,32,32,128,128,256])]
pub fn row(b: &mut Builder<Xmss>) {
    let [ordinal, local, address, root, pp, message] = inputs(b);
    claim(b, address, [root, pp, message]);
    let walk = b.constant(64, &[WALK]);
    let boundary = b.constant(64, &[BOUNDARY]);
    let ordinal = word(b, ordinal);
    let [i, addr] = [local, address].map(|x| word(b, x));
    b.right(&[walk, ordinal, i, addr]);
    let tag = b.constant(64, &[2]);
    b.left(&[boundary, ordinal, tag, i, root, pp, message]);
    let [next, addr] = [local, address].map(|x| advance(b, x)).map(|x| word(b, x));
    b.left(&[walk, ordinal, next, addr]);

    // Reuse the same data for the length-prefixed statement stream.
    let len = b.constant(64, &[10]);
    let [r0, r1] = lanes(b, root);
    let [p0, p1] = lanes(b, pp);
    let [m0, m1, m2, m3] = lanes(b, message);
    let values = [len, tag, i, r0, r1, p0, p1, m0, m1, m2, m3];
    let word = b.constant(64, &[WORD]);
    let mut from = position(b, i, 0);
    for (j, value) in values.into_iter().enumerate() {
        let to = if j + 1 == values.len() {
            position(b, next, 0)
        } else {
            position(b, i, j + 1)
        };
        b.left(&[word, ordinal, from, to, value]);
        from = to;
    }
}

fn position(b: &mut B, i: Wire, offset: usize) -> Wire {
    let base = b.constant(64, &[ROWS | offset as u64]);
    let index = b.apply(shift_up, (i, ROW_STRIDE.trailing_zeros() as usize));
    b.apply(xor, (base, index))
}

fn lanes<const N: usize>(b: &mut B, mut words: Wire) -> [Wire; N] {
    std::array::from_fn(|i| {
        if i + 1 == N {
            return words;
        }
        let (low, rest) = b.apply(split, (words, 64));
        words = rest;
        low
    })
}

// Each block consumes 17 consecutive word edges and the previous Keccak
// state. The last block releases just the digest to the recursive verifier.
#[component(unconstr_inputs = [64,1600,1152,1088])]
pub fn absorb(b: &mut Builder<Xmss>) {
    hash_block(b, false);
}

#[component(unconstr_inputs = [64,1600,1152,1088])]
pub fn last_block(b: &mut Builder<Xmss>) {
    hash_block(b, true);
}

fn hash_block(b: &mut B, last: bool) {
    use rcs::dsl::build::custom::keccak;
    let [child, state, positions, data] = inputs(b);
    let pos: [_; 18] = lanes(b, positions);
    let mut rate: [_; 17] = lanes(b, data);
    let hash = b.constant(64, &[HASH]);
    let word = b.constant(64, &[WORD]);
    let first = b.constant(64, &[0]);
    let done = b.constant(64, &[last as u64]);
    b.right(&[hash, child, first, pos[0], state]);
    for (i, value) in rate.iter().enumerate() {
        b.right(&[word, child, pos[i], pos[i + 1], *value]);
    }
    if last {
        let pad = b.constant(64, &[1 << 63]);
        rate[16] = b.apply(xor, (rate[16], pad));
    }
    let input = b.apply(encoding::absorb, (state, rate));
    let output = b.keccak_f(id!(keccak), input);
    let sent = if last {
        b.apply(split, (output, 256)).0
    } else {
        output
    };
    b.left(&[hash, child, done, pos[17], sent]);
    b.unconstr_return([output]);
}
