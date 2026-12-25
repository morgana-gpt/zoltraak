//! State capabilities and records shared by generated WG1 and its caller.

use crate::{
    U,
    uint::{Storage, Width},
};

/// Only the definition-site adapter needs to name the user codec.
#[doc(hidden)]
pub trait StaticWords {
    fn words(&self) -> &[u64];
    const WORDS: usize;
    #[inline(always)]
    fn read<T: AdviceValue>(&self) -> T {
        const {
            assert!(Self::WORDS == T::BITS.div_ceil(64));
        }
        T::decode(self.words())
    }
}
impl StaticWords for u64 {
    const WORDS: usize = 1;
    fn words(&self) -> &[u64] {
        std::slice::from_ref(self)
    }
}
impl<const N: usize> StaticWords for [u64; N] {
    const WORDS: usize = N;
    fn words(&self) -> &[u64] {
        &self[..]
    }
}
impl<const N: usize> StaticWords for &[u64; N] {
    const WORDS: usize = N;
    fn words(&self) -> &[u64] {
        &self[..]
    }
}

/// A single advice lane of N bits. Words are ordered least significant first.
/// Implementations must preserve all logical bits and zero any unused high bits.
pub trait AdviceValue: Sized {
    const BITS: usize;
    /// True when encode overwrites every word without reading its prior value.
    /// Custom encoders receive a zeroed slice by default.
    const WRITES_ALL: bool = false;
    fn decode(words: &[u64]) -> Self;
    fn encode(self, words: &mut [u64]);
}

/// A program-defined key. Once published, its target must stay unchanged
/// for all later WG1 tasklets and WG2 readers of the same execution.
pub trait Persistent<T>: AdviceValue {
    type State;
    fn resolve<'a>(&self, state: &'a Self::State) -> &'a T;
}

/// Keep the key namespace alive alongside all records that refer to it.
#[derive(Debug, PartialEq, Eq)]
pub struct Frozen<S, R = Vec<Instance>> {
    state: S,
    records: R,
}
impl<S, R> Frozen<S, R> {
    pub fn new(state: S, records: R) -> Self {
        Self { state, records }
    }
    pub fn state(&self) -> &S {
        &self.state
    }
    pub fn into_parts(self) -> (S, R) {
        (self.state, self.records)
    }
}
impl<S, R> std::ops::Deref for Frozen<S, R> {
    type Target = R;
    fn deref(&self) -> &R {
        &self.records
    }
}

fn check_length<T: AdviceValue>(words: &[u64]) -> usize {
    assert!(
        (1..=crate::uint::MAX_BITS).contains(&T::BITS),
        "invalid advice bit width"
    );
    let bits = T::BITS;
    assert_eq!(words.len(), bits.div_ceil(64), "wrong advice limb count");
    bits
}

#[doc(hidden)]
#[inline(always)]
pub fn decode<T: AdviceValue>(words: &[u64]) -> T {
    let bits = check_length::<T>(words);
    if bits < 64 {
        T::decode(&[words[0] & ((1u64 << bits) - 1)])
    } else if bits % 64 != 0 && words[bits / 64] >> (bits % 64) != 0 {
        decode_padded::<T>(words)
    } else {
        T::decode(words)
    }
}
// Generated callers supply canonical limbs. Keep the bounded scratch for
// malformed external inputs off the normal call path.
#[cold]
#[inline(never)]
fn decode_padded<T: AdviceValue>(words: &[u64]) -> T {
    let mut scratch = [0; crate::uint::MAX_BITS / 64];
    let dst = &mut scratch[..words.len()];
    dst.copy_from_slice(words);
    dst[T::BITS / 64] &= (1 << (T::BITS % 64)) - 1;
    T::decode(dst)
}
#[doc(hidden)]
#[inline(always)]
pub fn encode<T: AdviceValue>(value: T, words: &mut [u64]) {
    check_length::<T>(words);
    encode_generated(value, words);
}

/// Generated output arrays have exactly ceil(T::BITS/64) limbs. Padding
/// depends on the user codec and must still be checked after the write.
#[doc(hidden)]
#[inline(always)]
pub fn encode_generated<T: AdviceValue>(value: T, words: &mut [u64]) {
    debug_assert_eq!(words.len(), T::BITS.div_ceil(64));
    value.encode(words);
    let bits = T::BITS;
    assert!(
        bits % 64 == 0 || words[bits / 64] >> (bits % 64) == 0,
        "nonzero advice padding"
    );
}

