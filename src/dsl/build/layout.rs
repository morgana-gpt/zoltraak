//! Locations are logical until the component is finalized.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location<K> {
    pub image: K,
    /// Logical width, excluding high padding in the physical slot.
    pub bits: usize,
    /// Stable allocation ordinal within this layout, independent of placement.
    pub index: usize,
}

/// The witness address space. Target addresses instead carry their matrix image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Witness;

pub type WitnessLocation = Location<Witness>;
pub type TargetLocation = Location<super::Image>;

pub(super) fn check_width(bits: usize) {
    assert!(bits > 0, "expected a positive bit width");
}

pub(super) fn slot_bits(bits: usize) -> usize {
    check_width(bits);
    bits.checked_next_power_of_two()
        .expect("slot width overflow")
}

/// One aligned physical region. A group can own several regions, linked by
/// the same component-local ID across layouts. Group zero is the component.
#[derive(Debug)]
pub enum Bag {
    Leaf {
        index: usize,
        bits: usize,
    },
    Group {
        id: usize,
        bits: usize,
        children: Box<[Bag]>,
    },
}

impl Bag {
    /// Physical size including any padding inside a leaf.
    pub fn bits(&self) -> usize {
        match self {
            Self::Leaf { bits, .. } | Self::Group { bits, .. } => *bits,
        }
    }

    fn place(&self, offset: usize, offsets: &mut [usize]) {
        debug_assert!(offset.is_multiple_of(self.bits()));
        match self {
            Self::Leaf { index, .. } => offsets[*index] = offset,
            Self::Group { children, .. } => {
                let mut next = offset;
                for child in children {
                    child.place(next, offsets);
                    next += child.bits();
                }
                debug_assert_eq!(next - offset, self.bits());
            }
        }
    }
}

/// Replace the group's suffix with one bag per set bit of its total size.
/// Stable descending order preserves insertion order on ties. Every child
/// divides the space remaining in its bag, so no boundary splits a child.
fn group(bags: &mut Vec<Bag>, start: usize, id: usize) {
    if bags.len() == start {
        return;
    }
    let items = &mut bags[start..];
    items.sort_by_key(|b| std::cmp::Reverse(b.bits()));
    let mut remaining = items
        .iter()
        .try_fold(0usize, |n, b| n.checked_add(b.bits()))
        .expect("layout overflow");
    // Reuse the full list when closing the root, so the final layout does
    // not retain a second, mostly empty, allocation proportional to all slots.
    let mut items = if start == 0 {
        std::mem::take(bags)
    } else {
        bags.split_off(start)
    }
    .into_iter();
    bags.reserve(remaining.count_ones() as usize);
    while remaining != 0 {
        let bits = 1usize << remaining.ilog2();
        let mut space = bits;
        let mut children = Vec::new();
        while space > 0 {
            let child = items.next().expect("incomplete allocation group");
            space = space
                .checked_sub(child.bits())
                .expect("misaligned allocation group");
            children.push(child);
        }
        bags.push(Bag::Group {
            id,
            bits,
            children: children.into_boxed_slice(),
        });
        remaining -= bits;
    }
}

#[derive(Debug)]
pub struct Layout<K> {
    kind: std::marker::PhantomData<K>,
    bags: Vec<Bag>,
    offsets: Vec<usize>,
    pub bits: usize,
    pub stride_words: usize,
}
impl<K> Default for Layout<K> {
    fn default() -> Self {
        Self {
            kind: std::marker::PhantomData,
            bags: Vec::new(),
            offsets: Vec::new(),
            bits: 0,
            stride_words: 0,
        }
    }
}
impl<K> Layout<K> {
    pub(super) fn allocate(&mut self, bits: usize, image: K) -> Location<K> {
        let index = self.offsets.len();
        self.bags.push(Bag::Leaf {
            index,
            bits: slot_bits(bits),
        });
        self.offsets.push(0);
        Location { bits, index, image }
    }
    pub(super) fn finish(&mut self) {
        group(&mut self.bags, 0, 0);
        let mut bits = 0;
        for bag in &self.bags {
            bag.place(bits, &mut self.offsets);
            bits += bag.bits();
        }
        self.bits = bits;
        self.stride_words = bits.div_ceil(64);
    }
    /// Roots in physical order. Children are consecutive within a root.
    pub fn bags(&self) -> &[Bag] {
        &self.bags
    }
    pub fn offset(&self, loc: Location<K>) -> usize {
        self.offsets[loc.index]
    }
    pub fn read(&self, words: &[u64], loc: Location<K>) -> Vec<u64> {
        let size = loc.bits;
        let offset = self.offset(loc);
        if size < 64 {
            vec![(words[offset / 64] >> (offset % 64)) & ((1 << size) - 1)]
        } else {
            let mut value = words[offset / 64..offset / 64 + size.div_ceil(64)].to_vec();
            if size % 64 != 0 {
                value[size / 64] &= (1u64 << (size % 64)) - 1;
            }
            value
        }
    }
}

impl Layout<Witness> {
    pub(super) fn write(&self, words: &mut [u64], loc: WitnessLocation, value: &[u64]) {
        check(loc.bits, value);
        let offset = self.offset(loc);
        let stride = slot_bits(loc.bits);
        if stride < 64 {
            let mask = ((1u64 << stride) - 1) << (offset % 64);
            let word = &mut words[offset / 64];
            *word = (*word & !mask) | (value[0] << (offset % 64));
        } else {
            let slot = &mut words[offset / 64..offset / 64 + stride / 64];
            slot[..value.len()].copy_from_slice(value);
            slot[value.len()..].fill(0);
        }
    }
}

pub(super) fn check(n: usize, v: &[u64]) {
    check_width(n);
    assert_eq!(v.len(), n.div_ceil(64), "wrong limb count");
    assert!(n % 64 == 0 || v[n / 64] >> (n % 64) == 0, "nonzero padding");
}

/// A build-time helper invocation. ID zero denotes the component root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub id: usize,
    pub parent: usize,
    pub helper: &'static str,
}

impl super::BuiltComponent {
    /// Invocation order, including empty helpers. Bag IDs link to these records.
    pub fn scopes(&self) -> &[Scope] {
        &self.scopes
    }

    fn pending_bags(&mut self) -> [&mut Vec<Bag>; 5] {
        let [left, right] = &mut self.permutation;
        [
            &mut self.witness.bags,
            &mut self.boolean.layout.bags,
            &mut self.field.layout.bags,
            &mut left.layout.bags,
            &mut right.layout.bags,
        ]
    }
}

impl<C: super::Config> super::Builder<'_, C> {
    /// Internal build-time hook for nested allocation groups. A group only
    /// affects newly allocated slots, even if it reuses an existing handle.
    #[doc(hidden)]
    pub fn allocation_group<R>(
        &mut self,
        helper: &'static str,
        build: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let parent = self.active_scope;
        let id = self.data.scopes.len() + 1;
        self.data.scopes.push(Scope { id, parent, helper });
        self.active_scope = id;
        let starts = self.data.pending_bags().map(|bags| bags.len());
        let result = build(self);
        self.active_scope = parent;
        for (bags, start) in self.data.pending_bags().into_iter().zip(starts) {
            group(bags, start, id);
        }
        result
    }
}
