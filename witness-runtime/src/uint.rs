//! Fixed-width native integers for generated functions. N is log2(bits).
use std::ops::*;

pub struct Width<const N: usize>;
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

macro_rules! small {
    ($n:literal,$t:ty,$pack:expr) => {
        impl Storage for Width<$n> {
            type Repr = $t;
            type Words = [u64; 1];
            #[inline(always)]
            fn pack([v]: Self::Words) -> $t {
                ($pack)(v)
            }
            #[inline(always)]
            fn unpack(v: $t) -> Self::Words {
                [v as u64]
            }
            #[inline(always)]
            fn zero() -> Self::Words {
                [0]
            }
        }
    };
}
small!(0, bool, |x: u64| x & 1 != 0);
small!(1, u8, |x: u64| x as u8 & 3);
small!(2, u8, |x: u64| x as u8 & 15);
small!(3, u8, |x: u64| x as u8);
small!(4, u16, |x: u64| x as u16);
small!(5, u32, |x: u64| x as u32);
small!(6, u64, |x: u64| x);
impl Storage for Width<7> {
    type Repr = u128;
    type Words = [u64; 2];
    #[inline(always)]
    fn pack([a, b]: Self::Words) -> u128 {
        a as u128 | ((b as u128) << 64)
    }
    #[inline(always)]
    fn unpack(v: u128) -> Self::Words {
        [v as u64, (v >> 64) as u64]
    }
    #[inline(always)]
    fn zero() -> Self::Words {
        [0; 2]
    }
}
macro_rules! wide {
    ($($n:literal),*) => {$(
        impl Storage for Width<$n> {
            type Words=[u64;1<<($n-6)];
            type Repr=Self::Words;
            #[inline(always)] fn pack(w:Self::Words)->Self::Repr {w}
            #[inline(always)] fn unpack(v:Self::Repr)->Self::Words {v}
            #[inline(always)] fn zero()->Self::Words {[0;1<<($n-6)]}
        }
    )*};
}
wide!(8, 9, 10, 11, 12, 13, 14, 15, 16);
pub const MAX_N: usize = 16;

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
        1 << N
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
        assert_eq!(M + 1, N);
        self.resize()
    }
    #[inline(always)]
    pub fn high<const M: usize>(self) -> U<M>
    where
        Width<M>: Storage,
    {
        assert_eq!(M + 1, N);
        (self >> (1 << M)).resize()
    }
    #[inline(always)]
    pub fn concat<const M: usize>(self, hi: Self) -> U<M>
    where
        Width<M>: Storage,
    {
        assert_eq!(M, N + 1);
        self.resize::<M>() | (hi.resize::<M>() << (1 << N))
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
