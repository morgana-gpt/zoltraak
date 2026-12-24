//! State capabilities and records shared by generated WG1 and its caller.

use crate::{
    U,
    uint::{Storage, Width},
};

/// Borrow a generated frame only until the next mutable callback.
#[doc(hidden)]
pub struct Frame<'a, const N: usize>(&'a [u64; N]);
impl<'a, const N: usize> Frame<'a, N> {
    #[inline(always)]
    pub fn words<const START: usize, const WIDTH: usize>(&self) -> &'a [u64; WIDTH] {
        const {
            assert!(START <= N && WIDTH <= N - START);
        }
        // SAFETY: the constant check proves the entire array is in this borrow.
        unsafe { &*self.0.as_ptr().add(START).cast::<[u64; WIDTH]>() }
    }
}

/// Copyable coordinates remain valid when dispatch grows the frame table.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct PortBase {
    run: usize,
    frame: usize,
    written: usize,
}
impl PortBase {
    #[inline(always)]
    pub fn port(self, lane: &'static Lane) -> Port {
        Port {
            run: self.run,
            frame: self.frame,
            flag: self.written + lane.flag_word,
            lane,
        }
    }
    /// # Safety
    /// WGC must use the recorded lane of this result in this component.
    #[inline(always)]
    pub unsafe fn destination<const BITS: usize>(self, lane: &'static Lane) -> Issued<BITS> {
        debug_assert_eq!(lane.bits, BITS);
        Issued(self.port(lane))
    }
}

/// WGC names just the width. The adapter knows the private result type.
#[doc(hidden)]
pub struct Issued<const BITS: usize>(Port);

#[doc(hidden)]
pub trait StaticDestination: Sized {
    fn bind<T: AdviceValue>(self) -> Destination<T>;
}
impl<const BITS: usize> StaticDestination for Issued<BITS> {
    #[inline(always)]
    fn bind<T: AdviceValue>(self) -> Destination<T> {
        const {
            assert!(BITS == T::BITS);
        }
        Destination(self.0, PhantomData)
    }
}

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

use std::{
    marker::PhantomData,
    sync::atomic::{AtomicUsize, Ordering},
};

/// Width-checked, run-local address used by the heterogeneous call ABI.
/// Contains no borrow into the scheduler, so a spawn can grow its tables.
#[derive(Clone, Copy, Debug)]
pub struct Port {
    run: usize,
    frame: usize,
    flag: usize,
    lane: &'static Lane,
}
impl Port {
    pub fn typed<T: AdviceValue>(self) -> Destination<T> {
        assert_eq!(T::BITS, self.lane.bits, "wrong destination width");
        Destination(self, PhantomData)
    }
}

/// An advice output address. Repeated publications overwrite its words, but
/// notify dependents only once. Debug builds check that published values agree.
/// The program can forward it to a child or retain it until a value is available.
#[derive(Debug)]
pub struct Destination<T>(Port, PhantomData<fn(T)>);
impl<T> From<Destination<T>> for Port {
    fn from(value: Destination<T>) -> Self {
        value.0
    }
}
pub trait Deliver {
    fn deliver<T: AdviceValue>(&mut self, dst: &Destination<T>, value: T);
}
impl<S, D: Dispatch> Deliver for Execution<'_, S, D> {
    fn deliver<T: AdviceValue>(&mut self, dst: &Destination<T>, value: T) {
        self.dispatcher.write_value(dst, value)
    }
}

impl<D: Dispatch> Deliver for D {
    fn deliver<T: AdviceValue>(&mut self, dst: &Destination<T>, value: T) {
        self.write_value(dst, value)
    }
}

/// Borrow a destination stored in program state while delivering through
/// the disjoint scheduler. No state borrow survives the advice callback.
pub trait SplitDelivery<S> {
    fn split_delivery(&mut self) -> (&mut S, &mut impl Deliver);
}
impl<S, D: Dispatch> SplitDelivery<S> for Execution<'_, S, D> {
    fn split_delivery(&mut self) -> (&mut S, &mut impl Deliver) {
        (self.state, self.dispatcher)
    }
}

fn limbs(n: usize) -> usize {
    assert!(n > 0, "invalid lane width");
    n.div_ceil(64)
}

