//! Unsigned N × N → 2N multiplication. Each partial product row emits one
//! low bit. The remaining accumulator is bounded by the multiplicand.
use super::super::{
    primitives::{shift_down, split},
    *,
};
use uint::{Storage, Width};

/// Compute a full-width product with a single pure advice call for discovery.
#[scoped]
pub fn mul(b: &mut Builder, x: AffineUN, y: AffineUN) -> AffineUN {
    validate(b, x, y);
    let [v] = product::apply(b, [x, y]);
    let p = b.to_wtns(v);
    constrain(b, x, y, p);
    p
}

/// Constrain a supplied 2N-bit result without allocating a second product.
#[scoped]
pub fn assert_mul(b: &mut Builder, x: AffineUN, y: AffineUN, p: AffineUN) {
    validate(b, x, y);
    b.validate(p);
    assert_eq!(p.bits(), 2 * x.bits(), "expected a full-width product");
    constrain(b, x, y, p);
}

fn validate<C: Config>(b: &Builder<C>, x: AffineUN, y: AffineUN) {
    b.equal(x, y);
    assert!(
        x.bits() <= uint::MAX_BITS / 2,
        "product exceeds U<N> capacity"
    );
}

fn constrain<C: Config>(b: &mut Builder<C>, x: AffineUN, y: AffineUN, p: AffineUN) {
    let n = x.bits();
    if (3..=64).contains(&n) {
        let (a, d) = b.apply(factors, (x, y));
        let rows = b.and(a, d);
        let [states] = accumulators::apply(b, [x, y]);
        let states = b.to_wtns(states);
        let (a, d, c) = b.apply(checks, (rows, states, p));
        b.assert_and(a, d, c);
    } else {
        separate_rows(b, x, y, p);
    }
}

// The return width is inferred from the specialized advice signature.
fn full_product<const N: usize, const P: usize>(x: U<N>, y: U<N>) -> U<P>
where
    Width<N>: Storage,
    Width<P>: Storage,
{
    let mut dst = Width::<P>::zero();
    let out = dst.as_mut();
    let (a, b) = (x.words(), y.words());
    for (i, &u) in a.as_ref().iter().enumerate() {
        let mut carry = 0;
        for (j, &v) in b.as_ref().iter().enumerate() {
            let t = u as u128 * v as u128 + out[i + j] as u128 + carry;
            out[i + j] = t as u64;
            carry = t >> 64;
        }
        if let Some(top) = out.get_mut(i + b.as_ref().len()) {
            *top = carry as u64;
        }
    }
    U::from_words(dst)
}

#[doc(hidden)]
#[advice(pure)]
pub fn product<const N: usize>(x: U<N>, y: U<N>) -> U<{ 2 * N }> {
    full_product(x, y)
}

// Packed path. Each run has at most 65 bits, so even at bit offset 63
// it spans at most two machine words. Runs are written once into zeros.
fn put(dst: &mut [u64], at: usize, bits: usize, value: u128) {
    let (i, k) = (at / 64, at % 64);
    let v = (value & ((1u128 << bits) - 1)) << k;
    dst[i] |= v as u64;
    if k + bits > 64 {
        dst[i + 1] |= (v >> 64) as u64;
    }
}

fn get(src: &[u64], at: usize, bits: usize) -> u128 {
    let (i, k) = (at / 64, at % 64);
    let mut v = (src[i] as u128) >> k;
    if k + bits > 64 {
        v |= (src[i + 1] as u128) << (64 - k);
    }
    v & ((1u128 << bits) - 1)
}

fn packed<const R: usize>(write: impl FnOnce(&mut [u64])) -> U<R>
where
    Width<R>: Storage,
{
    let mut words = Width::<R>::zero();
    write(words.as_mut());
    U::from_words(words)
}

#[doc(hidden)]
#[affine]
pub fn factors<const N: usize>(x: U<N>, y: U<N>) -> (U<{ N * N }>, U<{ N * N }>) {
    let a = x.words().as_ref()[0] as u128;
    let b = y.words().as_ref()[0];
    (
        packed(|out| {
            for i in 0..N {
                put(out, i * N, N, a);
            }
        }),
        packed(|out| {
            for i in 0..N {
                put(out, i * N, N, 0u128.wrapping_sub(((b >> i) & 1) as u128));
            }
        }),
    )
}

