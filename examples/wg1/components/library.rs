use rcs::dsl::build::primitives::*;
use rcs::dsl::build::*;

/// An opaque 16-bit registry index. Only the dispatcher needs its encoding.
pub struct Target(u16);
impl AdviceValue for Target {
    const N: usize = u16::N;
    fn decode(words: &[u64]) -> Self {
        Self(u16::decode(words))
    }
    fn encode(self, words: &mut [u64]) {
        self.0.encode(words)
    }
}

pub trait Log {
    fn append(&mut self, value: u64) -> u64;
}

#[advice(stateful)]
pub fn visit<T: Spawn>(state: &mut T, target: T::ComponentId, value: U<6>) -> U<6> {
    let mut out = [0];
    state.spawn(target, &value.words(), &mut out);
    U::from_words(out)
}

#[advice(stateful)]
pub fn append<T: Log>(state: &mut T, value: u64) -> u64 {
    state.append(value)
}

#[advice(pure)]
pub fn double(x: &u64) -> u64 {
    x * 2
}

#[advice(pure)]
pub fn unused(_: u64) -> u64 {
    panic!("WG2 only")
}

#[component(inputs=[6])]
pub fn leaf(b: &mut Builder) {
    let x = b.input(0);
    let [index] = append::apply(b, [x]);
    b.outputs(&[index]);
}

#[component(inputs=[6])]
pub fn branch(b: &mut Builder) {
    let x = b.input(0);
    let [twice] = double::apply(b, [x]);
    let [a] = visit::apply(b, [id!(leaf), twice]);
    let [c] = visit::apply(b, [id!(leaf), twice]);
    let sum = b.apply(xor, (a, c));
    b.outputs(&[sum]);
}

#[component(inputs=[Target::N,6])]
pub fn root(b: &mut Builder) {
    let target = b.input(0);
    let x = b.input(1);
    let [unused_value] = unused::apply(b, [x]);
    b.left(42, &[unused_value]);
    let [r] = visit::apply(b, [target, x]);
    let [last] = append::apply(b, [r]);
    b.outputs(&[r, r, last]);
}

#[advice(stateful)]
pub fn wide<T>(state: &mut T, x: u128, y: bool) -> (u128, bool)
where
    T: Log,
{
    state.append(y as u64);
    (x, !y)
}

#[advice(stateful)]
pub fn tick<T: Log>(state: &mut T) {
    state.append(77);
}

#[advice(pure)]
pub fn pair(x: u16) -> [u16; 2] {
    [x, !x]
}

/// Return both lanes in the order selected at DSL build time.
#[affine]
pub fn reorder([lo, hi]: [u64; 2], #[constant] reverse: bool) -> (u64, u64) {
    if reverse { (hi, lo) } else { (lo, hi) }
}

#[component(inputs=[7,0,4])]
pub fn arithmetic(b: &mut Builder) {
    let (x, y, z) = (b.input(0), b.input(1), b.input(2));
    let [a, c] = pair::apply(b, [z]);
    let mask = b.and(a, c);
    let one = b.constant(7, &[1, 0]);
    let scaled = b.field_scale(x, rcs::E::new(3, 5));
    let p = b.field_mul(scaled, one);
    b.left(17, &[y, scaled, mask]);
    b.right(17, &[y, p, mask]);
    let u = b.apply(shift_up, (p, 63));
    let v = b.apply(shift_down, (p, 65));
    let w = b.apply(xor, (u, v));
    let (lo, hi) = b.apply(split, w);
    let (first, second) = b.apply(reorder, ([lo, hi], true));
    let rev = b.apply(join, (first, second));
    let [result, flag] = wide::apply(b, [rev, y]);
    tick::apply(b, []);
    let padded = b.apply(zero_ext_low, (z, 7));
    let neg = b.apply(not, z);
    b.outputs(&[result, flag, mask, padded, neg]);
}

/// The third input occupies the low 2^(N-M) bits.
#[affine]
pub fn overlay<const N: usize, const M: usize>(x: U<N>, y: U<M>, z: U<{ N - M }>) -> U<N> {
    x ^ y.extend::<N>() ^ z.extend::<N>()
}

#[affine]
pub fn reverse_bytes(input: &[u8], out: &mut [u8]) {
    for (dst, src) in out.iter_mut().zip(input.iter().rev()) {
        *dst = *src;
    }
}

#[component(inputs=[6,4,2])]
pub fn widths(b: &mut Builder) {
    let x = b.apply(overlay, (b.input(0), b.input(1), b.input(2)));
    let shifted = b.apply(shift_up, (x, 4));
    let reversed = b.apply(reverse_bytes, (shifted, 6));
    b.left(18, &[reversed]);
    b.right(18, &[reversed]);
    b.outputs(&[reversed]);
}
