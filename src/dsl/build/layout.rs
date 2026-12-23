//! Locations are logical until the component is finalized.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location<K> {
    pub image: K,
    /// Logical width, excluding any subword padding.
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
    if bits < 64 {
        bits.next_power_of_two()
    } else {
        bits
    }
}

/// A run of logical bits and its position in the finalized image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub logical: usize,
    pub offset: usize,
    pub bits: usize,
}

/// Restrict a placement to a logical slice, numbering the result from zero.
pub(super) fn slice(parts: &[Part], start: usize, len: usize) -> impl Iterator<Item = Part> {
    parts.iter().filter_map(move |p| {
        let lo = start.max(p.logical);
        let hi = (start + len).min(p.logical + p.bits);
        (lo < hi).then(|| Part {
            logical: lo - start,
            offset: p.offset + (lo - p.logical),
            bits: hi - lo,
        })
    })
}

/// One physical region. Witness and ABC bags are aligned powers of two.
/// Permutation bags mark consecutive lanes at their exact widths.
/// Group IDs link scopes across layouts. Group zero is the component.
#[derive(Debug)]
pub enum Bag {
    Leaf {
        index: usize,
        part: usize,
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

    fn place(&self, offset: usize, parts: &mut [Part]) {
        debug_assert!(offset.is_multiple_of(self.bits()));
        match self {
            Self::Leaf { part, .. } => parts[*part].offset = offset,
            Self::Group { children, .. } => {
                let mut next = offset;
                for child in children {
                    child.place(next, parts);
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
    starts: Vec<usize>,
    parts: Vec<Part>,
    pub bits: usize,
    pub stride_words: usize,
}
impl<K> Default for Layout<K> {
    fn default() -> Self {
        Self {
            kind: std::marker::PhantomData,
            bags: Vec::new(),
            starts: Vec::new(),
            parts: Vec::new(),
            bits: 0,
            stride_words: 0,
        }
    }
}
impl<K> Layout<K> {
    pub(super) fn allocate(&mut self, bits: usize, image: K) -> Location<K> {
        let index = self.starts.len();
        self.starts.push(self.parts.len());
        // Round only a standalone subword. A 67-bit lane has parts 64, 2, 1.
        let mut remaining = slot_bits(bits);
        let mut logical = 0;
        while remaining > 0 {
            let size = 1 << remaining.ilog2();
            self.bags.push(Bag::Leaf {
                index,
                part: self.parts.len(),
                bits: size,
            });
            self.parts.push(Part {
                logical,
                offset: 0,
                bits: size.min(bits),
            });
            logical += size;
            remaining -= size;
        }
        Location { bits, index, image }
    }
    pub(super) fn finish(&mut self) {
        group(&mut self.bags, 0, 0);
        let mut bits = 0;
        for bag in &self.bags {
            bag.place(bits, &mut self.parts);
            bits += bag.bits();
        }
        self.bits = bits;
        self.stride_words = bits.div_ceil(64);
    }
    /// Roots in physical order. Children are consecutive within a root.
    pub fn bags(&self) -> &[Bag] {
        &self.bags
    }
    /// Physical runs in logical order, starting with the least significant bits.
    pub fn parts(&self, loc: Location<K>) -> &[Part] {
        let end = self
            .starts
            .get(loc.index + 1)
            .copied()
            .unwrap_or(self.parts.len());
        &self.parts[self.starts[loc.index]..end]
    }
    /// Position of bit zero. For other bits use `bit_offset` or `parts`.
    pub fn offset(&self, loc: Location<K>) -> usize {
        self.parts(loc)[0].offset
    }
    pub fn bit_offset(&self, loc: Location<K>, bit: usize) -> usize {
        assert!(bit < loc.bits);
        let parts = self.parts(loc);
        let p = &parts[parts.partition_point(|p| p.logical <= bit) - 1];
        p.offset + (bit - p.logical)
    }
    pub fn read(&self, words: &[u64], loc: Location<K>) -> Vec<u64> {
        let mut value = vec![0; loc.bits.div_ceil(64)];
        for p in self.parts(loc) {
            super::wiring::chunks(p.offset, p.logical, p.bits, |s, d, mask| {
                value[d / 64] |= ((words[s / 64] >> (s % 64)) & mask) << (d % 64);
            });
        }
        value
    }
}

impl Layout<Witness> {
    pub(super) fn write(&self, words: &mut [u64], loc: WitnessLocation, value: &[u64]) {
        check(loc.bits, value);
        for p in self.parts(loc) {
            super::wiring::chunks(p.logical, p.offset, slot_bits(p.bits), |s, d, mask| {
                let v = (value[s / 64] >> (s % 64)) & mask;
                let word = &mut words[d / 64];
                *word = (*word & !(mask << (d % 64))) | (v << (d % 64));
            });
        }
    }
}

impl super::Side {
    /// Fix the position immediately. Permutation lanes never go through
    /// the power-of-two allocator or its placement pass.
    pub(super) fn append_lane(&mut self, image: super::Image, bits: usize) -> TargetLocation {
        let layout = &mut self.layout;
        let index = layout.parts.len();
        let offset = layout.bits;
        layout.bits = offset
            .checked_add(bits)
            .expect("permutation layout overflow");
        layout.starts.push(index);
        layout.parts.push(Part {
            logical: 0,
            offset,
            bits,
        });
        layout.bags.push(Bag::Leaf {
            index,
            part: index,
            bits,
        });
        TargetLocation { image, bits, index }
    }

    /// Record the scope for V-SPARK without changing offsets or sorting children.
    fn enclose_lanes(&mut self, start: usize, id: usize) {
        let bags = &mut self.layout.bags;
        if start == bags.len() {
            return;
        }
        let children = if start == 0 {
            std::mem::take(bags)
        } else {
            bags.split_off(start)
        };
        bags.push(Bag::Group {
            id,
            bits: children.iter().map(Bag::bits).sum(),
            children: children.into_boxed_slice(),
        });
    }

    pub(super) fn finish(&mut self) {
        self.enclose_lanes(0, 0);
        self.layout.stride_words = self.layout.bits.div_ceil(64);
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

    fn pending_bags(&mut self) -> [&mut Vec<Bag>; 3] {
        [
            &mut self.witness.bags,
            &mut self.boolean.layout.bags,
            &mut self.field.layout.bags,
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
        Self::allocation_group_with(self, helper, |b| b, build)
    }

    /// A builder with a host-side witness plan can share exactly the same
    /// scope boundaries as a DSL helper, including nested invocations.
    pub(crate) fn allocation_group_with<B, R>(
        owner: &mut B,
        helper: &'static str,
        inner: fn(&mut B) -> &mut Self,
        build: impl FnOnce(&mut B) -> R,
    ) -> R {
        let b = inner(owner);
        let parent = b.active_scope;
        let id = b.data.scopes.len() + 1;
        b.data.scopes.push(Scope { id, parent, helper });
        b.active_scope = id;
        let starts = b.data.pending_bags().map(|bags| bags.len());
        let lanes = b.data.permutation.each_ref().map(|s| s.layout.bags.len());
        let result = build(owner);
        let b = inner(owner);
        b.active_scope = parent;
        for (bags, start) in b.data.pending_bags().into_iter().zip(starts) {
            group(bags, start, id);
        }
        for (side, start) in b.data.permutation.iter_mut().zip(lanes) {
            side.enclose_lanes(start, id);
        }
        result
    }
}
