//! State capabilities and records shared by generated WG1 and its caller.

use crate::{
    U,
    uint::{Storage, Width},
};

/// A single advice lane of 2^N bits. Words are ordered least significant first.
/// Implementations must preserve all logical bits and zero any unused high bits.
pub trait AdviceValue: Sized {
    const N: usize;
    fn decode(words: &[u64]) -> Self;
    fn encode(self, words: &mut [u64]);
}

fn check<T: AdviceValue>(words: &[u64]) {
    assert!(T::N < usize::BITS as usize, "advice width overflow");
    let bits = 1usize << T::N;
    assert_eq!(words.len(), bits.div_ceil(64), "wrong advice limb count");
    assert!(
        bits >= 64 || words[0] >> bits == 0,
        "nonzero advice padding"
    );
}

#[doc(hidden)]
#[inline(always)]
pub fn decode<T: AdviceValue>(words: &[u64]) -> T {
    check::<T>(words);
    T::decode(words)
}
#[doc(hidden)]
#[inline(always)]
pub fn encode<T: AdviceValue>(value: T, words: &mut [u64]) {
    value.encode(words);
    check::<T>(words);
}

macro_rules! scalar {
    ($($t:ty),*) => {$(
        impl AdviceValue for $t {
            const N:usize=<$t>::BITS.ilog2() as usize;
            #[inline(always)]
            fn decode(words:&[u64])->Self {words[0] as Self}
            #[inline(always)]
            fn encode(self,words:&mut [u64]) {words[0]=self as u64;}
        }
    )*};
}
scalar!(u8, u16, u32, u64);
impl AdviceValue for bool {
    const N: usize = 0;
    fn decode(words: &[u64]) -> Self {
        words[0] != 0
    }
    fn encode(self, words: &mut [u64]) {
        words[0] = self as u64;
    }
}
impl AdviceValue for u128 {
    const N: usize = 7;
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
    const N: usize = N;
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

/// WG1 supplies a concrete dispatcher for the selected program.
pub trait Dispatch<S> {
    fn dispatch(&mut self, state: &mut S, component: usize, inputs: &[u64], outputs: &mut [u64]);
}

/// Program-defined interpretation of a target and policy for executing a child.
pub trait Spawn<const N: usize>: Sized
where
    Width<N>: Storage,
{
    fn spawn<D: Dispatch<Self>>(
        &mut self,
        target: U<N>,
        inputs: &[u64],
        outputs: &mut [u64],
        dispatcher: &mut D,
    );
}

/// Capability available to advice when its program implements Spawn<N>.
pub trait SpawnExt<const N: usize>
where
    Width<N>: Storage,
{
    fn spawn(&mut self, target: U<N>, inputs: &[u64], outputs: &mut [u64]);
}

/// Reborrow both halves for each nested visit. Neither borrow escapes WG1.
#[doc(hidden)]
pub struct Execution<'a, S, D> {
    pub state: &'a mut S,
    pub dispatcher: &'a mut D,
}

impl<const N: usize, S: Spawn<N>, D: Dispatch<S>> SpawnExt<N> for Execution<'_, S, D>
where
    Width<N>: Storage,
{
    #[inline]
    fn spawn(&mut self, target: U<N>, inputs: &[u64], outputs: &mut [u64]) {
        self.state.spawn(target, inputs, outputs, self.dispatcher);
    }
}

/// Discovery records owned by the generated dispatcher. Generated code retains only the
/// instance index across advice calls, so nested visits can grow the vector.
#[derive(Default)]
pub struct Scheduler {
    records: Vec<Instance>,
}
impl Scheduler {
    pub fn take_records(&mut self) -> Vec<Instance> {
        std::mem::take(&mut self.records)
    }

    #[doc(hidden)]
    pub fn begin(&mut self, component: usize, inputs: &[u64]) -> usize {
        let index = self.records.len();
        self.records.push(Instance {
            component,
            inputs: inputs.to_vec(),
            advice: Vec::new(),
        });
        index
    }
    #[doc(hidden)]
    pub fn record(&mut self, index: usize, values: &[u64]) {
        self.records[index].advice.extend_from_slice(values);
    }
}

/// One record per visit in discovery order. Values are little-endian limbs.
/// Stateful results are concatenated in static site order within this instance.
#[derive(Debug, PartialEq, Eq)]
pub struct Instance {
    pub component: usize,
    pub inputs: Vec<u64>,
    pub advice: Vec<u64>,
}
