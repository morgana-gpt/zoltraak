//! Fixed-width native integers for generated functions. N is the bit count.
use std::ops::*;

pub const MAX_BITS: usize = 65_536;
pub struct Width<const N: usize>;

mod native {
    use super::{Limbs, MAX_BITS};

    // A tag of zero selects the limb array. Other tags are scalar widths.
    pub const fn scalar(bits: usize) -> usize {
        assert!(bits > 0 && bits <= MAX_BITS, "invalid U<N> width");
        match bits {
            1 => 1,
            2..=8 => 8,
            9..=128 => bits.next_power_of_two(),
            _ => 0,
        }
    }

    pub const SCALAR<const N: usize>: usize = scalar(N);
    pub const WORDS<const N: usize>: usize = N.div_ceil(64);
    pub type LayoutFor<const N: usize> =
        Layout<{ std::gca!(SCALAR::<N>) }, { std::gca!(WORDS::<N>) }>;

    pub struct Layout<const SCALAR: usize, const WORDS: usize>;
    pub trait Representation {
        type Repr: Limbs;
    }
    impl<const L: usize> Representation for Layout<0, L> {
        type Repr = [u64; L];
    }
    macro_rules! scalar_layouts {
        ($($bits:literal => $ty:ty),*) => {$(
            impl Representation for Layout<$bits, { ($bits as usize).div_ceil(64) }> {
                type Repr = $ty;
            }
        )*};
    }
    scalar_layouts!(1 => bool, 8 => u8, 16 => u16, 32 => u32, 64 => u64, 128 => u128);
}

