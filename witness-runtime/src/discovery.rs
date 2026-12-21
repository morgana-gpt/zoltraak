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

use std::{
    cell::{Cell, OnceCell, RefCell},
    marker::PhantomData,
    rc::{Rc, Weak},
};

/// A typed, single-assignment channel. Only the encoded value crosses the
/// generated component ABI. The sender itself never enters the witness.
pub struct Pending<T>(Port, PhantomData<fn() -> T>);
pub struct Sender<T>(Port, PhantomData<fn(T)>);

pub fn channel<T: AdviceValue>() -> (Sender<T>, Pending<T>) {
    let port = Port::empty(T::N);
    (
        Sender(port.clone(), PhantomData),
        Pending(port, PhantomData),
    )
}
impl<T: AdviceValue> Sender<T> {
    pub fn send(&self, value: T) {
        self.0.send(value);
    }
    #[doc(hidden)]
    pub fn from_port(port: Port) -> Self {
        assert_eq!(port.0.n, T::N);
        Self(port, PhantomData)
    }
}
impl<T: AdviceValue> Pending<T> {
    pub fn get(&self) -> Option<T> {
        self.0.0.value.get().map(|v| decode(v))
    }
}
impl<T> From<Pending<T>> for Port {
    fn from(value: Pending<T>) -> Self {
        value.0
    }
}
impl<T> From<Sender<T>> for Port {
    fn from(value: Sender<T>) -> Self {
        value.0
    }
}

#[derive(Clone)]
pub struct Port(Rc<Slot>);
struct Slot {
    n: usize,
    value: OnceCell<Vec<u64>>,
    waiting: RefCell<Vec<Rc<Wait>>>,
}
impl Port {
    fn empty(n: usize) -> Self {
        Self(Rc::new(Slot {
            n,
            value: OnceCell::new(),
            waiting: RefCell::new(vec![]),
        }))
    }
    pub fn ready<T: AdviceValue>(value: T) -> Self {
        let port = Self::empty(T::N);
        port.send(value);
        port
    }
    pub fn send<T: AdviceValue>(&self, value: T) {
        assert_eq!(T::N, self.0.n);
        let mut words = vec![0; limbs(T::N)];
        encode(value, &mut words);
        self.resolve(words);
    }
    pub fn words(&self) -> &[u64] {
        self.0.value.get().expect("WG1 value is pending")
    }
    pub fn publish(&self, words: &[u64]) {
        let n = self.0.n;
        assert_eq!(words.len(), limbs(n));
        if n < 6 {
            assert_eq!(words[0] >> (1 << n), 0, "nonzero input padding");
        }
        self.resolve(words.to_vec());
    }
    fn resolve(&self, words: Vec<u64>) {
        self.0.value.set(words).expect("WG1 port resolved twice");
        for wait in self.0.waiting.take() {
            let remaining = wait.remaining.get() - 1;
            wait.remaining.set(remaining);
            if remaining == 0
                && let Some(queue) = wait.queue.upgrade()
            {
                queue.borrow_mut().push(wait.job);
            }
        }
    }
}
fn limbs(n: usize) -> usize {
    (1usize << n).div_ceil(64)
}

