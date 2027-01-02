//! The allocation boundary between discovery and witness writing.
//! All sizes and offsets count u64 words. Each instance owns its padding.
use crate::discovery::Instance;
use std::{array, mem::MaybeUninit};

pub mod grouped;

/// One entry per component. ABC share the same row numbering within a family.
/// Permutation images are [left, right].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub witness: usize,
    pub boolean: usize,
    pub field: usize,
    pub permutation: [usize; 2],
}

impl Layout {
    pub const ZERO: Self = Self {
        witness: 0,
        boolean: 0,
        field: 0,
        permutation: [0; 2],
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
            permutation: array::from_fn(|s| add(self.permutation[s], stride.permutation[s])),
        }
    }
}

pub type Word = MaybeUninit<u64>;
pub type Buffer = Box<[Word]>;
pub type Buffers = Images<Buffer>;
pub type Destinations<'a> = Images<&'a mut [Word]>;

/// The same image order for owned storage and disjoint mutable views.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Images<T> {
    pub witness: T,
    pub boolean: [T; 3],
    pub field: [T; 3],
    pub permutation: [T; 2],
}

impl<T> Images<T> {
    pub fn map<U>(self, f: impl Fn(T) -> U) -> Images<U> {
        Images {
            witness: f(self.witness),
            boolean: self.boolean.map(&f),
            field: self.field.map(&f),
            permutation: self.permutation.map(f),
        }
    }
}

impl Buffers {
    fn new(size: Layout, previous: Option<Images<Box<[u64]>>>) -> Self {
        fn reuse(words: Box<[u64]>) -> Buffer {
            // SAFETY: MaybeUninit<u64> has the same size and alignment as
            // u64. Preserve the slice length and transfer exclusive ownership.
            unsafe { Box::from_raw(Box::into_raw(words) as *mut [Word]) }
        }
        fn buffer(words: Box<[u64]>, len: usize) -> Buffer {
            if words.is_empty() || len == 0 {
                return Box::<[u64]>::new_uninit_slice(len);
            }
            let buffer = reuse(words);
            if buffer.len() == len {
                return buffer;
            }
            // Each job overwrites its entire destination. Grow without
            // zeroing and avoid geometric capacity growth for large images.
            let mut words = buffer.into_vec();
            if len > words.len() {
                words.reserve_exact(len - words.len());
            }
            words.resize_with(len, Word::uninit);
            words.into_boxed_slice()
        }
        let old = previous.unwrap_or_default();
        let [left, right] = old.permutation;
        Images {
            witness: buffer(old.witness, size.witness),
            boolean: old.boolean.map(|words| buffer(words, size.boolean)),
            field: old.field.map(|words| buffer(words, size.field)),
            permutation: [
                buffer(left, size.permutation[0]),
                buffer(right, size.permutation[1]),
            ],
        }
    }

    fn borrow(&mut self) -> Destinations<'_> {
        Images {
            witness: &mut self.witness,
            boolean: self.boolean.each_mut().map(Box::as_mut),
            field: self.field.each_mut().map(Box::as_mut),
            permutation: self.permutation.each_mut().map(Box::as_mut),
        }
    }
}

impl<'a> Destinations<'a> {
    pub fn is_empty(&self) -> bool {
        self.witness.is_empty()
            && self
                .boolean
                .iter()
                .chain(&self.field)
                .chain(self.permutation.iter())
                .all(|s| s.is_empty())
    }

