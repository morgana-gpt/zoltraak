//! Width-polymorphic helpers use the same API as user-defined functions.
use super::{U, affine};

#[affine]
pub fn xor<const N: usize>(x: U<N>, y: U<N>) -> U<N> {
    x ^ y
}

#[affine]
pub fn not<const N: usize>(x: U<N>) -> U<N> {
    !x
}

#[affine]
pub fn shift_up<const N: usize>(x: U<N>, #[constant] k: usize) -> U<N> {
    x << k
}

#[affine]
pub fn shift_down<const N: usize>(x: U<N>, #[constant] k: usize) -> U<N> {
    x >> k
}

#[affine]
pub fn split<const N: usize>(x: U<N>) -> (U<{ N - 1 }>, U<{ N - 1 }>) {
    (x.low(), x.high())
}

#[affine]
pub fn join<const N: usize>(lo: U<N>, hi: U<N>) -> U<{ N + 1 }> {
    lo.concat(hi)
}

#[affine(M >= N)]
pub fn zero_ext_high<const N: usize, const M: usize>(x: U<N>) -> U<M> {
    x.extend()
}

#[affine(M >= N)]
pub fn zero_ext_low<const N: usize, const M: usize>(x: U<N>) -> U<M> {
    x.extend::<M>() << ((1usize << M) - (1usize << N))
}
