//! Use WG2 output for ordinary RS64 components. These are prover hints.
//! The verifier always contracts its own sparse tensor against the commitment.
use super::*;
use std::sync::Arc;
use zoltraak_witness_runtime::allocation::{ComponentRange, Images};

#[derive(Clone, Copy)]
pub struct Wg2<'a, I = &'a Images<Box<[u64]>>> {
    pub components: &'a [ComponentRange],
    pub images: I,
    /// Exact bit lengths per tuple, in each side's declaration order.
    pub tuple_bits: &'a [[&'a [usize]; 2]],
}

// A consuming proof moves only the Box handles. Components share one
// owner per image family until the final read of that family. Ordinary
// borrowed proofs retain all their storage in the caller.
#[derive(Clone)]
enum Storage<'a, T> {
    Borrowed(&'a T),
    Owned(Arc<T>),
    Released,
}

impl<T> std::ops::Deref for Storage<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        match self {
            Self::Borrowed(v) => v,
            Self::Owned(v) => v,
            Self::Released => unreachable!("WG2 image already consumed"),
        }
    }
}

type Words = Box<[u64]>;

#[derive(Clone)]
pub(super) struct Buffers<'a> {
    witness: Storage<'a, Words>,
    boolean: Storage<'a, [Words; 3]>,
    field: Storage<'a, [Words; 3]>,
    permutation: Storage<'a, [Words; 2]>,
}

impl<'a> From<&'a Images<Words>> for Buffers<'a> {
    fn from(i: &'a Images<Words>) -> Self {
        Self {
            witness: Storage::Borrowed(&i.witness),
            boolean: Storage::Borrowed(&i.boolean),
            field: Storage::Borrowed(&i.field),
            permutation: Storage::Borrowed(&i.permutation),
        }
    }
}

impl From<Images<Words>> for Buffers<'_> {
    fn from(i: Images<Words>) -> Self {
        Self {
            witness: Storage::Owned(Arc::new(i.witness)),
            boolean: Storage::Owned(Arc::new(i.boolean)),
            field: Storage::Owned(Arc::new(i.field)),
            permutation: Storage::Owned(Arc::new(i.permutation)),
        }
    }
}

#[derive(Clone)]
pub(super) struct Generated<'a> {
    range: ComponentRange,
    columns: Option<Columns>,
    images: Buffers<'a>,
    tuples: [&'a [usize]; 2],
}

pub(super) enum Consumed {
    Field,
    Boolean,
    Permutation,
}

impl Consumed {
    pub(super) fn release(self, parts: &mut [Part]) {
        for part in parts {
            if let Some(tables::Packed::Generated(g)) = &mut part.packed {
                match self {
                    Self::Field => g.images.field = Storage::Released,
                    Self::Boolean => g.images.boolean = Storage::Released,
                    Self::Permutation => g.images.permutation = Storage::Released,
                }
            }
        }
    }
}

pub(super) type Batch<'a> = Wg2<'a, Buffers<'a>>;

impl<'a, I> Wg2<'a, I> {
    pub(super) fn batch(self) -> Batch<'a>
    where
        I: Into<Buffers<'a>>,
    {
        Wg2 {
            components: self.components,
            images: self.images.into(),
            tuple_bits: self.tuple_bits,
        }
    }
}