#[doc(hidden)]
#[advice(pure)]
pub fn accumulators<const N: usize>(x: U<N>, y: U<N>) -> U<{ N * (N - 2) }> {
    let a = x.words().as_ref()[0] as u128;
    let b = y.words().as_ref()[0] as u128;
    packed(|out| {
        for i in 2..N {
            let state = (a * (b & ((1u128 << i) - 1))) >> i;
            put(out, (i - 2) * N, N, state);
        }
    })
}

// A_i + row_i = p[i] + 2 A_{i+1}. XOR with this claimed sum recovers
// the incoming carries. The shifted majority equation pins carry 0 to zero
// and checks the last carry too. 1 + (N-1)(N+1) = N² equations.
#[doc(hidden)]
#[affine]
pub fn checks<const R: usize, const S: usize, const P: usize>(
    rows: U<R>,
    states: U<S>,
    product: U<P>,
) -> (U<R>, U<R>, U<R>) {
    let n = P / 2;
    let (rows, states, p) = (rows.words(), states.words(), product.words());
    let (rows, states, p) = (rows.as_ref(), states.as_ref(), p.as_ref());
    let [mut a, mut b, mut c] = [Width::<R>::zero(); 3];
    let first = get(rows, 0, n);
    put(c.as_mut(), 0, 1, first ^ p[0] as u128);
    let mut prev = first >> 1;
    for i in 1..n {
        let row = get(rows, i * n, n);
        let next = if i + 1 == n {
            get(p, n, n)
        } else {
            get(states, (i - 1) * n, n)
        };
        let carry = prev ^ row ^ (next << 1) ^ get(p, i, 1);
        let at = 1 + (i - 1) * (n + 1);
        put(a.as_mut(), at, n + 1, (prev ^ carry) << 1);
        put(b.as_mut(), at, n + 1, (row ^ carry) << 1);
        put(c.as_mut(), at, n + 1, carry ^ (carry << 1));
        prev = next;
    }
    (U::from_words(a), U::from_words(b), U::from_words(c))
}

// Separate rows avoid requiring U<N²> for wide integers. They also cover
// one- and two-bit operands, which need no intermediate accumulator.
fn separate_rows<C: Config>(b: &mut Builder<C>, x: AffineUN, y: AffineUN, p: AffineUN) {
    let n = x.bits();
    let (lo, hi) = b.apply(split, (p, n));
    if n == 1 {
        b.assert_and(x, y, lo);
        let zero = b.constant(1, &[0]);
        b.assert_and(zero, zero, hi);
        return;
    }
    let select = b.apply(super::shift::broadcast, (y, 0, n));
    let first = b.and(x, select);
    let bit = b.apply(bit_at, (lo, 0));
    let first_bit = b.apply(bit_at, (first, 0));
    b.assert_and(first_bit, first_bit, bit);
    let mut prev = b.apply(shift_down, (first, 1));
    for i in 1..n {
        let select = b.apply(super::shift::broadcast, (y, i, n));
        let row = b.and(x, select);
        let next = if i + 1 == n {
            hi
        } else {
            let [v] = advance::apply(b, [prev, row]);
            b.to_wtns(v)
        };
        let bit = b.apply(bit_at, (lo, i));
        let (a, d, c) = b.apply(row_terms, (prev, row, next, bit, n + 1));
        b.assert_and(a, d, c);
        prev = next;
    }
}

#[doc(hidden)]
#[affine]
pub fn bit_at<const N: usize>(x: U<N>, #[constant] index: usize) -> U<1> {
    (x >> index).low::<1>()
}

#[doc(hidden)]
#[advice(pure)]
pub fn advance<const N: usize>(a: U<N>, row: U<N>) -> U<N> {
    // Halve before adding so the high carry survives N-bit arithmetic.
    (a >> 1) + (row >> 1) + (a & row).low::<1>().extend::<N>()
}

#[doc(hidden)]
#[affine]
pub fn row_terms<const N: usize, const M: usize>(
    prev: U<N>,
    row: U<N>,
    next: U<N>,
    bit: U<1>,
) -> (U<M>, U<M>, U<M>) {
    let a = prev.extend::<M>();
    let b = row.extend::<M>();
    let carry = a ^ b ^ (next.extend::<M>() << 1) ^ bit.extend::<M>();
    ((a ^ carry) << 1, (b ^ carry) << 1, carry ^ (carry << 1))
}