macro_rules! scalar {
    ($($t:ty),*) => {$(
        impl AdviceValue for $t {
            const BITS:usize=<$t>::BITS as usize;
            const WRITES_ALL: bool = true;
            #[inline(always)]
            fn decode(words:&[u64])->Self {words[0] as Self}
            #[inline(always)]
            fn encode(self,words:&mut [u64]) {words[0]=self as u64;}
        }
    )*};
}
scalar!(u8, u16, u32, u64);
impl AdviceValue for bool {
    const BITS: usize = 1;
    const WRITES_ALL: bool = true;
    fn decode(words: &[u64]) -> Self {
        words[0] != 0
    }
    fn encode(self, words: &mut [u64]) {
        words[0] = self as u64;
    }
}
impl AdviceValue for u128 {
    const BITS: usize = 128;
    const WRITES_ALL: bool = true;
    fn decode(words: &[u64]) -> Self {
        words[0] as u128 | ((words[1] as u128) << 64)
    }
    fn encode(self, words: &mut [u64]) {
        words.copy_from_slice(&[self as u64, (self >> 64) as u64]);
    }
}
impl<const N: usize> AdviceValue for U<N>
where
    Width<N>: Storage,
{
    const BITS: usize = N;
    const WRITES_ALL: bool = true;
    #[inline(always)]
    fn decode(words: &[u64]) -> Self {
        let mut limbs = Width::<N>::zero();
        limbs.as_mut().copy_from_slice(words);
        Self::from_words(limbs)
    }
    #[inline(always)]
    fn encode(self, words: &mut [u64]) {
        words.copy_from_slice(self.words().as_ref());
    }
}

/// Used in a const block by the generated witness crate's id! macro.
pub const fn component_id(table: &[(&str, usize)], symbol: &str) -> usize {
    let key = symbol.as_bytes();
    let mut i = 0;
    while i < table.len() {
        let (name, id) = table[i];
        let candidate = name.as_bytes();
        if candidate.len() == key.len() {
            let mut j = 0;
            while j < key.len() && candidate[j] == key[j] {
                j += 1;
            }
            if j == key.len() {
                return id;
            }
        }
        i += 1;
    }
    panic!("component is absent from the generated witness registry")
}

/// Enqueue a worker with no reply. Synchronous calls use the generated dispatcher.
pub trait SpawnExt<const N: usize>
where
    Width<N>: Storage,
{
    fn spawn(&mut self, target: U<N>, inputs: &[u64]);
}

#[doc(hidden)]
pub struct Execution<'a, S> {
    pub state: &'a mut S,
    pub pending: std::collections::VecDeque<(usize, Vec<u64>)>,
}
impl<S> AsMut<S> for Execution<'_, S> {
    fn as_mut(&mut self) -> &mut S {
        self.state
    }
}
impl<S: AsRef<T>, T> AsRef<T> for Execution<'_, S> {
    fn as_ref(&self) -> &T {
        self.state.as_ref()
    }
}
impl<S: Extend<T>, T> Extend<T> for Execution<'_, S> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.state.extend(iter)
    }
}
impl<const N: usize, S> SpawnExt<N> for Execution<'_, S>
where
    Width<N>: Storage,
{
    fn spawn(&mut self, target: U<N>, inputs: &[u64]) {
        const {
            assert!(N <= 64);
        }
        let id = usize::try_from(target.words().as_ref()[0]).unwrap();
        self.pending.push_back((id, inputs.to_vec()));
    }
}

/// One frame per instance, containing only inputs and stateful advice.
#[derive(Debug, PartialEq, Eq)]
pub struct Instance {
    pub component: usize,
    split: usize,
    words: Box<[u64]>,
}

/// Synchronous WG1 emits a completed call before returning to its parent.
pub trait RecordSink {
    fn record(&mut self, component: usize, inputs: &[u64], advice: &[u64]);
}

impl RecordSink for Vec<Instance> {
    fn record(&mut self, component: usize, inputs: &[u64], advice: &[u64]) {
        self.push(Instance::new(component, inputs, advice));
    }
}

impl Instance {
    pub fn new(component: usize, inputs: &[u64], advice: &[u64]) -> Self {
        let split = inputs.len();
        let mut words = vec![0; split.checked_add(advice.len()).unwrap()].into_boxed_slice();
        words[..split].copy_from_slice(inputs);
        words[split..].copy_from_slice(advice);
        Self {
            component,
            split,
            words,
        }
    }
    pub fn inputs(&self) -> &[u64] {
        &self.words[..self.split]
    }
    pub fn inputs_mut(&mut self) -> &mut [u64] {
        &mut self.words[..self.split]
    }
    pub fn advice(&self) -> &[u64] {
        &self.words[self.split..]
    }
}