impl<'a> Wg2<'a, Buffers<'a>> {
    /// All ordinary components must have images. Consecutive producers
    /// can borrow separate allocations without copying their image buffers.
    pub(super) fn collect(batches: &[Self], s: &Shape) -> Result<Vec<Generated<'a>>> {
        let mut out = Vec::with_capacity(s.program.components.len());
        for batch in batches {
            batch.append(s, &mut out)?;
        }
        shape::ensure(
            out.len() == s.program.components.len(),
            "WG2 component count",
        )?;
        Ok(out)
    }

    fn append(&self, s: &Shape, out: &mut Vec<Generated<'a>>) -> Result<()> {
        let program = s.program;
        shape::ensure(
            self.components.len() <= program.components.len() - out.len()
                && self.tuple_bits.len() == self.components.len(),
            "WG2 requires a matching component-packed program",
        )?;
        for (&range, &tuples) in self.components.iter().zip(self.tuple_bits) {
            let i = out.len();
            let spec = program.components[i];
            out.push(Generated {
                columns: None,
                range,
                images: self.images.clone(),
                tuples,
            });
            let (base, stride) = (range.base, range.stride);
            let fits = |offset: usize, step: usize, len: usize| {
                step.checked_mul(range.count)
                    .and_then(|n| offset.checked_add(n))
                    .is_some_and(|end| end <= len)
            };
            // The recursive verifier adds calls to the same Keccak component
            // as the affine prefix. Its frames are packed after WG2 generation.
            let shared_keccak = spec.keccak && self.components.len() < program.components.len();
            let count = s.statement.counts[i] as usize;
            shape::ensure(
                (range.count == count || (shared_keccak && range.count < count))
                    && fits(base.witness, stride.witness, self.images.witness.len()),
                "WG2 witness range",
            )?;
            if spec.custom() {
                let expected = if spec.keccak { 50 } else { 16 };
                shape::ensure(stride.witness == expected, "WG2 custom frame")?;
                continue;
            }
            shape::ensure(
                stride.witness <= (1usize << s.x()) / 64
                    && stride.boolean <= (1usize << s.a()) / 64
                    && stride.field % 2 == 0
                    && stride.field / 2 <= 1usize << s.a()
                    && self
                        .images
                        .boolean
                        .iter()
                        .all(|v| fits(base.boolean, stride.boolean, v.len()))
                    && self
                        .images
                        .field
                        .iter()
                        .all(|v| fits(base.field, stride.field, v.len())),
                "WG2 gate layout",
            )?;
            for side in 0..2 {
                let widths = tuples[side];
                let total = widths
                    .iter()
                    .try_fold(0usize, |n, &bits| n.checked_add(bits));
                shape::ensure(
                    widths.len() == spec.slots[side] as usize
                        && widths
                            .iter()
                            .all(|n| n.div_ceil(64) <= program.tuple_words as usize)
                        && total.map(|n| n.div_ceil(64)) == Some(stride.permutation[side])
                        && fits(
                            base.permutation[side],
                            stride.permutation[side],
                            self.images.permutation[side].len(),
                        ),
                    "WG2 permutation layout",
                )?;
            }
        }
        Ok(())
    }
}

// Packed ordinary words are grouped by the set bits of n, largest first.
// Store one source offset per (instance block, local word). The header
// can describe other tilings too, so require complete disjoint coverage
// of real words before relinquishing the original witness.
#[derive(Clone)]
pub(super) struct Columns(Vec<Vec<usize>>);

impl Columns {
    pub(super) fn new(tiles: &[&Tile], n: usize, width: usize, live: usize) -> Option<Self> {
        if n == 0 || width == 0 {
            return tiles.is_empty().then(|| Self(vec![]));
        }
        if n.checked_mul(width)? > live {
            return None;
        }
        let mut starts = vec![vec![]; n.ilog2() as usize + 1];
        for (bits, _) in shape::blocks(n as u64) {
            starts[bits] = vec![usize::MAX; width];
        }
        for t in tiles {
            if t.local.offset % 64 != 0 || t.source_offset % 64 != 0 {
                return None;
            }
            let bits = t.instance_bits as usize;
            let len = 1usize.checked_shl(t.local.free_bits.checked_sub(6)?.into())?;
            let start = usize::try_from(t.local.offset / 64).ok()?;
            let dst = starts
                .get_mut(bits)?
                .get_mut(start..start.checked_add(len)?)?;
            let height = 1usize << bits;
            let source = usize::try_from(t.source_offset / 64).ok()?;
            if source.checked_add(len.checked_mul(height)?)? > live {
                return None;
            }
            for (j, slot) in dst.iter_mut().enumerate() {
                if *slot != usize::MAX {
                    return None;
                }
                *slot = source + j * height;
            }
        }
        starts
            .iter()
            .all(|s| !s.contains(&usize::MAX))
            .then_some(Self(starts))
    }

