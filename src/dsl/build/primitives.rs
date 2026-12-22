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

#[affine(K > 0 && K < N)]
pub fn split<const N: usize, const K: usize>(x: U<N>) -> (U<K>, U<{ N - K }>) {
    (x.low(), x.high())
}

#[affine]
pub fn join<const N: usize, const M: usize>(lo: U<N>, hi: U<M>) -> U<{ N + M }> {
    lo.concat(hi)
}

#[affine(M >= N)]
pub fn zero_ext_high<const N: usize, const M: usize>(x: U<N>) -> U<M> {
    x.extend()
}

#[affine(M >= N)]
pub fn zero_ext_low<const N: usize, const M: usize>(x: U<N>) -> U<M> {
    x.extend::<M>() << (M - N)
}

/// Replicate the sign bit into the new high bits.
#[affine(M >= N)]
pub fn sign_ext_high<const N: usize, const M: usize>(x: U<N>) -> U<M> {
    if x.bit(N - 1) {
        !(!x).extend::<M>()
    } else {
        x.extend()
    }
}