pub trait Dispatch {
    /// Other backends can keep implementing just the initialized-slice API.
    fn write_value<T: AdviceValue>(&mut self, dst: &Destination<T>, value: T) {
        self.write(dst.0, |words| encode(value, words))
    }
    fn write(&mut self, dst: Port, fill: impl FnOnce(&mut [u64]));
    type Metadata: 'static;
    fn metadata(&self, component: usize) -> &'static Self::Metadata;
    fn dispatch(&mut self, component: usize, inputs: &[u64], outputs: &[Port]);
}
pub trait Spawn<const N: usize, M: 'static = ()>: Sized
where
    Width<N>: Storage,
{
    fn spawn<D: Dispatch<Metadata = M>>(
        &mut self,
        target: U<N>,
        inputs: &[u64],
        outputs: &[Port],
        dispatcher: &mut D,
    );
}
pub trait SpawnExt<const N: usize>
where
    Width<N>: Storage,
{
    fn spawn(&mut self, target: U<N>, inputs: &[u64], outputs: &[Port]);
}
#[doc(hidden)]
pub struct Execution<'a, S, D> {
    pub state: &'a mut S,
    pub dispatcher: &'a mut D,
}
impl<S, D> AsMut<S> for Execution<'_, S, D> {
    fn as_mut(&mut self) -> &mut S {
        self.state
    }
}
impl<const N: usize, S: Spawn<N, D::Metadata>, D: Dispatch> SpawnExt<N> for Execution<'_, S, D>
where
    Width<N>: Storage,
{
    fn spawn(&mut self, target: U<N>, inputs: &[u64], outputs: &[Port]) {
        self.state.spawn(target, inputs, outputs, self.dispatcher);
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
    fn pending(component: usize, inputs: &[u64], plan: &Plan) -> Self {
        let split = inputs.len();
        let mut words = vec![0; split.checked_add(plan.advice_words).unwrap()].into_boxed_slice();
        words[..split].copy_from_slice(inputs);
        if let Some(normalize) = plan.normalize {
            normalize(&mut words[..split]);
        }
        Self {
            component,
            split,
            words,
        }
    }
}
/// A compiled reverse edge. Only joins require counters.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct Wake {
    pub group: usize,
    pub counter: Option<usize>,
}
#[derive(Debug)]
enum Wakeup {
    Direct(usize),
    Edges(&'static [Wake]),
}

/// WGC emits one immutable descriptor per tracked result. The word range
/// includes the input prefix. Publication indices are independent of offsets.
#[doc(hidden)]
#[derive(Debug)]
pub struct Lane {
    bits: usize,
    start: usize,
    end: usize,
    flag_word: usize,
    mask: usize,
    wake: Wakeup,
}
impl Lane {
    pub const fn new(index: usize, start: usize, bits: usize, edges: &'static [Wake]) -> Self {
        assert!(bits > 0);
        let wake = match edges {
            [
                Wake {
                    group,
                    counter: None,
                },
            ] => Wakeup::Direct(*group),
            _ => Wakeup::Edges(edges),
        };
        Self {
            bits,
            start,
            end: start.checked_add(bits.div_ceil(64)).unwrap(),
            flag_word: index / usize::BITS as usize,
            mask: 1 << (index % usize::BITS as usize),
            wake,
        }
    }
}
#[doc(hidden)]
pub struct Plan {
    pub input_words: usize,
    /// WGC emits stores only for subword lanes, at their final limb offsets.
    pub normalize: Option<fn(&mut [u64])>,
    pub outputs: &'static [usize],
    /// Generated plans list only tracked publications. Physical offsets may
    /// skip immediate results that have no cross-tasklet dependents.
    pub recorded: &'static [Lane],
    pub advice_words: usize,
    pub joins: &'static [usize],
    pub groups: usize,
    /// First tasklet ID, in the same numbering as this plan's wake edges.
    pub entry: usize,
}

// Small runs keep bookkeeping on the stack. Larger runs spill by table,
// independently of the persistent frame allocations.
struct Table<T: Copy, const N: usize> {
    inline: [T; N],
    len: usize,
    overflow: Vec<T>,
}
impl<T: Copy, const N: usize> Table<T, N> {
    fn new(empty: T) -> Self {
        Self {
            inline: [empty; N],
            len: 0,
            overflow: Vec::new(),
        }
    }
    fn push(&mut self, x: T) {
        if self.len < N {
            self.inline[self.len] = x;
        } else {
            self.overflow.push(x);
        }
        self.len += 1;
    }
}
impl<T: Copy, const N: usize> std::ops::Index<usize> for Table<T, N> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        assert!(i < self.len);
        if i < N {
            &self.inline[i]
        } else {
            &self.overflow[i - N]
        }
    }
}
impl<T: Copy, const N: usize> std::ops::IndexMut<usize> for Table<T, N> {
    fn index_mut(&mut self, i: usize) -> &mut T {
        assert!(i < self.len);
        if i < N {
            &mut self.inline[i]
        } else {
            &mut self.overflow[i - N]
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Offsets {
    counters: usize,
    written: usize,
    routes: usize,
}

/// Operation-local metadata; persistent frame and port layouts stay unchanged.
#[derive(Clone, Copy)]
struct Publication {
    index: usize,
    mask: usize,
}
impl Port {
    fn publication(&self) -> Publication {
        Publication {
            index: self.flag,
            mask: self.lane.mask,
        }
    }
}

/// Single-threaded discovery. Tasklets borrow a frame only for individual
/// reads and writes. No borrow survives a call into the program.
pub struct Scheduler<'out, M: 'static = ()> {
    plans: &'static [Plan],
    metadata: &'static [M],
    run: usize,
    frames: Vec<Instance>,
    offsets: Table<Offsets, 8>,
    bookkeeping: Table<usize, 64>,
    routes: Table<Option<Port>, 8>,
    jobs: Vec<(usize, usize)>,
    prior: usize,
    remaining: usize,
    root: &'out mut [u64],
}
// Advice may publish or dispatch, but cannot queue arbitrary generated
// tasklets, manipulate join counters or retrieve unissued ports.
struct AdviceDispatch<'a, 'out, M: 'static, F>(&'a mut Scheduler<'out, M>, F);
impl<M, F: Fn(usize) -> usize> Dispatch for AdviceDispatch<'_, '_, M, F> {
    fn write_value<T: AdviceValue>(&mut self, dst: &Destination<T>, value: T) {
        self.0.write_value(dst, value)
    }
    type Metadata = M;
    fn metadata(&self, component: usize) -> &'static M {
        self.0.metadata((self.1)(component))
    }
    fn dispatch(&mut self, component: usize, inputs: &[u64], outputs: &[Port]) {
        self.0.dispatch((self.1)(component), inputs, outputs)
    }
    fn write(&mut self, dst: Port, fill: impl FnOnce(&mut [u64])) {
        self.0.write(dst, fill)
    }
}
impl<M> Dispatch for Scheduler<'_, M> {
    type Metadata = M;
    fn metadata(&self, component: usize) -> &'static M {
        &self.metadata[component]
    }
    fn dispatch(&mut self, component: usize, inputs: &[u64], outputs: &[Port]) {
        let p = &self.plans[component];
        assert_eq!(p.outputs.len(), outputs.len(), "WG1 output port count");
        for (dst, &n) in outputs.iter().zip(p.outputs) {
            self.check_run(dst);
            assert_eq!(dst.lane.bits, n, "WG1 output port width");
        }
        self.enqueue(component, inputs, outputs)
    }
    fn write(&mut self, dst: Port, fill: impl FnOnce(&mut [u64])) {
        self.check_run(&dst);
        self.fill_range(&dst, dst.lane.end - dst.lane.start, |words| {
            words.fill(0);
            fill(words);
            check_padding(dst.lane.bits, words);
        });
    }
    fn write_value<T: AdviceValue>(&mut self, dst: &Destination<T>, value: T) {
        let dst = &dst.0;
        self.check_run(dst);
        // Port::typed established the width before the destination escaped.
        // Use the type's fixed word count even when the frame is dynamic.
        let n = const { T::BITS.div_ceil(64) };
        self.fill_range(dst, n, |words| {
            if !T::WRITES_ALL {
                words.fill(0);
            }
            value.encode(words);
            if T::BITS % 64 != 0 {
                assert_eq!(
                    words[T::BITS / 64] >> (T::BITS % 64),
                    0,
                    "nonzero advice padding"
                );
            }
        });
    }
}