    fn index(&self, n: usize, row: usize, word: usize) -> usize {
        // The highest bit at which row differs from n names its block.
        let bits = (n ^ row).ilog2() as usize;
        self.0[bits][word] + (row & ((1usize << bits) - 1))
    }

    pub(super) fn projections(
        &self,
        n: usize,
        width: usize,
        map: &tables::InstanceProjection,
        stack: &[F64],
    ) -> Vec<F128> {
        map.frame_blocks(n, width, |base, word| {
            // Every full aligned 256-row chunk lies inside one instance
            // block. Only the final short chunk can cross boundaries.
            let first = (n - base >= 256).then(|| self.index(n, base, word));
            move |i| {
                let j = match first {
                    Some(start) => start + (i - base),
                    None => self.index(n, i, word),
                };
                stack[j].0
            }
        })
    }

    // The sole Mul256 receive tuple is [0, component, 16 committed words].
    // Keep these lanes intact instead of scattering and reversing 1024 bit planes.
    pub(super) fn mul256_fingerprints(
        &self,
        stack: &[F64],
        n: usize,
        component: usize,
        gamma: &[F128],
        beta: F128,
        first: usize,
        dst: &mut [F128],
    ) {
        let constant = beta + gamma[1].mul_base(F64(component as u64));
        for (i, out) in dst.iter_mut().enumerate() {
            let mut sum = primitives::field::F128Unreduced::ZERO;
            for (lane, g) in gamma[2..18].iter().enumerate() {
                sum ^= g.mul_base_unreduced(stack[self.index(n, first + i, lane)]);
            }
            *out = constant + sum.reduce();
        }
    }
}

impl Generated<'_> {
    pub(super) fn index_witness(mut self, tiles: &[&Tile], live: usize) -> Self {
        if matches!(self.images.witness, Storage::Owned(_))
            && let Some(columns) =
                Columns::new(tiles, self.range.count, self.range.stride.witness, live)
        {
            self.images.witness = Storage::Released;
            self.columns = Some(columns);
        }
        self
    }

    pub(super) fn projections(&self, map: &tables::InstanceProjection, stack: &[F64]) -> Vec<F128> {
        let n = self.range.count;
        let width = self.range.stride.witness;
        if let Some(cols) = &self.columns {
            return cols.projections(n, width, map, stack);
        }
        let start = self.range.base.witness;
        let frames = &self.images.witness[start..start + n * width];
        map.frames(n, width, |i, j| frames[i * width + j])
    }

    pub fn field_rows(&self, channel: usize) -> Vec<tables::Values> {
        let r = self.range;
        let words = &self.images.field[channel][r.base.field..];
        (0..r.stride.field / 2)
            .map(|row| {
                let column = (0..r.count)
                    .map(|i| {
                        let j = i * r.stride.field + 2 * row;
                        native(E::new(words[j], words[j + 1]))
                    })
                    .collect();
                tables::Values::Fields(column)
            })
            .collect()
    }

    pub fn groups(&self) -> usize {
        self.range.stride.boolean
    }

    pub fn boolean(&self, row: usize, channel: usize, first: usize, out: &mut [u64]) {
        let r = self.range;
        let words = &self.images.boolean[channel][r.base.boolean..];
        for (i, dst) in out.iter_mut().enumerate() {
            *dst = words[(first + i) * r.stride.boolean + row];
        }
    }

    /// Tuple boundaries need not be word-aligned. Never absorb padding from
    /// the next slot into the last word of this one.
    pub fn fingerprints(
        &self,
        side: usize,
        slot: usize,
        gamma: &[F128],
        beta: F128,
        first: usize,
        dst: &mut [F128],
    ) {
        let widths = self.tuples[side];
        let start: usize = widths[..slot].iter().sum();
        let bits = widths[slot];
        let shift = start % 64;
        let stride = self.range.stride.permutation[side];
        let base = self.range.base.permutation[side] + first * stride;
        let image = &self.images.permutation[side];
        let weights = &gamma[..bits.div_ceil(64)];
        let Some((&last, full)) = weights.split_last() else {
            dst.fill(beta);
            return;
        };
        // Handle the last word separately so the inner loop always consumes
        // complete words. Reduce the accumulator just once per tuple.
        let take = bits - 64 * full.len();
        let mask = u64::MAX >> (64 - take);
        for (i, out) in dst.iter_mut().enumerate() {
            let offset = base + stride * i + start / 64;
            let words = &image[offset..][..(shift + bits).div_ceil(64)];
            let mut last_word = words[full.len()] >> shift;
            if shift + take > 64 {
                last_word |= words[full.len() + 1] << (64 - shift);
            }
            let mut sum = last.mul_base_unreduced(F64(last_word & mask));
            if shift == 0 {
                for (&g, &word) in full.iter().zip(words) {
                    sum ^= g.mul_base_unreduced(F64(word));
                }
            } else {
                for (&g, pair) in full.iter().zip(words.windows(2)) {
                    let word = (pair[0] >> shift) | (pair[1] << (64 - shift));
                    sum ^= g.mul_base_unreduced(F64(word));
                }
            }
            *out = beta + sum.reduce();
        }
    }
}