pub trait Storage {
    type Repr: Copy + Eq + std::fmt::Debug;
    type Words: AsRef<[u64]> + AsMut<[u64]> + Copy;
    fn pack(words: Self::Words) -> Self::Repr;
    fn unpack(value: Self::Repr) -> Self::Words;
    fn zero() -> Self::Words;
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct U<const N: usize>(<Width<N> as Storage>::Repr)
where
    Width<N>: Storage;

/// Conversion is shared by every width using the same machine representation.
#[doc(hidden)]
pub trait Limbs: Copy + Eq + std::fmt::Debug {
    type Words: AsRef<[u64]> + AsMut<[u64]> + Copy;
    fn pack(words: Self::Words) -> Self;
    fn unpack(self) -> Self::Words;
    fn zero() -> Self::Words;
}

macro_rules! scalar {
    ($t:ty, $pack:expr) => {
        impl Limbs for $t {
            type Words = [u64; 1];
            #[inline(always)]
            fn pack([v]: Self::Words) -> Self {
                ($pack)(v)
            }
            #[inline(always)]
            fn unpack(self) -> Self::Words {
                [self as u64]
            }
            #[inline(always)]
            fn zero() -> Self::Words {
                [0]
            }
        }
    };
}
scalar!(bool, |x| x != 0);
scalar!(u8, |x| x as u8);
scalar!(u16, |x| x as u16);
scalar!(u32, |x| x as u32);
scalar!(u64, |x| x);
impl Limbs for u128 {
    type Words = [u64; 2];
    #[inline(always)]
    fn pack([a, b]: Self::Words) -> Self {
        a as u128 | ((b as u128) << 64)
    }
    #[inline(always)]
    fn unpack(self) -> Self::Words {
        [self as u64, (self >> 64) as u64]
    }
    #[inline(always)]
    fn zero() -> Self::Words {
        [0; 2]
    }
}
impl<const L: usize> Limbs for [u64; L] {
    type Words = Self;
    #[inline(always)]
    fn pack(words: Self) -> Self {
        words
    }
    #[inline(always)]
    fn unpack(self) -> Self {
        self
    }
    #[inline(always)]
    fn zero() -> Self {
        [0; L]
    }
}

impl<const N: usize> Storage for Width<N>
where
    native::LayoutFor<N>: native::Representation,
{
    type Repr = <native::LayoutFor<N> as native::Representation>::Repr;
    type Words = <Self::Repr as Limbs>::Words;

    #[inline(always)]
    fn pack(mut words: Self::Words) -> Self::Repr {
        if N % 64 != 0 {
            words.as_mut()[N / 64] &= (1u64 << (N % 64)) - 1;
        }
        Self::Repr::pack(words)
    }
    #[inline(always)]
    fn unpack(value: Self::Repr) -> Self::Words {
        value.unpack()
    }
    #[inline(always)]
    fn zero() -> Self::Words {
        Self::Repr::zero()
    }
}

impl<const N: usize> U<N>
where
    Width<N>: Storage,
{
    #[inline(always)]
    pub fn from_words(words: <Width<N> as Storage>::Words) -> Self {
        Self(Width::<N>::pack(words))
    }
    #[inline(always)]
    pub fn words(self) -> <Width<N> as Storage>::Words {
        Width::<N>::unpack(self.0)
    }
    pub const fn bits(self) -> usize {
        N
    }
    #[inline(always)]
    pub fn bit(self, i: usize) -> bool {
        assert!(i < self.bits());
        self.words().as_ref()[i / 64] >> (i % 64) & 1 != 0
    }
    #[inline(always)]
    fn resize<const M: usize>(self) -> U<M>
    where
        Width<M>: Storage,
    {
        let mut dst = Width::<M>::zero();
        let src = self.words();
        let count = src.as_ref().len().min(dst.as_ref().len());
        dst.as_mut()[..count].copy_from_slice(&src.as_ref()[..count]);
        U::<M>::from_words(dst)
    }
    #[inline(always)]
    pub fn low<const M: usize>(self) -> U<M>
    where
        Width<M>: Storage,
    {
        assert!(M <= N);
        self.resize()
    }
    #[inline(always)]
    pub fn high<const M: usize>(self) -> U<M>
    where
        Width<M>: Storage,
    {
        assert!(M <= N);
        (self >> (N - M)).resize()
    }
    #[inline(always)]
    pub fn concat<const H: usize, const M: usize>(self, hi: U<H>) -> U<M>
    where
        Width<H>: Storage,
        Width<M>: Storage,
    {
        assert_eq!(M, N + H);
        self.resize::<M>() | (hi.resize::<M>() << N)
    }
    #[inline(always)]
    pub fn extend<const M: usize>(self) -> U<M>
    where
        Width<M>: Storage,
    {
        assert!(M >= N);
        self.resize()
    }
    #[inline(always)]
    fn shift(self, k: usize, left: bool) -> Self {
        let mut out = Width::<N>::zero();
        if k < self.bits() {
            let a = self.words();
            let src = a.as_ref();
            let (q, r) = (k / 64, k % 64);
            for i in 0..src.len() - q {
                if left {
                    out.as_mut()[i + q] = (src[i] << r)
                        | if r != 0 && i > 0 {
                            src[i - 1] >> (64 - r)
                        } else {
                            0
                        };
                } else {
                    out.as_mut()[i] = (src[i + q] >> r)
                        | if r != 0 && i + q + 1 < src.len() {
                            src[i + q + 1] << (64 - r)
                        } else {
                            0
                        };
                }
            }
        }
        Self::from_words(out)
    }
}
macro_rules! op {
    ($trait:ident,$fn:ident,$body:expr) => {
        impl<const N: usize> $trait for U<N>
        where
            Width<N>: Storage,
        {
            type Output = Self;
            #[inline(always)]
            fn $fn(self, rhs: Self) -> Self {
                let mut a = self.words();
                let b = rhs.words();
                let mut carry = false;
                for (x, &y) in a.as_mut().iter_mut().zip(b.as_ref()) {
                    *x = ($body)(*x, y, &mut carry);
                }
                Self::from_words(a)
            }
        }
    };
}
op!(BitXor, bitxor, |x, y, _| x ^ y);
op!(BitAnd, bitand, |x, y, _| x & y);
op!(BitOr, bitor, |x, y, _| x | y);
op!(Add, add, |x: u64, y, c: &mut bool| {
    let (v, k) = x.carrying_add(y, *c);
    *c = k;
    v
});
op!(Sub, sub, |x: u64, y, c: &mut bool| {
    let (v, k) = x.borrowing_sub(y, *c);
    *c = k;
    v
});
impl<const N: usize> Not for U<N>
where
    Width<N>: Storage,
{
    type Output = Self;
    #[inline(always)]
    fn not(self) -> Self {
        let mut a = self.words();
        for x in a.as_mut() {
            *x = !*x;
        }
        Self::from_words(a)
    }
}
impl<const N: usize> Shl<usize> for U<N>
where
    Width<N>: Storage,
{
    type Output = Self;
    #[inline(always)]
    fn shl(self, k: usize) -> Self {
        self.shift(k, true)
    }
}
impl<const N: usize> Shr<usize> for U<N>
where
    Width<N>: Storage,
{
    type Output = Self;
    #[inline(always)]
    fn shr(self, k: usize) -> Self {
        self.shift(k, false)
    }
}

/// Raw helpers see bytes in least-significant-first order on all targets.
#[inline(always)]
pub fn to_bytes<const B: usize>(words: &[u64]) -> [u8; B] {
    std::array::from_fn(|i| (words[i / 8] >> ((i % 8) * 8)) as u8)
}
#[inline(always)]
pub fn from_bytes<const W: usize>(bytes: &[u8]) -> [u64; W] {
    let mut words = [0; W];
    for (i, &b) in bytes.iter().enumerate() {
        words[i / 8] |= (b as u64) << ((i % 8) * 8);
    }
    words
}
