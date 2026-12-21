use rcs::dsl::build::primitives::*;
use rcs::dsl::build::*;

// The same bundle can be linked by any program implementing Call.
component_registry!(pub CALLS: [branch, leaf]);

/// This library calls components with one word in and one word out.
pub trait Call: Config + Sized {
    fn call(&self, b: &mut Builder<Self>, target: AffineUN, args: [AffineUN; 1]) -> [AffineUN; 1];
    fn receive(
        &self,
        b: &mut Builder<Self>,
        id: AffineUN,
        args: [AffineUN; 1],
        results: [AffineUN; 1],
    );
}

pub trait Log {
    fn append(&mut self, value: u64) -> u64;
}

impl<T: std::ops::DerefMut<Target: Log>> Log for T {
    fn append(&mut self, value: u64) -> u64 {
        self.deref_mut().append(value)
    }
}

#[advice(stateful)]
pub fn append<T: Log>(state: &mut T, value: u64) -> u64 {
    state.append(value)
}

#[advice(pure)]
pub fn double(x: &u64) -> u64 {
    x.wrapping_mul(2)
}

#[component(inputs=[6])]
pub fn leaf<C: Call>(cfg: &C, b: &mut Builder<C>) {
    let x = b.input(0);
    let [index] = append::apply(b, [x]);
    cfg.receive(b, id!(leaf), [x], [index]);
}

#[component(inputs=[6])]
pub fn branch<C: Call>(cfg: &C, b: &mut Builder<C>) {
    let x = b.input(0);
    let [twice] = double::apply(b, [x]);
    let shifted = b.apply(shift_up, (x, 1));
    b.assert_and(shifted, shifted, twice);
    let [a] = cfg.call(b, id!(leaf), [twice]);
    let [c] = cfg.call(b, id!(leaf), [twice]);
    let sum = b.apply(xor, (a, c));
    cfg.receive(b, id!(branch), [x], [sum]);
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
pub fn pair<const N: usize>(x: U<N>) -> [U<N>; 2] {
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