#[test]
fn generated_fingerprints_respect_unaligned_slot_boundaries() {
    use zoltraak_witness_runtime::allocation::Layout;

    let beta = F128::new(13, 17);
    let gamma = std::array::from_fn::<_, 18, _>(|i| F128::new(i as u64 + 1, i as u64 * 7));
    for shift in 0usize..64 {
        for bits in (0..=130).chain([323, 360, 424, 511, 512, 513, 1152]) {
            let widths = [64 + shift, bits];
            let stride = (widths[0] + bits).div_ceil(64);
            let mut images = Images::default();
            images.permutation[1] = (0..1 + 3 * stride)
                .map(|i| (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15))
                .collect();
            let mut range = ComponentRange {
                count: 3,
                base: Layout::ZERO,
                stride: Layout::ZERO,
            };
            range.base.permutation[1] = 1;
            range.stride.permutation[1] = stride;
            let generated = Generated {
                columns: None,
                range,
                images: (&images).into(),
                tuples: [&[], &widths],
            };
            let mut actual = [F128::ZERO; 2];
            generated.fingerprints(1, 1, &gamma, beta, 1, &mut actual);
            for (i, value) in actual.into_iter().enumerate() {
                let row = &images.permutation[1][1 + (i + 1) * stride..];
                let mut words = [0u64; 18];
                for bit in 0..bits {
                    let j = widths[0] + bit;
                    words[bit / 64] |= ((row[j / 64] >> (j % 64)) & 1) << (bit % 64);
                }
                let expected = gamma
                    .iter()
                    .zip(words)
                    .fold(beta, |v, (&g, w)| v + g.mul_base(F64(w)));
                assert_eq!(value, expected, "shift={shift}, bits={bits}");
            }
        }
    }
}