fn check_padding(n: usize, words: &[u64]) {
    assert_eq!(words.len(), limbs(n), "wrong WG1 lane length");
    if n % 64 != 0 {
        assert_eq!(words[n / 64] >> (n % 64), 0, "nonzero WG1 padding");
    }
}
impl<'out, M> Scheduler<'out, M> {
    /// # Safety
    /// WGC selects the component from this queued id. Enqueue allocates
    /// exactly input_words + advice_words for the corresponding plan.
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn frame_static<const N: usize>(&self, id: usize) -> Frame<'_, N> {
        // SAFETY: the queued instance remains live through the entire run.
        let words = unsafe { &self.frames.get_unchecked(id).words };
        debug_assert_eq!(words.len(), N);
        // SAFETY: the generated plan establishes N, as required above.
        Frame(unsafe { &*words.as_ptr().cast::<[u64; N]>() })
    }

    /// WGC fixes the physical range. Only the instance varies.
    #[doc(hidden)]
    pub fn read_words<const START: usize, const WORDS: usize>(&self, id: usize) -> &[u64] {
        &self.frames[id].words[START..START + WORDS]
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn for_advice(&mut self) -> impl Dispatch<Metadata = M> + '_ {
        self.for_advice_with(std::convert::identity)
    }

    /// Translate only program-facing IDs. The scheduler stores dense indices.
    #[doc(hidden)]
    #[inline(always)]
    pub fn for_advice_with(
        &mut self,
        resolve: impl Fn(usize) -> usize + 'static,
    ) -> impl Dispatch<Metadata = M> + '_ {
        AdviceDispatch(self, resolve)
    }

    fn plan(&self, id: usize) -> &'static Plan {
        &self.plans[self.frames[id].component]
    }
    pub fn inputs(&self, id: usize) -> &[u64] {
        self.frames[id].inputs()
    }
    pub fn advice(&self, id: usize, k: usize) -> Option<&[u64]> {
        let lane = &self.plan(id).recorded[k];
        let (i, bit) = self.flag(id, k);
        if self.bookkeeping[i] & bit == 0 {
            return None;
        }
        let frame = &self.frames[id];
        Some(&frame.words[lane.start..lane.end])
    }
    /// # Safety
    /// The offset, width and reverse edges must match recorded lane k.
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn record_static<const N: usize>(
        &mut self,
        id: usize,
        k: usize,
        start: usize,
        words: &[u64; N],
        wake: &[Wake],
    ) {
        debug_assert_eq!(start, self.plan(id).recorded[k].start);
        debug_assert_eq!(N, limbs(self.plan(id).recorded[k].bits));
        let publication = self.publication(id, k);
        #[cfg(debug_assertions)]
        self.check_overwrite(id, start, publication, words);
        // SAFETY: WGC gives this lane an in-bounds range of exactly N words.
        unsafe { self.frames[id].words.get_unchecked_mut(start..start + N) }.copy_from_slice(words);
        if !self.publish(publication) {
            return;
        }
        for edge in wake {
            // SAFETY: WGC emits these edges from the same join table as the plan.
            if edge
                .counter
                .is_none_or(|k| unsafe { self.enable_static(id, k) })
            {
                self.queue(id, edge.group);
            }
        }
    }

    pub fn port(&self, id: usize, index: usize) -> Port {
        self.port_static(id, &self.plan(id).recorded[index])
    }

    /// Generated code names the descriptor directly. Only the instance and
    /// its publication table base vary between executions of this site.
    #[doc(hidden)]
    pub fn port_static(&self, id: usize, lane: &'static Lane) -> Port {
        self.port_base(id).port(lane)
    }

    #[doc(hidden)]
    pub fn port_base(&self, id: usize) -> PortBase {
        PortBase {
            run: self.run,
            frame: id,
            written: self.offsets[id].written,
        }
    }
    fn check_run(&self, dst: &Port) {
        assert_eq!(self.run, dst.run, "foreign WG1 destination");
    }
    fn fill_range(&mut self, dst: &Port, words: usize, fill: impl FnOnce(&mut [u64])) {
        let start = dst.lane.start;
        debug_assert_eq!(start + words, dst.lane.end);
        #[cfg(debug_assertions)]
        let published = self.is_published(dst.publication());
        let target = &mut self.frames[dst.frame].words[start..start + words];
        #[cfg(debug_assertions)]
        let previous = published.then(|| target.to_vec());
        fill(target);
        #[cfg(debug_assertions)]
        if let Some(previous) = previous {
            debug_assert_eq!(target, previous.as_slice(), "WG1 overwrite changed value");
        }
        self.publish_delivery(dst);
    }
    fn is_published(&self, publication: Publication) -> bool {
        self.bookkeeping[publication.index] & publication.mask != 0
    }
    #[cfg(debug_assertions)]
    fn check_overwrite(&self, id: usize, start: usize, publication: Publication, words: &[u64]) {
        if self.is_published(publication) {
            debug_assert_eq!(
                &self.frames[id].words[start..start + words.len()],
                words,
                "WG1 overwrite changed value"
            );
        }
    }
    #[cfg(debug_assertions)]
    fn check_root_overwrite(&self, offset: usize, publication: Publication, words: &[u64]) {
        if self.is_published(publication) {
            debug_assert_eq!(
                &self.root[offset..offset + words.len()],
                words,
                "WG1 overwrite changed value"
            );
        }
    }
    fn enqueue(&mut self, component: usize, inputs: &[u64], outputs: &[Port]) {
        let p = &self.plans[component];
        assert_eq!(inputs.len(), p.input_words, "WG1 input word count");
        let id = self.frames.len();
        self.frames.push(Instance::pending(component, inputs, p));
        let counters = self.bookkeeping.len;
        for &n in p.joins {
            self.bookkeeping.push(n);
        }
        let written = self.bookkeeping.len;
        let lanes = p.recorded.len() + p.outputs.len();
        for _ in 0..lanes.div_ceil(usize::BITS as usize) {
            self.bookkeeping.push(0);
        }
        self.offsets.push(Offsets {
            counters,
            written,
            routes: self.routes.len,
        });
        for &dst in outputs {
            self.routes.push(Some(dst));
        }
        self.remaining += p.groups + lanes;
        self.queue(id, p.entry);
    }
    fn flag(&self, id: usize, lane: usize) -> (usize, usize) {
        let bits = usize::BITS as usize;
        (self.offsets[id].written + lane / bits, 1 << (lane % bits))
    }
    #[inline(always)]
    fn publication(&self, id: usize, lane: usize) -> Publication {
        let (index, mask) = self.flag(id, lane);
        Publication { index, mask }
    }
    /// One flag load/store. Repeated publications do not count or wake again.
    #[inline(always)]
    fn publish(&mut self, publication: Publication) -> bool {
        let flags = &mut self.bookkeeping[publication.index];
        let old = *flags;
        *flags = old | publication.mask;
        let first = old & publication.mask == 0;
        if first {
            self.remaining -= 1;
        }
        first
    }
    #[inline(always)]
    fn publish_delivery(&mut self, dst: &Port) {
        if self.publish(dst.publication()) {
            match dst.lane.wake {
                Wakeup::Direct(group) => self.queue(dst.frame, group),
                Wakeup::Edges(edges) => self.wake(dst.frame, edges),
            }
        }
    }
    pub fn record(&mut self, id: usize, k: usize, words: &[u64]) {
        self.record_port(self.port(id, k), words);
    }
    fn record_port(&mut self, dst: Port, words: &[u64]) {
        let lane = dst.lane;
        assert_eq!(words.len(), lane.end - lane.start);
        #[cfg(debug_assertions)]
        self.check_overwrite(dst.frame, lane.start, dst.publication(), words);
        self.frames[dst.frame].words[lane.start..lane.end].copy_from_slice(words);
        self.publish_delivery(&dst);
    }
    pub fn output(&mut self, id: usize, k: usize, offset: usize, words: &[u64]) {
        let p = self.plan(id);
        assert_eq!(words.len(), limbs(p.outputs[k]));
        assert_eq!(
            offset,
            p.outputs[..k].iter().copied().map(limbs).sum::<usize>()
        );
        // SAFETY: checked above against the runtime plan.
        unsafe { self.output_static(id, k, p.recorded.len() + k, offset, words) }
    }
    /// # Safety
    /// The output index, publication bit, offset and width must agree with the plan.
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn output_static(
        &mut self,
        id: usize,
        k: usize,
        bit: usize,
        offset: usize,
        words: &[u64],
    ) {
        debug_assert_eq!(bit, self.plan(id).recorded.len() + k);
        debug_assert_eq!(words.len(), limbs(self.plan(id).outputs[k]));
        debug_assert_eq!(
            offset,
            self.plan(id).outputs[..k]
                .iter()
                .copied()
                .map(limbs)
                .sum::<usize>()
        );
        let publication = self.publication(id, bit);
        if id == 0 {
            #[cfg(debug_assertions)]
            self.check_root_overwrite(offset, publication, words);
            self.root[offset..offset + words.len()].copy_from_slice(words);
        } else {
            let dst = self.routes[self.offsets[id].routes + k].unwrap();
            check_padding(dst.lane.bits, words);
            self.record_port(dst, words);
        }
        self.publish(publication);
    }
    /// Forward a fixed range of this instance without borrowing across a spawn.
    /// Child output routes are issued before enqueue, so their targets always
    /// precede the child. Root output storage is independent of every frame.
    #[doc(hidden)]
    pub fn output_from_frame<const START: usize, const WORDS: usize>(
        &mut self,
        id: usize,
        k: usize,
        bit: usize,
        offset: usize,
    ) {
        debug_assert_eq!(bit, self.plan(id).recorded.len() + k);
        debug_assert_eq!(WORDS, limbs(self.plan(id).outputs[k]));
        let publication = self.publication(id, bit);
        if id == 0 {
            let words = &self.frames[id].words[START..START + WORDS];
            #[cfg(debug_assertions)]
            self.check_root_overwrite(offset, publication, words);
            self.root[offset..offset + WORDS].copy_from_slice(words);
        } else {
            let dst = self.routes[self.offsets[id].routes + k].unwrap();
            // Dispatch already checked the destination run and width.
            let lane = dst.lane;
            #[cfg(debug_assertions)]
            self.check_overwrite(
                dst.frame,
                lane.start,
                dst.publication(),
                &self.frames[id].words[START..START + WORDS],
            );
            let (parents, child) = self.frames.split_at_mut(id);
            let words = &child[0].words[START..START + WORDS];
            check_padding(lane.bits, words);
            parents[dst.frame].words[lane.start..lane.end].copy_from_slice(words);
            self.publish_delivery(&dst);
        }
        self.publish(publication);
    }
    /// Unobserved immediate results are written once by their owning tasklet.
    #[doc(hidden)]
    pub fn store_advice<const START: usize, const N: usize>(
        &mut self,
        id: usize,
        words: &[u64; N],
    ) {
        self.frames[id].words[START..START + N].copy_from_slice(words);
    }
    #[inline(always)]
    pub fn queue(&mut self, id: usize, group: usize) {
        self.jobs.push((id, group));
    }
    #[inline(always)]
    pub fn enable(&mut self, id: usize, counter: Option<usize>) -> bool {
        let Some(k) = counter else { return true };
        // A malformed counter index must never address publication bits.
        assert!(k < self.plan(id).joins.len());
        // SAFETY: checked above.
        unsafe { self.enable_static(id, k) }
    }
    /// # Safety
    /// k must be a join counter of this component.
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn enable_static(&mut self, id: usize, k: usize) -> bool {
        debug_assert!(k < self.plan(id).joins.len());
        let count = &mut self.bookkeeping[self.offsets[id].counters + k];
        *count = count.checked_sub(1).expect("WG1 join enabled twice");
        *count == 0
    }
    fn wake(&mut self, id: usize, edges: &[Wake]) {
        for edge in edges {
            if self.enable(id, edge.counter) {
                self.queue(id, edge.group);
            }
        }
    }
    // Fuse adjacent ready tasklets only when no publication or spawn has
    // precedence. Nothing from the prior tasklet's stack is carried across.
    pub fn continue_here(&mut self) -> bool {
        if self.jobs.len() != self.prior {
            return false;
        }
        self.remaining -= 1;
        true
    }
    pub fn run<S>(
        plans: &'static [Plan],
        metadata: &'static [M],
        state: &mut S,
        component: usize,
        inputs: &[u64],
        outputs: &'out mut [u64],
        kernel: impl Fn(&mut Execution<'_, S, Self>, usize, usize, usize),
    ) -> Vec<Instance> {
        // Only handwritten kernels use component-local group numbers.
        Self::execute::<S, false>(
            plans,
            metadata,
            state,
            component,
            inputs,
            outputs,
            |execution, group, id| {
                let component = execution.dispatcher.frames[id].component;
                kernel(execution, component, group, id)
            },
        )
    }
    /// # Safety
    /// WGC must validate the complete physical layout and emit a matching kernel.
    /// Only immediate stores without downstream tasklets may omit publication.
    /// Each tasklet runs at most once, only after its dependencies. Only the
    /// generated kernel may control scheduling. Advice gets for_advice().
    /// All entry and wake IDs must select a tasklet of the owning frame.
    #[doc(hidden)]
    pub unsafe fn run_generated<S>(
        plans: &'static [Plan],
        metadata: &'static [M],
        state: &mut S,
        component: usize,
        inputs: &[u64],
        outputs: &'out mut [u64],
        kernel: impl Fn(&mut Execution<'_, S, Self>, usize, usize),
    ) -> Vec<Instance> {
        Self::execute::<S, true>(plans, metadata, state, component, inputs, outputs, kernel)
    }
    fn execute<S, const GENERATED: bool>(
        plans: &'static [Plan],
        metadata: &'static [M],
        state: &mut S,
        component: usize,
        inputs: &[u64],
        outputs: &'out mut [u64],
        kernel: impl Fn(&mut Execution<'_, S, Self>, usize, usize),
    ) -> Vec<Instance> {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let run = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |i| i.checked_add(1))
            .unwrap();
        assert_eq!(plans.len(), metadata.len());
        assert_eq!(
            outputs.len(),
            plans[component]
                .outputs
                .iter()
                .copied()
                .map(limbs)
                .sum::<usize>()
        );
        let mut scheduler = Self {
            plans,
            metadata,
            run,
            root: outputs,
            frames: Vec::with_capacity(8),
            offsets: Table::new(Offsets::default()),
            bookkeeping: Table::new(0),
            routes: Table::new(None),
            jobs: Vec::with_capacity(8),
            prior: 0,
            remaining: 0,
        };
        scheduler.enqueue(component, inputs, &[]);
        while let Some((id, group)) = scheduler.jobs.pop() {
            scheduler.prior = scheduler.jobs.len();
            kernel(
                &mut Execution {
                    state,
                    dispatcher: &mut scheduler,
                },
                group,
                id,
            );
            scheduler.remaining -= 1;
            scheduler.jobs[scheduler.prior..].reverse();
        }
        assert_eq!(
            scheduler.remaining, 0,
            "WG1 deadlock: unresolved dependencies"
        );
        // WGC assigns one publication bit per tracked lane/output and an exact group
        // count. Each can decrement remaining only once. Handwritten kernels
        // do not carry that guarantee, so verify their layout and marks.
        if !GENERATED || cfg!(debug_assertions) {
            for (id, frame) in scheduler.frames.iter().enumerate() {
                let plan = &plans[frame.component];
                // WGC checks the full layout before compacting the publication
                // table. Handwritten plans still describe every physical lane.
                if !GENERATED {
                    let mut end = plan.input_words;
                    for (index, lane) in plan.recorded.iter().enumerate() {
                        assert_eq!(lane.mask, 1usize << (index % usize::BITS as usize));
                        assert_eq!(lane.flag_word, index / usize::BITS as usize);
                        assert_eq!(lane.start, end, "noncontiguous WG1 lane layout");
                        end = lane.end;
                    }
                    assert_eq!(
                        end,
                        plan.input_words + plan.advice_words,
                        "incomplete WG1 frame layout"
                    );
                }
                let bits = usize::BITS as usize;
                let count = plan.recorded.len() + plan.outputs.len();
                for start in (0..count).step_by(bits) {
                    let mask = usize::MAX >> (bits - (count - start).min(bits));
                    assert_eq!(
                        scheduler.bookkeeping[scheduler.offsets[id].written + start / bits],
                        mask,
                        "unpublished WG1 lane"
                    );
                }
            }
        }
        scheduler.frames
    }
}