pub trait Dispatch {
    fn dispatch(&mut self, component: usize, inputs: &[Port], outputs: &[Port]);
}
pub trait Spawn<const N: usize>: Sized
where
    Width<N>: Storage,
{
    fn spawn<D: Dispatch>(
        &mut self,
        target: U<N>,
        inputs: &[Port],
        outputs: &[Port],
        dispatcher: &mut D,
    );
}
pub trait SpawnExt<const N: usize>
where
    Width<N>: Storage,
{
    fn spawn(&mut self, target: U<N>, inputs: &[Port], outputs: &[Port]);
}
#[doc(hidden)]
pub struct Execution<'a, S, D> {
    pub state: &'a mut S,
    pub dispatcher: &'a mut D,
}
impl<const N: usize, S: Spawn<N>, D: Dispatch> SpawnExt<N> for Execution<'_, S, D>
where
    Width<N>: Storage,
{
    fn spawn(&mut self, target: U<N>, inputs: &[Port], outputs: &[Port]) {
        self.state.spawn(target, inputs, outputs, self.dispatcher);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Instance {
    pub component: usize,
    pub inputs: Vec<u64>,
    pub advice: Vec<u64>,
}

#[doc(hidden)]
pub struct Plan {
    pub inputs: &'static [usize],
    pub outputs: &'static [usize],
    /// Recorded results first, then temporary values and ordering edges.
    pub slots: &'static [usize],
    pub recorded: usize,
    pub locals: usize,
    pub groups: &'static [&'static [usize]],
}

#[doc(hidden)]
pub struct Frame {
    pub slots: Vec<Port>,
    pub outputs: Vec<Port>,
    pub locals: Vec<Option<Port>>,
    component: usize,
    record: usize,
    remaining: usize,
    // Keep deferred producers alive until their results have been copied.
    sources: Vec<Option<Port>>,
}

#[derive(Clone, Copy)]
enum Job {
    Start(usize),
    Group(usize, usize),
    Copy(usize, usize),
    Finish(usize),
}
type Queue = Rc<RefCell<Vec<Job>>>;
struct Wait {
    queue: Weak<RefCell<Vec<Job>>>,
    remaining: Cell<usize>,
    job: Job,
}

/// A dispatch only queues work. The driver borrows the program for one kernel
/// at a time, so a suspended frame never holds a mutable program reference.
pub struct Scheduler {
    plans: &'static [Plan],
    frames: Vec<Option<Frame>>,
    free: Vec<usize>,
    records: Vec<Option<Instance>>,
    ready: Queue,
}
impl Dispatch for Scheduler {
    fn dispatch(&mut self, component: usize, inputs: &[Port], outputs: &[Port]) {
        self.enqueue(component, inputs, outputs)
    }
}
impl Scheduler {
    fn enqueue(&mut self, component: usize, inputs: &[Port], outputs: &[Port]) {
        let p = &self.plans[component];
        for (ports, ns) in [(inputs, p.inputs), (outputs, p.outputs)] {
            assert_eq!(ports.len(), ns.len(), "WG1 port count");
            for (port, &n) in ports.iter().zip(ns) {
                assert_eq!(port.0.n, n, "WG1 port width");
            }
        }
        // Reuse temporary frame slots while keeping the permanent records
        // in spawn order, independently of the order of completion.
        let id = self.free.pop().unwrap_or_else(|| {
            self.frames.push(None);
            self.frames.len() - 1
        });
        self.frames[id] = Some(Frame {
            component,
            record: self.records.len(),
            slots: inputs
                .iter()
                .cloned()
                .chain(p.slots.iter().copied().map(Port::empty))
                .collect(),
            outputs: outputs.to_vec(),
            locals: vec![None; p.locals],
            sources: vec![None; p.slots.len() + inputs.len()],
            remaining: p.groups.len() + 1,
        });
        self.records.push(None);
        self.ready.borrow_mut().push(Job::Start(id));
    }
    fn wait<'a>(&self, job: Job, ports: impl IntoIterator<Item = &'a Port>) {
        let mut pending = ports.into_iter().filter(|p| p.0.value.get().is_none());
        let Some(first) = pending.next() else {
            self.ready.borrow_mut().push(job);
            return;
        };
        let wait = Rc::new(Wait {
            queue: Rc::downgrade(&self.ready),
            remaining: Cell::new(1),
            job,
        });
        first.0.waiting.borrow_mut().push(wait.clone());
        for port in pending {
            wait.remaining.set(wait.remaining.get() + 1);
            port.0.waiting.borrow_mut().push(wait.clone());
        }
    }
    pub fn bind(&self, id: usize, frame: &mut Frame, slot: usize, source: Port) {
        assert_eq!(source.0.n, frame.slots[slot].0.n);
        if let Some(words) = source.0.value.get() {
            frame.slots[slot].publish(words);
            return;
        }
        self.wait(Job::Copy(id, slot), [&source]);
        frame.sources[slot] = Some(source);
    }

    pub fn run<S>(
        plans: &'static [Plan],
        state: &mut S,
        component: usize,
        inputs: &[u64],
        outputs: &mut [u64],
        kernel: fn(&mut Execution<'_, S, Self>, usize, usize, usize, &mut Frame),
    ) -> Vec<Instance> {
        let mut scheduler = Self {
            plans,
            frames: vec![],
            free: vec![],
            records: vec![],
            ready: Default::default(),
        };
        let p = &plans[component];
        let mut cursor = 0;
        let args: Vec<_> = p
            .inputs
            .iter()
            .map(|&n| {
                let port = Port::empty(n);
                let end = cursor + limbs(n);
                port.publish(&inputs[cursor..end]);
                cursor = end;
                port
            })
            .collect();
        assert_eq!(cursor, inputs.len());
        let results: Vec<_> = p.outputs.iter().copied().map(Port::empty).collect();
        assert_eq!(
            outputs.len(),
            p.outputs.iter().copied().map(limbs).sum::<usize>()
        );
        scheduler.enqueue(component, &args, &results);
        let mut stack = vec![];
        loop {
            // Newly enabled jobs run first, in publication order.
            stack.extend(scheduler.ready.borrow_mut().drain(..).rev());
            let Some(job) = stack.pop() else { break };
            let (Job::Start(id) | Job::Group(id, _) | Job::Copy(id, _) | Job::Finish(id)) = job;
            let mut frame = scheduler.frames[id].take().unwrap();
            let c = frame.component;
            let plan = &plans[c];
            let count = plan.inputs.len() + plan.recorded;
            match job {
                Job::Start(_) => {
                    for (i, deps) in plan.groups.iter().enumerate() {
                        scheduler.wait(Job::Group(id, i), deps.iter().map(|&k| &frame.slots[k]));
                    }
                    scheduler.wait(Job::Finish(id), &frame.slots[..count]);
                }
                Job::Copy(_, k) => {
                    frame.slots[k].publish(frame.sources[k].take().unwrap().words());
                }
                Job::Group(_, group) => {
                    kernel(
                        &mut Execution {
                            state,
                            dispatcher: &mut scheduler,
                        },
                        c,
                        group,
                        id,
                        &mut frame,
                    );
                    frame.remaining -= 1;
                }
                Job::Finish(_) => frame.remaining -= 1,
            }
            if frame.remaining == 0 {
                let collect =
                    |ports: &[Port]| ports.iter().flat_map(Port::words).copied().collect();
                scheduler.free.push(id);
                scheduler.records[frame.record] = Some(Instance {
                    component: c,
                    inputs: collect(&frame.slots[..plan.inputs.len()]),
                    advice: collect(&frame.slots[plan.inputs.len()..count]),
                });
            } else {
                scheduler.frames[id] = Some(frame);
            }
        }
        assert!(
            scheduler.records.iter().all(Option::is_some),
            "WG1 deadlock: unresolved dependencies"
        );
        for (dst, src) in outputs.iter_mut().zip(results.iter().flat_map(Port::words)) {
            *dst = *src;
        }
        scheduler.records.into_iter().map(Option::unwrap).collect()
    }
}