#[test]
fn owned_images_keep_word_allocations_until_each_last_consumer() {
    use std::sync::Weak;
    use zoltraak_witness_runtime::allocation::Layout;

    fn owner<T>(v: &Storage<'_, T>) -> Weak<T> {
        let Storage::Owned(owner) = v else {
            panic!("expected owned image")
        };
        Arc::downgrade(owner)
    }
    let mut input = Images::<Words>::default();
    input.witness = Box::new([1]);
    input.field[0] = Box::new([2, 3]);
    input.boolean[0] = Box::new([4]);
    input.permutation[0] = Box::new([5]);
    let before = [
        input.witness.as_ptr(),
        input.field[0].as_ptr(),
        input.boolean[0].as_ptr(),
        input.permutation[0].as_ptr(),
    ];
    let images = Buffers::from(input);
    let witness = owner(&images.witness);
    let field = owner(&images.field);
    let boolean = owner(&images.boolean);
    let permutation = owner(&images.permutation);
    let mut parts: [Part; 2] = std::array::from_fn(|_| {
        let generated = Generated {
            columns: None,
            range: ComponentRange {
                count: 1,
                base: Layout::ZERO,
                stride: Layout::ZERO,
            },
            images: images.clone(),
            tuples: [&[]; 2],
        };
        let i = &generated.images;
        assert_eq!(
            before,
            [
                i.witness.as_ptr(),
                i.field[0].as_ptr(),
                i.boolean[0].as_ptr(),
                i.permutation[0].as_ptr(),
            ]
        );
        Part {
            n: 1,
            packed: Some(tables::Packed::Generated(generated)),
            input: Vec::new(),
            channels: Default::default(),
        }
    });
    drop(images);
    assert_eq!(field.strong_count(), 2);
    Consumed::Field.release(&mut parts);
    assert_eq!(field.strong_count(), 0);
    assert_eq!(boolean.strong_count(), 2);
    Consumed::Boolean.release(&mut parts);
    assert_eq!(boolean.strong_count(), 0);
    assert_eq!(permutation.strong_count(), 2);
    Consumed::Permutation.release(&mut parts);
    assert_eq!(permutation.strong_count(), 0);
    assert_eq!(witness.strong_count(), 2);
    drop(parts);
    assert_eq!(witness.strong_count(), 0);
}

#[test]
fn committed_tiles_replace_owned_frames_even_across_short_instance_blocks() {
    use zoltraak_witness_runtime::allocation::Layout;
    let point: Vec<_> = (0..14).map(|i| F128::new(7 * i + 11, 17 * i + 5)).collect();
    let map = tables::InstanceProjection::new(&point);
    for n in [
        0usize, 1, 2, 3, 7, 63, 64, 65, 255, 256, 257, 511, 512, 513, 1007, 8193, 8703,
    ] {
        let width = 3;
        let read = |i: usize, j: usize| ((3 * i + j + 1) as u64).wrapping_mul(0x6a09e667f3bcc909);
        let mut tiles = Vec::new();
        let mut stack = Vec::new();
        let mut row = 0;
        while row < n {
            let bits = (n - row).ilog2();
            let height = 1 << bits;
            for (word, len) in [(2, 1usize), (0, 2)] {
                // A gap stands in for words of another component.
                stack.push(F64(17));
                tiles.push(Tile {
                    component: 0,
                    instance_bits: bits as u8,
                    local: Interval {
                        offset: (word * 64) as u64,
                        free_bits: 6 + len.ilog2() as u8,
                    },
                    source_offset: stack.len() as u64 * 64,
                });
                for j in word..word + len {
                    stack.extend((row..row + height).map(|i| F64(read(i, j))));
                }
            }
            row += height;
        }
        let tiles: Vec<_> = tiles.iter().rev().collect();
        let mut input = Images::<Words>::default();
        input.witness = std::iter::once(91)
            .chain((0..n * width).map(|k| read(k / width, k % width)))
            .collect();
        let mut range = ComponentRange {
            count: n,
            base: Layout::ZERO,
            stride: Layout::ZERO,
        };
        range.base.witness = 1;
        range.stride.witness = width;
        let ordinary = Generated {
            range,
            columns: None,
            images: (&input).into(),
            tuples: [&[]; 2],
        }
        .index_witness(&tiles, stack.len());
        assert!(ordinary.columns.is_none());
        let want = ordinary.projections(&map, &[]);
        let owned = Generated {
            range,
            columns: None,
            images: input.into(),
            tuples: [&[]; 2],
        };
        let Storage::Owned(owner) = &owned.images.witness else {
            unreachable!()
        };
        let weak = Arc::downgrade(owner);
        // Components from the same batch share the witness. One fallback
        // must keep its raw words alive after another switches to the stack.
        let fallback = (n != 0).then(|| owned.clone().index_witness(&tiles, stack.len() - 1));
        let indexed = owned.index_witness(&tiles, stack.len());
        let columns = indexed.columns.as_ref().unwrap();
        for row in 0..n {
            for word in 0..width {
                assert_eq!(stack[columns.index(n, row, word)].0, read(row, word));
            }
        }
        if let Some(raw) = fallback {
            assert_eq!(weak.strong_count(), 1);
            assert_eq!(raw.projections(&map, &[]), want);
        }
        assert_eq!(weak.strong_count(), 0);
        assert_eq!(indexed.projections(&map, &stack), want, "n={n}");
    }
}