    /// Remove a disjoint prefix from every image. Zero strides consume no words.
    fn take(&mut self, size: Layout) -> Self {
        fn prefix<'a>(words: &mut &'a mut [Word], len: usize) -> &'a mut [Word] {
            words.split_off_mut(..len).expect("destination too short")
        }
        let mut lengths = size.permutation.into_iter();
        Self {
            witness: prefix(&mut self.witness, size.witness),
            boolean: self.boolean.each_mut().map(|s| prefix(s, size.boolean)),
            field: self.field.each_mut().map(|s| prefix(s, size.field)),
            permutation: self
                .permutation
                .each_mut()
                .map(|s| prefix(s, lengths.next().unwrap())),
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
pub struct ComponentRange {
    pub count: usize,
    pub base: Layout,
    pub stride: Layout,
}

impl ComponentRange {
    fn row<'a>(&self, image: &'a [u64], i: usize, words: impl Fn(Layout) -> usize) -> &'a [u64] {
        assert!(i < self.count);
        let stride = words(self.stride);
        let start = words(self.base) + i * stride;
        &image[start..start + stride]
    }
}

/// Initialized WG2 output. All nine images share one component order.
pub struct Witness<const C: usize> {
    pub components: [ComponentRange; C],
    pub images: Images<Box<[u64]>>,
}

/// A component has more invocations than a statement can represent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountOverflow;

impl CountOverflow {
    pub const MESSAGE: &'static str = "component count overflow";
}

impl std::fmt::Display for CountOverflow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(Self::MESSAGE)
    }
}

impl std::error::Error for CountOverflow {}

impl<const C: usize> Witness<C> {
    /// Invocation counts in statement order, including components with
    /// zero-width frames. Check the wire format's limit before conversion.
    pub fn counts(&self) -> Result<Vec<u32>, CountOverflow> {
        self.components
            .iter()
            .map(|c| u32::try_from(c.count).map_err(|_| CountOverflow))
            .collect()
    }

    pub fn frame(&self, component: usize, instance: usize) -> &[u64] {
        self.components[component].row(&self.images.witness, instance, |s| s.witness)
    }

    pub fn permutation_instance(&self, component: usize, instance: usize, side: usize) -> &[u64] {
        self.components[component].row(&self.images.permutation[side], instance, |s| {
            s.permutation[side]
        })
    }

    /// Inline ranges and image storage, excluding allocator overhead.
    pub fn retained_bytes(&self) -> usize {
        use std::mem::size_of_val;
        let v = &self.images;
        size_of_val(self)
            + std::iter::once(&v.witness)
                .chain(&v.boolean)
                .chain(&v.field)
                .chain(&v.permutation)
                .map(|image| size_of_val(image.as_ref()))
                .sum::<usize>()
    }
}

fn ranges<const C: usize>(
    layouts: &[Layout; C],
    counts: [usize; C],
) -> ([ComponentRange; C], Layout) {
    let mut total = Layout::ZERO;
    let components = array::from_fn(|id| {
        let count = counts[id];
        let stride = layouts[id];
        let base = total;
        total = total.advance(stride, count);
        ComponentRange {
            count,
            base,
            stride,
        }
    });
    (components, total)
}

/// Stable counting sort of record indices. No inputs or advice are copied.
pub struct AllocationPlan<const C: usize> {
    components: [ComponentRange; C],
    order: Box<[usize]>,
    total: Layout,
}

pub struct Batch<'a> {
    pub component: usize,
    pub indices: &'a [usize],
    pub destinations: Destinations<'a>,
    stride: Layout,
}

impl<'a> Batch<'a> {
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

impl<const C: usize> AllocationPlan<C> {
    pub fn new(layouts: &[Layout; C], records: &[Instance]) -> Self {
        let mut counts = [0usize; C];
        for record in records {
            *counts
                .get_mut(record.component)
                .expect("unknown component ID") += 1;
        }
        let (components, total) = ranges(layouts, counts);
        let mut next = 0;
        let mut cursor = counts.map(|count| {
            let start = next;
            next += count;
            start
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

    pub fn components(&self) -> &[ComponentRange; C] {
        &self.components
    }

    pub fn allocate(&self) -> Buffers {
        Buffers::new(self.total, None)
    }

    /// Visit populated components in registry order with mutually disjoint slices.
    pub fn batches<'a>(&'a self, buffers: &'a mut Buffers) -> impl Iterator<Item = Batch<'a>> {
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
