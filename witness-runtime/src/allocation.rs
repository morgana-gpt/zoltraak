//! The allocation boundary between discovery and witness writing.
//! All sizes and offsets count u64 words. Each instance owns its padding.
use crate::discovery::Instance;
use std::{array, mem::MaybeUninit};

/// One entry per component. ABC share the same row numbering within a family.
/// Permutation pairs are [left, right] in the generated domain order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout<const P: usize> {
    pub witness: usize,
    pub boolean: usize,
    pub field: usize,
    pub permutations: [[usize; 2]; P],
}

impl<const P: usize> Layout<P> {
    pub const ZERO: Self = Self {
        witness: 0,
        boolean: 0,
        field: 0,
        permutations: [[0; 2]; P],
    };

    fn advance(self, stride: Self, count: usize) -> Self {
        let add = |base: usize, step: usize| {
            step.checked_mul(count)
                .and_then(|n| base.checked_add(n))
                .expect("witness layout overflow")
        };
        Self {
            witness: add(self.witness, stride.witness),
            boolean: add(self.boolean, stride.boolean),
            field: add(self.field, stride.field),
            permutations: array::from_fn(|p| {
                array::from_fn(|s| add(self.permutations[p][s], stride.permutations[p][s]))
            }),
        }
    }
}

pub type Word = MaybeUninit<u64>;
pub type Buffer = Box<[Word]>;
pub type Buffers<const P: usize> = Images<Buffer, P>;
pub type Destinations<'a, const P: usize> = Images<&'a mut [Word], P>;

/// The same image order for owned storage and disjoint mutable views.
#[derive(Debug, PartialEq, Eq)]
pub struct Images<T, const P: usize> {
    pub witness: T,
    pub boolean: [T; 3],
    pub field: [T; 3],
    pub permutations: [[T; 2]; P],
}

impl<T, const P: usize> Images<T, P> {
    pub fn map<U>(self, f: impl Fn(T) -> U) -> Images<U, P> {
        Images {
            witness: f(self.witness),
            boolean: self.boolean.map(&f),
            field: self.field.map(&f),
            permutations: self.permutations.map(|pair| pair.map(&f)),
        }
    }
}

impl<const P: usize> Buffers<P> {
    fn borrow(&mut self) -> Destinations<'_, P> {
        Images {
            witness: &mut self.witness,
            boolean: self.boolean.each_mut().map(Box::as_mut),
            field: self.field.each_mut().map(Box::as_mut),
            permutations: self
                .permutations
                .each_mut()
                .map(|pair| pair.each_mut().map(Box::as_mut)),
        }
    }
}

impl<'a, const P: usize> Destinations<'a, P> {
    pub fn is_empty(&self) -> bool {
        self.witness.is_empty()
            && self
                .boolean
                .iter()
                .chain(&self.field)
                .chain(self.permutations.iter().flatten())
                .all(|s| s.is_empty())
    }

    /// Remove a disjoint prefix from every image. Zero strides consume no words.
    fn take(&mut self, size: Layout<P>) -> Self {
        fn prefix<'a>(words: &mut &'a mut [Word], len: usize) -> &'a mut [Word] {
            words.split_off_mut(..len).expect("destination too short")
        }
        let mut lengths = size.permutations.into_iter();
        Self {
            witness: prefix(&mut self.witness, size.witness),
            boolean: self.boolean.each_mut().map(|s| prefix(s, size.boolean)),
            field: self.field.each_mut().map(|s| prefix(s, size.field)),
            permutations: self.permutations.each_mut().map(|[left, right]| {
                let [l, r] = lengths.next().unwrap();
                [prefix(left, l), prefix(right, r)]
            }),
        }
    }
}

/// Consume one statically sized kernel argument from a component's image.
pub fn take_words<'a, const N: usize>(image: &mut &'a mut [Word]) -> &'a mut [Word; N] {
    image
        .split_off_mut(..N)
        .expect("destination too short")
        .try_into()
        .unwrap()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComponentRange<const P: usize> {
    pub count: usize,
    pub base: Layout<P>,
    pub stride: Layout<P>,
}

/// Stable counting sort of record indices. No inputs or advice are copied.
pub struct AllocationPlan<const C: usize, const P: usize> {
    components: [ComponentRange<P>; C],
    order: Box<[usize]>,
    total: Layout<P>,
}

pub struct Batch<'a, const P: usize> {
    pub component: usize,
    pub indices: &'a [usize],
    pub destinations: Destinations<'a, P>,
    stride: Layout<P>,
}

impl<'a, const P: usize> Batch<'a, P> {
    /// Split at an instance boundary for independent workers.
    pub fn split_at(mut self, index: usize) -> (Self, Self) {
        let (first, rest) = self.indices.split_at(index);
        let destinations = self
            .destinations
            .take(Layout::ZERO.advance(self.stride, index));
        self.indices = rest;
        (
            Self {
                indices: first,
                destinations,
                ..self
            },
            self,
        )
    }
}

impl<const C: usize, const P: usize> AllocationPlan<C, P> {
    pub fn new(layouts: &[Layout<P>; C], records: &[Instance]) -> Self {
        let mut counts = [0usize; C];
        for record in records {
            *counts
                .get_mut(record.component)
                .expect("unknown component ID") += 1;
        }
        let mut total = Layout::ZERO;
        let mut cursor = [0usize; C];
        let mut next = 0;
        let components = array::from_fn(|id| {
            cursor[id] = next;
            let count = counts[id];
            next += count;
            let stride = layouts[id];
            let base = total;
            total = total.advance(stride, count);
            ComponentRange {
                count,
                base,
                stride,
            }
        });
        let mut order = Box::<[usize]>::new_uninit_slice(records.len());
        for (index, record) in records.iter().enumerate() {
            let pos = &mut cursor[record.component];
            order[*pos].write(index);
            *pos += 1;
        }
        // SAFETY: each cursor starts at its exclusive prefix sum and advances
        // once per matching record. These intervals partition 0..records.len().
        let order = unsafe { order.assume_init() };
        Self {
            components,
            order,
            total,
        }
    }

    pub fn components(&self) -> &[ComponentRange<P>; C] {
        &self.components
    }

    pub fn allocate(&self) -> Buffers<P> {
        let alloc = Box::<[u64]>::new_uninit_slice;
        Images {
            witness: alloc(self.total.witness),
            boolean: array::from_fn(|_| alloc(self.total.boolean)),
            field: array::from_fn(|_| alloc(self.total.field)),
            permutations: self.total.permutations.map(|pair| pair.map(alloc)),
        }
    }

    /// Visit populated components in registry order with mutually disjoint slices.
    pub fn batches<'a>(
        &'a self,
        buffers: &'a mut Buffers<P>,
    ) -> impl Iterator<Item = Batch<'a, P>> {
        let mut remaining = buffers.borrow();
        let mut indices = self.order.as_ref();
        self.components
            .iter()
            .enumerate()
            .filter_map(move |(component, range)| {
                if range.count == 0 {
                    return None;
                }
                let (batch, rest) = indices.split_at(range.count);
                indices = rest;
                let size = Layout::ZERO.advance(range.stride, range.count);
                Some(Batch {
                    component,
                    indices: batch,
                    destinations: remaining.take(size),
                    stride: range.stride,
                })
            })
    }
}