#[test]
fn mul256_port_reads_whole_words_across_disjoint_blocks() {
    let gamma = std::array::from_fn::<_, 20, _>(|i| F128::new(i as u64 + 29, i as u64 * 7));
    let beta = F128::new(17, 55);
    let word = |i: usize, j: usize| F64(((i * 16 + j) as u64).wrapping_mul(0x9e3779b97f4a7c15));
    let n = 1024 + 256 + 8 + 1;
    let mut tiles = Vec::new();
    let mut stack = Vec::new();
    for (bits, start) in shape::blocks(n as u64) {
        stack.push(F64(97));
        tiles.push(Tile {
            component: 7,
            instance_bits: bits as u8,
            local: Interval {
                offset: 0,
                free_bits: 10,
            },
            source_offset: stack.len() as u64 * 64,
        });
        for j in 0..16 {
            stack.extend((0..1 << bits).map(|i| word(start as usize + i, j)));
        }
    }
    let tiles = tiles.iter().rev().collect::<Vec<_>>();
    let columns = Columns::new(&tiles, n, 16, stack.len()).unwrap();
    let mut actual = vec![F128::ZERO; n];
    for (i, dst) in actual.chunks_mut(1024).enumerate() {
        columns.mul256_fingerprints(&stack, n, 7, &gamma, beta, i * 1024, dst);
    }
    for (i, value) in actual.into_iter().enumerate() {
        let expected = gamma[2..18]
            .iter()
            .enumerate()
            .fold(beta + gamma[1].mul_base(F64(7)), |sum, (lane, g)| {
                sum + g.mul_base(word(i, lane))
            });
        assert_eq!(value, expected, "row {i}");
    }
}

#[test]
fn incomplete_and_unsupported_tiles_keep_original_witness() {
    let a = Tile {
        component: 0,
        instance_bits: 2,
        local: Interval {
            offset: 0,
            free_bits: 7,
        },
        source_offset: 0,
    };
    assert!(Columns::new(&[], 4, 0, 0).is_some());
    assert!(Columns::new(&[&a], 4, 2, 8).is_some());
    assert!(Columns::new(&[&a], 4, 1, 8).is_none());
    assert!(Columns::new(&[&a], 4, 3, 12).is_none());
    assert!(Columns::new(&[&a], 5, 2, 10).is_none());
    assert!(Columns::new(&[&a, &a], 4, 2, 16).is_none());
    for other in [
        Tile {
            instance_bits: 3,
            ..a
        },
        Tile {
            instance_bits: 1,
            ..a
        },
        Tile {
            source_offset: 1,
            ..a
        },
        Tile {
            source_offset: 64,
            ..a
        },
        Tile {
            local: Interval {
                offset: 1,
                ..a.local
            },
            ..a
        },
        Tile {
            local: Interval {
                free_bits: 5,
                ..a.local
            },
            ..a
        },
    ] {
        assert!(Columns::new(&[&other], 4, 2, 8).is_none());
    }
}
