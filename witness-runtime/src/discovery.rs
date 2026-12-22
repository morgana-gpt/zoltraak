//! State capabilities and records shared by generated WG1 and its caller.

use crate::{
    U,
    uint::{Storage, Width},
};

/// A single advice lane of N bits. Words are ordered least significant first.
/// Implementations must preserve all logical bits and zero any unused high bits.
pub trait AdviceValue: Sized {
    const BITS: usize;
    fn decode(words: &[u64]) -> Self;
    fn encode(self, words: &mut [u64]);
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
    value.encode(words);
    let bits = check_length::<T>(words);
    assert!(
        bits % 64 == 0 || words[bits / 64] >> (bits % 64) == 0,
        "nonzero advice padding"
    );
}

macro_rules! scalar {
    ($($t:ty),*) => {$(
        impl AdviceValue for $t {
            const BITS:usize=<$t>::BITS as usize;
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
    fn decode(words: &[u64]) -> Self {
        words[0] != 0
    }
    fn encode(self, words: &mut [u64]) {
        words[0] = self as u64;
    }
}
impl AdviceValue for u128 {
    const BITS: usize = 128;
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
    lane: usize,
    bits: usize,
}
impl Port {
    pub fn typed<T: AdviceValue>(self) -> Destination<T> {
        assert_eq!(T::BITS, self.bits, "wrong destination width");
        Destination(self, PhantomData)
    }
}

/// A single-assignment advice output. The program can forward it to a child
/// or keep it in its own state until a value is available.
#[derive(Debug)]
pub struct Destination<T>(Port, PhantomData<fn(T)>);
impl<T> From<Destination<T>> for Port {
    fn from(value: Destination<T>) -> Self {
        value.0
    }
}
pub trait Deliver {
    fn deliver<T: AdviceValue>(&mut self, dst: Destination<T>, value: T);
}
impl<S, D: Dispatch> Deliver for Execution<'_, S, D> {
    fn deliver<T: AdviceValue>(&mut self, dst: Destination<T>, value: T) {
        self.dispatcher.write(dst.0, |words| encode(value, words))
    }
}

fn limbs(n: usize) -> usize {
    assert!(n > 0, "invalid lane width");
    n.div_ceil(64)
}

pub trait Dispatch {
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
impl<const N: usize, S: Spawn<N, D::Metadata>, D: Dispatch> SpawnExt<N> for Execution<'_, S, D>
where
    Width<N>: Storage,
{
    fn spawn(&mut self, target: U<N>, inputs: &[u64], outputs: &[Port]) {
        self.state.spawn(target, inputs, outputs, self.dispatcher);
    }
}

/// Zero-initialized input and advice storage, returned in spawn order.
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
    fn lane_mut(&mut self, lane: &Lane) -> &mut [u64] {
        &mut self.words[self.split..][lane.range()]
    }
}
impl Lane {
    fn range(&self) -> std::ops::Range<usize> {
        self.offset..self.offset.checked_add(limbs(self.bits)).unwrap()
    }
}

/// A compiled reverse edge. Only joins require counters.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Wake {
    pub group: usize,
    pub counter: Option<usize>,
}
#[doc(hidden)]
pub struct Lane {
    pub bits: usize,
    pub offset: usize,
    pub wake: &'static [Wake],
}
#[doc(hidden)]
pub struct Plan {
    pub input_words: usize,
    /// WGC emits stores only for subword lanes, at their final limb offsets.
    pub normalize: Option<fn(&mut [u64])>,
    pub outputs: &'static [usize],
    pub recorded: &'static [Lane],
    pub advice_words: usize,
    pub joins: &'static [usize],
    pub groups: usize,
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
struct AdviceDispatch<'a, 'out, M: 'static>(&'a mut Scheduler<'out, M>);
impl<M> Dispatch for AdviceDispatch<'_, '_, M> {
    type Metadata = M;
    fn metadata(&self, component: usize) -> &'static M {
        self.0.metadata(component)
    }
    fn dispatch(&mut self, component: usize, inputs: &[u64], outputs: &[Port]) {
        self.0.dispatch(component, inputs, outputs)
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
        for (&dst, &n) in outputs.iter().zip(p.outputs) {
            self.validate(dst);
            assert_eq!(dst.bits, n, "WG1 output port width");
        }
        self.enqueue(component, inputs, outputs)
    }
    fn write(&mut self, dst: Port, fill: impl FnOnce(&mut [u64])) {
        let lane = self.validate(dst);
        // A user codec can read or partially fill its &mut [u64].
        let dst_words = self.frames[dst.frame].lane_mut(lane);
        dst_words.fill(0);
        let words = dst_words;
        fill(words);
        check_padding(lane.bits, words);
        self.mark(dst.frame, dst.lane);
        self.wake(dst.frame, lane.wake);
    }
}

fn check_padding(n: usize, words: &[u64]) {
    assert_eq!(words.len(), limbs(n), "wrong WG1 lane length");
    if n % 64 != 0 {
        assert_eq!(words[n / 64] >> (n % 64), 0, "nonzero WG1 padding");
    }
}
impl<'out, M> Scheduler<'out, M> {
    #[doc(hidden)]
    #[inline(always)]
    pub fn for_advice(&mut self) -> impl Dispatch<Metadata = M> + '_ {
        AdviceDispatch(self)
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
        Some(&frame.words[frame.split..][lane.range()])
    }
    /// # Safety
    /// WGC must schedule this tasklet only after lane k has been fully
    /// published and supply its exact absolute word offset and width.
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn load_static<const N: usize>(
        &self,
        id: usize,
        k: usize,
        start: usize,
    ) -> [u64; N] {
        let frame = &self.frames[id];
        debug_assert_eq!(start, frame.split + self.plan(id).recorded[k].offset);
        debug_assert_eq!(self.advice(id, k).map(<[u64]>::len), Some(N));
        // SAFETY: the generated preimage covers this entire lane.
        unsafe { frame.words.as_ptr().add(start).cast::<[u64; N]>().read() }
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
        debug_assert_eq!(
            start,
            self.frames[id].split + self.plan(id).recorded[k].offset
        );
        debug_assert_eq!(N, limbs(self.plan(id).recorded[k].bits));
        self.check_unwritten(id, k);
        // SAFETY: WGC gives this lane an in-bounds range of exactly N words.
        unsafe { self.frames[id].words.get_unchecked_mut(start..start + N) }.copy_from_slice(words);
        self.mark(id, k);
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

    pub fn port(&self, id: usize, lane: usize) -> Port {
        Port {
            run: self.run,
            frame: id,
            lane,
            bits: self.plan(id).recorded[lane].bits,
        }
    }
    fn validate(&self, dst: Port) -> &'static Lane {
        assert_eq!(self.run, dst.run, "foreign WG1 destination");
        let lane = &self.plan(dst.frame).recorded[dst.lane];
        assert_eq!(dst.bits, lane.bits, "wrong WG1 destination width");
        self.check_unwritten(dst.frame, dst.lane);
        lane
    }
    fn check_unwritten(&self, id: usize, k: usize) {
        let (i, bit) = self.flag(id, k);
        assert_eq!(
            self.bookkeeping[i] & bit,
            0,
            "WG1 destination resolved twice"
        );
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
        self.queue(id, 0);
    }
    fn flag(&self, id: usize, lane: usize) -> (usize, usize) {
        let bits = usize::BITS as usize;
        (self.offsets[id].written + lane / bits, 1 << (lane % bits))
    }
    fn mark(&mut self, id: usize, lane: usize) {
        let (i, mask) = self.flag(id, lane);
        debug_assert_eq!(self.bookkeeping[i] & mask, 0);
        self.bookkeeping[i] |= mask;
        self.remaining -= 1;
    }
    #[inline(always)]
    pub fn record(&mut self, id: usize, k: usize, words: &[u64]) {
        let lane = &self.plan(id).recorded[k];
        assert_eq!(words.len(), limbs(lane.bits));
        self.check_unwritten(id, k);
        self.frames[id].lane_mut(lane).copy_from_slice(words);
        self.mark(id, k);
        self.wake(id, lane.wake);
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
        self.check_unwritten(id, bit);
        if id == 0 {
            self.root[offset..offset + words.len()].copy_from_slice(words);
        } else {
            let dst = self.routes[self.offsets[id].routes + k].unwrap();
            check_padding(dst.bits, words);
            self.record(dst.frame, dst.lane, words);
        }
        self.mark(id, bit);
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
        kernel: fn(&mut Execution<'_, S, Self>, usize, usize, usize),
    ) -> Vec<Instance> {
        Self::execute::<S, false>(plans, metadata, state, component, inputs, outputs, kernel)
    }
    /// # Safety
    /// WGC must provide a complete, contiguous layout and a matching kernel.
    /// Each tasklet runs at most once, only after its dependencies. Only the
    /// generated kernel may control scheduling. Advice gets for_advice().
    #[doc(hidden)]
    pub unsafe fn run_generated<S>(
        plans: &'static [Plan],
        metadata: &'static [M],
        state: &mut S,
        component: usize,
        inputs: &[u64],
        outputs: &'out mut [u64],
        kernel: fn(&mut Execution<'_, S, Self>, usize, usize, usize),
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
        kernel: fn(&mut Execution<'_, S, Self>, usize, usize, usize),
    ) -> Vec<Instance> {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let run = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |i| i.checked_add(1))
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
            let c = scheduler.frames[id].component;
            kernel(
                &mut Execution {
                    state,
                    dispatcher: &mut scheduler,
                },
                c,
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
        // WGC assigns one publication bit per lane/output and an exact group
        // count. Each can decrement remaining only once. Handwritten kernels
        // do not carry that guarantee, so verify their layout and marks.
        if !GENERATED || cfg!(debug_assertions) {
            for (id, frame) in scheduler.frames.iter().enumerate() {
                let plan = &plans[frame.component];
                let mut end = 0;
                for lane in plan.recorded {
                    assert_eq!(lane.offset, end, "noncontiguous WG1 advice layout");
                    end = lane.range().end;
                }
                assert_eq!(
                    end,
                    frame.words.len() - frame.split,
                    "incomplete WG1 advice layout"
                );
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
