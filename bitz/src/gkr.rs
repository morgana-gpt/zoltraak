// Adapted from worldfnd/BitZ 266d87f, MIT, Copyright 2026 World Foundation. See LICENSE-BITZ.
use rayon::prelude::*;
use std::ops::Range;
use transcript::{ProverState, VerifierState};

use crate::matrix::BitMatrix;
use crate::{challenge, pair, send};
use common::SecurityLevel;
use primitives::field::{F128 as Field, F128Unreduced as Wide256, F128x8 as V, Prod8};

const CUBIC_GRINDING_LABEL: &[u8] = b"gkr/cubic/v1";

/// Matches `poly`'s `PARALLEL_FOLD_THRESHOLD`, chosen for the same per-round
/// MLE-fold shape.
const PARALLEL_MIN_LANES: usize = 1 << 12;

// Grouping two halves per job amortizes its extra setup on large rounds.
const FUSE_MIN_LANES: usize = 1 << 15;

/// Proves the layer-by-layer sumcheck reduction from a claim at `point`
/// (an evaluation point on the output layer) down to a claim on the leaves.
///
/// Points are little-endian, as in `poly`'s tables: `point[i]` is the
/// coordinate of index bit `i`. Every layer adds one coordinate, at the top.
///
/// # Panics
///
/// If `point` does not have a coordinate per tree bit: the output layer has
/// one value per tree.
#[must_use]
#[tracing::instrument(name = "Prove GKR", skip_all)]
pub fn gpgkr_prove(
    ps: &mut ProverState,
    point: &[Field],
    bits: BitMatrix<'_>,
    row_images: &[Field],
    scratch: &mut Box<[Field]>,
    live: usize,
    security: SecurityLevel,
) -> (Vec<Field>, Field) {
    assert_eq!(row_images.len(), bits.dim2());
    let mut lut_layers = LutLayers::new(bits, row_images, live);
    let mut point = point.to_owned();
    // For N live leaves, layer 4 and above fit in N/8 fields. At
    // 256 MiB, delay expansion one more round in each lookup layer.
    // Long rows also amortize byte products for layer 3. Then we can
    // start at layer 5 and regenerate layer 4, halving peak scratch.
    let size = live * row_images.len() / 8;
    let extra_round = size * size_of::<Field>() >= 256 << 20;
    let compact = extra_round && lut_layers.piece() >= BYTE_BUCKET_MIN;
    let size = size >> usize::from(compact);
    let init = tracing::info_span!("BitZ scratch", elements = size).entered();
    if scratch.len() < size {
        // The old contents have no readers. Drop them before allocating
        // a larger buffer, without copying the prefix or doubling capacity.
        drop(std::mem::take(scratch));
        // Request zeroed pages so large fresh mappings can take their
        // first writes in the parallel product kernels.
        const {
            let Field { c0, c1 } = Field::ZERO;
            let _: [u64; 2] = [c0, c1];
            assert!(c0 == 0 && c1 == 0);
        }
        let fields = Box::<[Field]>::new_zeroed_slice(size);
        // SAFETY: Field consists solely of two u64s, as checked above.
        // All-zero bytes therefore represent a valid Field::ZERO.
        *scratch = unsafe { fields.assume_init() };
    }
    drop(init);
    let bound_children = &mut scratch[..size];
    let mut width = size / 2;
    if compact {
        product_layer::<LAYER3>(&lut_layers, &mut bound_children[..width]);
    } else {
        product_layer::<LAYER2>(&lut_layers, &mut bound_children[..width]);
    }
    let mut offset = 0;
    while width > 2 * live {
        let (src, tail) = bound_children[offset..].split_at_mut(width);
        offset += width;
        width /= 2;
        fold_layer(src, &mut tail[..width]);
    }
    // Every layer below adds a coordinate, so this fixes the length of every
    // point after it.
    assert_eq!(
        point.len(),
        lut_layers.log_trees,
        "the output has one value per tree, so the point has a coordinate per tree bit"
    );
    // The leaves' sumcheck has the largest point, a coordinate per index bit
    // of its parent, layer 1.
    let mut eq_memory = EqMemory::new(lut_layers.nodes::<LAYER1>(), lut_layers.eq_split());
    loop {
        let children = &mut bound_children[offset..offset + width];
        (point, _) = prove_layer(ps, &mut eq_memory, &point, children, &lut_layers, security);
        if offset == 0 {
            break;
        }
        width *= 2;
        offset -= width;
    }
    // The upper layers are spent. Reuse their space for the last
    // dense layer, then use lookup rounds until each new layer fits.
    if compact {
        product_layer::<LAYER2>(&lut_layers, bound_children);
    } else {
        product_layer::<LAYER1>(&lut_layers, bound_children);
    }
    let (point, _) = prove_layer(
        ps,
        &mut eq_memory,
        &point,
        bound_children,
        &lut_layers,
        security,
    );
    let point = if compact {
        prove_lut_layer::<LAYER3>(
            ps,
            &mut eq_memory,
            &point,
            &mut lut_layers,
            bound_children,
            true,
            security,
        )
        .0
    } else {
        point
    };
    let (point, _) = prove_lut_layer::<LAYER2>(
        ps,
        &mut eq_memory,
        &point,
        &mut lut_layers,
        bound_children,
        extra_round,
        security,
    );
    let (point, _) = prove_lut_layer::<LAYER1>(
        ps,
        &mut eq_memory,
        &point,
        &mut lut_layers,
        bound_children,
        extra_round,
        security,
    );
    prove_lut_layer::<LEAVES>(
        ps,
        &mut eq_memory,
        &point,
        &mut lut_layers,
        bound_children,
        extra_round,
        security,
    )
}

/// Proves `c = Σ_x eq(z, x) · L(x) · R(x)` for the halves `L`, `R` of
/// `children`, one round per coordinate of `point`, top first. Round `i`
/// sends `sum_i(b)` and its leading coefficient `sum_i(∞)`, where `b` is the
/// boolean point that [`sends_one`] picks, `s_i(X) = eq(z_i, X) · sum_i(X)`,
/// and `sum_i` carries `eq_bound = Π_{j > i} eq(z_j, r_j)` from the rounds
/// already bound. Returns the point `(r, t)` on `children` and the claim
/// `W(r, t) = L(r) + t · (R(r) - L(r))`.
fn prove_layer(
    ps: &mut ProverState,
    eq_memory: &mut EqMemory,
    point: &[Field],
    children: &mut [Field],
    layout: &LutLayers,
    security: SecurityLevel,
) -> (Vec<Field>, Field) {
    let eq_tables = eq_memory.tables(point);
    // The top index bit of `children` picks the half: `L`, then `R`.
    let mid = children.len() / 2;
    let (left, right) = children.split_at_mut(mid);
    prove_rounds(
        ps,
        &eq_tables,
        point,
        &[],
        (left, right),
        layout,
        security,
        None,
    )
}

/// Finish a layer from its materialized halves. The highest coordinates
/// may already have been bound in the lookup tables. `bound` holds those
/// challenges in point order, low coordinate first. When the preceding pass
/// also computed the first two sums, `pending` holds them before scaling
/// by `eq_bound` and adding the omitted trees.
fn prove_rounds(
    ps: &mut ProverState,
    eq_tables: &SplitEqTables,
    point: &[Field],
    bound: &[Field],
    (left, right): (&mut [Field], &mut [Field]),
    layout: &LutLayers,
    security: SecurityLevel,
    mut pending: Option<(Wide256, Wide256)>,
) -> (Vec<Field>, Field) {
    let n = point.len();
    let mut next_point = vec![Field::ZERO; n + 1];
    let split = n - bound.len();
    let (remaining, suffix) = point.split_at(split);
    next_point[split..n].copy_from_slice(bound);
    let mut eq_bound = bound
        .iter()
        .zip(suffix)
        .fold(Field::ONE, |e, (&r, &z)| e * eq_factor(r, z));

    // Each omitted tree has L = R = 1 throughout the row rounds.
    // Its slope vanishes. The outer eq weights sum to one, hence the
    // constant correction for *all* omitted nodes is one suffix sum.
    let columns = 1usize << layout.log_trees;
    let padded = layout.live < columns;
    let missing = if padded && remaining.len() > layout.log_trees {
        eq_tables.round(layout.log_trees).inner[layout.live..]
            .iter()
            .copied()
            .sum()
    } else {
        Field::ZERO
    };
    let mut tail = vec![Field::ONE; if padded { 2 * columns } else { 0 }];
    let mut tail = Some(tail.as_mut_slice());
    let (mut left, mut right) = (&mut left[..], &mut right[..]);
    for (i, &z) in remaining.iter().enumerate().rev() {
        // Expand just the last two column vectors before binding columns.
        if padded && i + 1 == layout.log_trees {
            let (l, r) = tail.take().unwrap().split_at_mut(columns);
            l[..layout.live].copy_from_slice(left);
            r[..layout.live].copy_from_slice(right);
            (left, right) = (l, r);
        }
        // `x_i = 0` in the low half of each, `x_i = 1` in the high half.
        let compact = padded && i >= layout.log_trees;
        let half = if compact {
            layout.live << (i - layout.log_trees)
        } else {
            1 << i
        };
        let (left0, left1) = left.split_at_mut(half);
        let (right0, right1) = right.split_at_mut(half);

        // Branch once per round: `round_sums` takes `b` as a const generic,
        // so the hot fold has no per-element check.
        let mut eq = eq_tables.round(i);
        if compact {
            eq.inner = &eq.inner[..layout.live];
        }
        let (sum_b, sum_inf) = if let Some(s) = pending.take() {
            s
        } else if sends_one(z) {
            round_sums::<true>(left0, left1, right0, right1, eq)
        } else {
            round_sums::<false>(left0, left1, right0, right1, eq)
        };
        let at_b = sum_b.reduce() + if compact { missing } else { Field::ZERO };
        send(ps, [eq_bound * at_b, eq_bound * sum_inf.reduce()]);

        ps.grind(CUBIC_GRINDING_LABEL, security.grinding_bits(3));
        let r = challenge(ps.verifier_message());
        // Bind once the challenge is known. The next round can use these
        // same vectors immediately, until we need to expand the padded tail.
        if i > layout.log_trees && half >= FUSE_MIN_LANES {
            let mut next = eq_tables.round(i - 1);
            if compact {
                next.inner = &next.inner[..layout.live];
            }
            pending = Some(if sends_one(remaining[i - 1]) {
                bind_sum::<true>(r, left0, left1, right0, right1, next)
            } else {
                bind_sum::<false>(r, left0, left1, right0, right1, next)
            });
        } else {
            bind(r, left0, left1, right0, right1);
        }
        left = &mut left[..half];
        right = &mut right[..half];

        next_point[i] = r;
        eq_bound *= eq_factor(r, z);
    }

    let (left_r, right_r) = (left[0], right[0]);
    send(ps, [left_r, right_r]);
    let t = challenge(ps.verifier_message());
    next_point[n] = t;
    (next_point, interpolate(left_r, right_r, t))
}

/// `Σ eq · L(b) · R(b)` and `Σ eq · ΔL · ΔR` over the free variables: the
/// round's sum at the boolean point `b` (`1` if `AT_ONE`) and its leading
/// coefficient, without `eq_bound` and left unreduced.
///
/// Above the split, the positions are summed in parts of at most
/// `PARALLEL_MIN_LANES`, each within one block: first under the inner
/// weights, then the part's sums are multiplied by its block's outer weight.
#[tracing::instrument(name = "Accumulate round coefficients", level = "debug", skip_all)]
fn round_sums<const AT_ONE: bool>(
    left0: &[Field],
    left1: &[Field],
    right0: &[Field],
    right1: &[Field],
    eq: EqFactors,
) -> (Wide256, Wide256) {
    let at = |v0: Field, v1: Field| if AT_ONE { v1 } else { v0 };
    debug_assert_eq!(eq.inner.len() * eq.outer.len(), left0.len());

    // The last round has a single summand, and `eq` there is the empty
    // product `1`: no multiplication by it, and too few for two lanes.
    if eq.inner.len() == 1 {
        let (l0, l1, r0, r1) = (left0[0], left1[0], right0[0], right1[0]);
        return (
            Field::mul_unreduced(at(l0, l1), at(r0, r1)),
            Field::mul_unreduced(l1 + l0, r1 + r0),
        );
    }

    // Split suffix blocks stay intact so one outer multiply covers
    // all eight-lane accumulators in a block.
    let n = eq.inner.len();
    if n < 8 {
        let mut out = no_sums();
        for i in 0..n {
            out.0 ^= (eq.inner[i] * at(left0[i], left1[i])).mul_unreduced(at(right0[i], right1[i]));
            out.1 ^= (eq.inner[i] * (left0[i] + left1[i])).mul_unreduced(right0[i] + right1[i]);
        }
        return out;
    }
    let block = |j: usize| {
        let start = j * n;
        let left = vectors(&left0[start..start + n]).zip(vectors(&left1[start..start + n]));
        let right = vectors(&right0[start..start + n]).zip(vectors(&right1[start..start + n]));
        block_sums::<AT_ONE>(eq.inner, eq.outer[j], left.zip(right))
    };
    if left0.len() <= PARALLEL_MIN_LANES || rayon::current_num_threads() == 1 {
        (0..eq.outer.len()).map(block).fold(no_sums(), add_sums)
    } else {
        (0..eq.outer.len())
            .into_par_iter()
            .with_min_len((PARALLEL_MIN_LANES / n).max(1))
            .map(block)
            .reduce(no_sums, add_sums)
    }
}

fn vectors(xs: &[Field]) -> impl Iterator<Item = V> {
    xs.as_chunks::<8>().0.iter().map(V::from_array)
}

/// Accumulate the two coefficients for a block of eight-lane vectors.
/// Both the read-only and the fused folding pass feed this same loop.
fn block_sums<const AT_ONE: bool>(
    inner: &[Field],
    outer: Field,
    pairs: impl Iterator<Item = ((V, V), (V, V))>,
) -> (Wide256, Wide256) {
    let mut raw = Prod8::ZERO;
    let mut diff = Prod8::ZERO;
    for (((x, y), (u, v)), w) in pairs.zip(inner.as_chunks::<8>().0) {
        let e = V::from_array(w);
        raw ^= (e * if AT_ONE { y } else { x }).mul_unreduced(if AT_ONE { v } else { u });
        diff ^= (e * (x + y)).mul_unreduced(u + v);
    }
    (
        outer.mul_unreduced(raw.reduce()),
        outer.mul_unreduced(diff.reduce()),
    )
}

/// Combine a large round's bind with the next round's coefficient pass.
/// Split both the source and destination at the next round's midpoint.
/// Each job writes the four slices for its own block in the low halves.
fn bind_sum<const AT_ONE: bool>(
    r: Field,
    left: &mut [Field],
    left_hi: &[Field],
    right: &mut [Field],
    right_hi: &[Field],
    eq: EqFactors,
) -> (Wide256, Wide256) {
    let half = left.len() / 2;
    let n = eq.inner.len();
    debug_assert_eq!(n * eq.outer.len(), half);
    debug_assert!(n.is_multiple_of(8));
    let (a, b) = left.split_at_mut(half);
    let (c, d) = right.split_at_mut(half);
    let (a1, b1) = left_hi.split_at(half);
    let (c1, d1) = right_hi.split_at(half);
    (
        a.par_chunks_exact_mut(n),
        b.par_chunks_exact_mut(n),
        c.par_chunks_exact_mut(n),
        d.par_chunks_exact_mut(n),
        a1.par_chunks_exact(n),
        b1.par_chunks_exact(n),
        c1.par_chunks_exact(n),
        d1.par_chunks_exact(n),
        eq.outer.par_iter(),
    )
        .into_par_iter()
        .with_min_len((PARALLEL_MIN_LANES / n).max(1))
        .map(|(a, b, c, d, a1, b1, c1, d1, &outer)| {
            let rr = V::splat(r);
            fn fold<'a>(a: &'a mut [Field], b: &'a [Field], rr: V) -> impl Iterator<Item = V> + 'a {
                a.as_chunks_mut::<8>()
                    .0
                    .iter_mut()
                    .zip(b.as_chunks::<8>().0)
                    .map(move |(a, b)| {
                        let x = V::from_array(a);
                        let result = x + rr * (x + V::from_array(b));
                        *a = result.to_array();
                        result
                    })
            }
            let left = fold(a, a1, rr).zip(fold(b, b1, rr));
            let right = fold(c, c1, rr).zip(fold(d, d1, rr));
            block_sums::<AT_ONE>(eq.inner, outer, left.zip(right))
        })
        .reduce(no_sums, add_sums)
}

/// A round's two sums before any term: `(0, 0)`.
fn no_sums() -> (Wide256, Wide256) {
    (Wide256::ZERO, Wide256::ZERO)
}

/// The sums of two parts of a round.
fn add_sums(
    (x_b, x_inf): (Wide256, Wide256),
    (y_b, y_inf): (Wide256, Wide256),
) -> (Wide256, Wide256) {
    (x_b ^ y_b, x_inf ^ y_inf)
}

/// A block's sums under the inner weights, times its outer weight `e`.
fn scale_sums(e: Field, (sum_b, sum_inf): (Wide256, Wide256)) -> (Wide256, Wide256) {
    (
        Field::mul_unreduced(e, sum_b.reduce()),
        Field::mul_unreduced(e, sum_inf.reduce()),
    )
}

/// Binds the variable that splits each pair of halves to `r`, writing the
/// result over the low halves.
fn bind(r: Field, left0: &mut [Field], left1: &[Field], right0: &mut [Field], right1: &[Field]) {
    let fold = |a: &mut [Field], b: &[Field]| {
        if a.len() < 8 {
            for (x, y) in a.iter_mut().zip(b) {
                *x += r * (*x + *y);
            }
            return;
        }
        let rr = V::splat(r);
        for (dst, src) in a
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .zip(b.as_chunks::<8>().0)
        {
            let x = V::from_array(dst);
            *dst = (x + rr * (x + V::from_array(src))).to_array();
        }
    };
    if left0.len() <= PARALLEL_MIN_LANES || rayon::current_num_threads() == 1 {
        fold(left0, left1);
        fold(right0, right1);
    } else {
        let n = PARALLEL_MIN_LANES;
        left0
            .par_chunks_mut(n)
            .zip(left1.par_chunks(n))
            .chain(right0.par_chunks_mut(n).zip(right1.par_chunks(n)))
            .for_each(|(x, y)| fold(x, y))
    }
}

/// The LUT-backed layers, by their index in the tree. Each names the
/// sumcheck whose children it is.
const LEAVES: usize = 0;
const LAYER1: usize = 1;
const LAYER2: usize = 2;
const LAYER3: usize = 3;
// After binding one variable in the leaves, each nibble holds two
// interpolated values. Their addresses match layer 1, but their masks differ.
const BOUND_LEAVES: usize = 4;

/// Where a LUT round reads its operands `l0, l1, r0, r1`.
/// Operand `o` at position `k` in layout `LAYER` is nibble
/// `k + STREAM[LAYER][o] · stride`, masked by `MASK[LAYER][o]`, in its lookup
/// table. [`LutLayers::pairs`] says why.
const STREAM: [[usize; 4]; 5] = [
    [0, 0, 0, 0],
    [0, 1, 0, 1],
    [0, 1, 2, 3],
    [0, 1, 2, 3],
    [0, 1, 0, 1],
];
const MASK: [[usize; 4]; 5] = [
    [0b0001, 0b0010, 0b0100, 0b1000],
    [0b0101, 0b0101, 0b1010, 0b1010],
    [0b1111; 4],
    [0b1111; 4],
    [0b0011, 0b0011, 0b1100, 0b1100],
];

/// Layers 0 to 2 in their lookup tables, as round 1 of their sumchecks reads
/// them: layer-2 node `k = (g << s) | c` is nibble `k` of the matrix, looked
/// up in the lookup table of node position `g`, which all `2^s` trees share.
struct LutLayers {
    /// Prefix of physically stored trees in each scratch row.
    live: usize,
    /// The nibbles of the layer-2 nodes; see [`LutLayers::new`].
    matrix: Vec<u128>,
    /// Stored nibbles per lookup table. The logical width stays 2^log_trees.
    row_stride: usize,
    luts: Vec<[Field; LUT_ENTRIES]>,
    /// `s`: a lookup table's run of nibbles holds one per tree.
    log_trees: usize,
}

impl LutLayers {
    fn new(matrix: BitMatrix<'_>, images: &[Field], live: usize) -> Self {
        // Leaf `(b << s) | c` is `images[b]` where `bit(c, b)` is set and one
        // elsewhere: the low `s` index bits pick one of the `2^s` trees and
        // the rest are the leaf's position in it. Each layer folds the top
        // position bit, so tree `c` multiplies the images `bit(c, ·)` selects.
        //
        // Layers 0 to 2 are looked up in 16-entry lookup tables, one per four
        // images, and the four leaves under a layer-2 node are a quarter of
        // the positions apart, so the top two position bits are split off and
        // moved below the tree bits. After the transpose, layer-2 node
        // position `g` is one contiguous run, a nibble per tree in ascending
        // order, and nibble `c` of it holds `bit(c, g + q·n)` at bit `q`, `n`
        // being a quarter of the images: the four leaves under layer-2 node
        // `(g << s) | c`.
        let log_dim2 = matrix.log_dim2() - 2;
        let matrix = matrix.reshape(log_dim2);
        let trees = matrix.dim1() / NIBBLE_BITS;
        let log_trees = trees.ilog2() as usize;
        // `pairs` reads whole words of one lookup table's run.
        assert!(
            1 << log_trees >= NIBBLES_IN_WORD,
            "each lookup table needs at least a word of nibbles"
        );
        assert!(live > 0 && live <= trees && live.is_multiple_of(NIBBLES_IN_WORD));
        // Each tree occupies four adjacent rows before transposition. Round
        // to 128 bits to retain the wide kernel even for odd counts of u64s.
        let row_stride = live
            .next_multiple_of(u128::BITS as usize / NIBBLE_BITS)
            .min(trees);
        Self {
            live,
            matrix: matrix.transpose_prefix(row_stride * NIBBLE_BITS),
            row_stride,
            luts: lower_luts(images),
            log_trees,
        }
    }

    /// The last layer is the final reader of these tables. Replace each
    /// entry by the product of its two interpolated leaf values. Masking
    /// away one pair of bits makes that side interpolate (1, 1), so the
    /// same table also returns either value alone. No per-tree writes.
    fn bind_leaves(&mut self, r: Field) {
        self.luts
            .par_iter_mut()
            .with_min_len(PARALLEL_MIN_LANES / LUT_ENTRIES)
            .for_each(|lut| {
                let left: [_; 4] = std::array::from_fn(|i| interpolate(lut[i & 1], lut[i & 2], r));
                let right: [_; 4] =
                    std::array::from_fn(|i| interpolate(lut[(i & 1) << 2], lut[(i & 2) << 2], r));
                *lut = std::array::from_fn(|i| left[i & 3] * right[i >> 2]);
            });
    }

    /// The nibbles, a word at a time.
    fn words(&self) -> &[u64] {
        // Read as `u64`s: on a little-endian target, bit `i` of the words is
        // bit `i` of the `u64`s too.
        const { assert!(cfg!(target_endian = "little")) };
        bytemuck::cast_slice(&self.matrix[..])
    }

    /// Layer 2 has one node per nibble. Each subsequent layer halves it.
    fn nodes<const LAYER: usize>(&self) -> usize {
        let per_word = const {
            match LAYER {
                LEAVES => NIBBLES_IN_WORD * 4,
                LAYER1 | BOUND_LEAVES => NIBBLES_IN_WORD * 2,
                LAYER2 => NIBBLES_IN_WORD,
                LAYER3 => NIBBLES_IN_WORD / 2,
                _ => panic!("unknown lookup layout"),
            }
        };
        // Stream offsets and equality weights still span the padded domain.
        let logical_words = (self.luts.len() << self.log_trees) / NIBBLES_IN_WORD;
        logical_words * per_word
    }

    /// Positions handled as one piece in a LUT round. A piece never
    /// spans two lookup tables.
    fn piece(&self) -> usize {
        if self.live == 1 << self.log_trees {
            self.live.min(PARALLEL_MIN_LANES)
        } else {
            self.live
        }
    }
    fn eq_split(&self) -> usize {
        if self.live == 1 << self.log_trees {
            self.piece().ilog2() as usize
        } else {
            self.log_trees
        }
    }

    /// Scratch stores only live nodes. Lookup offsets still address the
    /// complete transposed bit matrix, so skip the suffix of every LUT run.
    fn pieces(&self, half: usize) -> impl IndexedParallelIterator<Item = Range<usize>> + use<> {
        let piece = self.piece();
        let stride = if self.live == 1 << self.log_trees {
            piece
        } else {
            1 << self.log_trees
        };
        (0..half / piece)
            .into_par_iter()
            .with_min_len((PARALLEL_MIN_LANES / piece).max(1))
            .map(move |i| i * stride..i * stride + piece)
    }

    /// The pairs that a LUT round binds at `positions`, which lie in one lookup
    /// table's run and start and end on a word: per position, the nibbles of
    /// its operands `l0, l1, r0, r1`, unmasked, and each operand's lookup
    /// table.
    ///
    /// Each round binds the highest remaining index bit. A node pairs
    /// with its partner `stride` nodes later, where `stride` is the number of
    /// positions in this round:
    /// - Layer 3: two reads, half a nibble array apart, give the two
    ///   layer-2 factors of each node at k, k + stride, …, k + 3·stride.
    /// - Layer 2: a nibble is one node. The left pair is nibbles `k` and
    ///   `k + stride`, and the right pair the two half the layer on,
    ///   `k + 2·stride` and `k + 3·stride`.
    /// - Layer 1: a nibble holds a left node, bits 0 and 2, and a right node,
    ///   bits 1 and 3. Both of their partners sit in nibble `k + stride`.
    /// - Bound leaves: the same addresses as layer 1, with the left
    ///   value in bits 0 and 1 and the right in bits 2 and 3.
    /// - Leaves: a nibble holds both pairs, bits 0 and 1 for the left child
    ///   and bits 2 and 3 for the right, so every operand reads nibble `k`.
    ///
    /// The words each operand reads are zipped, and every tuple of words
    /// gives its 16 positions, one item per word. Callers zip the words with
    /// 16-position chunks of their own data and loop over the positions
    /// inside: flattened here and zipped per position, the loop becomes a
    /// per-position state machine that LLVM does not unroll.
    fn pairs<const LAYER: usize>(
        &self,
        positions: Range<usize>,
    ) -> (
        [&[Field; LUT_ENTRIES]; 4],
        impl Iterator<Item = impl Iterator<Item = [usize; 4]>> + '_,
    ) {
        let (luts, words) = self.pair_words::<LAYER>(positions);
        (luts, words.map(nibbles))
    }

    fn pair_words<const LAYER: usize>(
        &self,
        positions: Range<usize>,
    ) -> (
        [&[Field; LUT_ENTRIES]; 4],
        impl Iterator<Item = [u64; 4]> + '_,
    ) {
        // Half the parent's nodes, which are half the layer's.
        let stride = self.nodes::<LAYER>() / 4;
        let (words, len) = (self.words(), positions.len() / NIBBLES_IN_WORD);
        let at = STREAM[LAYER].map(|q| positions.start + q * stride);
        let luts = at.map(|k| &self.luts[k >> self.log_trees]);
        // Each piece stays within one lookup row. Rebase its start once,
        // leaving all logical positions and lookup indices unchanged.
        let width = 1 << self.log_trees;
        let [l0, l1, r0, r1] = at.map(|k| {
            let start = if self.row_stride == width {
                k
            } else {
                let column = k & (width - 1);
                assert!(column + positions.len() <= self.live);
                (k >> self.log_trees) * self.row_stride + column
            };
            &words[start / NIBBLES_IN_WORD..][..len]
        });
        let words = l0
            .iter()
            .zip(l1)
            .zip(r0)
            .zip(r1)
            .map(|(((&a, &b), &c), &d)| [a, b, c, d]);
        (luts, words)
    }
}

fn nibbles(words: [u64; 4]) -> impl Iterator<Item = [usize; 4]> {
    (0..NIBBLES_IN_WORD).map(move |i| words.map(|word| (word >> (NIBBLE_BITS * i)) as usize & 0xF))
}

/// Prove a round from the lookup tables. Missing columns remain identity
/// products throughout. The previous challenges in `bound` are ordered
/// from the most recent to the first, as in [`prove_rounds`].
fn lut_round<const LAYER: usize>(
    ps: &mut ProverState,
    eq: EqFactors,
    z: Field,
    eq_bound: Field,
    lut_layers: &LutLayers,
    bound: &[Field],
    security: SecurityLevel,
) -> Field {
    let missing: Field = eq
        .inner
        .get(lut_layers.live..)
        .unwrap_or_default()
        .iter()
        .copied()
        .sum();
    let (sum_b, sum_inf) = if sends_one(z) {
        lut_sums::<LAYER, true>(lut_layers, eq, bound)
    } else {
        lut_sums::<LAYER, false>(lut_layers, eq, bound)
    };
    send(
        ps,
        [
            eq_bound * (sum_b.reduce() + missing),
            eq_bound * sum_inf.reduce(),
        ],
    );
    ps.grind(CUBIC_GRINDING_LABEL, security.grinding_bits(3));
    challenge(ps.verifier_message())
}

/// Start the dense sumchecks with the same number of children.
/// Four nibbles per lookup require one bind in layer 2, two in layer 1
/// and three in the leaves. Eight nibbles bind one more variable and
/// allow layer 3 to use one lookup round too.
fn prove_lut_layer<const LAYER: usize>(
    ps: &mut ProverState,
    eq_memory: &mut EqMemory,
    point: &[Field],
    lut_layers: &mut LutLayers,
    bound_children: &mut [Field],
    extra_round: bool,
    security: SecurityLevel,
) -> (Vec<Field>, Field) {
    let eq_tables = eq_memory.tables(point);
    let rounds = 3 - LAYER + usize::from(extra_round);
    let start = point.len() - rounds;
    let challenges = &mut [Field::ZERO; 4][..rounds];
    let mut eq_bound = Field::ONE;
    for j in (0..rounds).rev() {
        let i = start + j;
        let r = lut_round::<LAYER>(
            ps,
            eq_tables.round(i),
            point[i],
            eq_bound,
            lut_layers,
            &challenges[j + 1..],
            security,
        );
        if LAYER == LEAVES && j == rounds - 1 {
            lut_layers.bind_leaves(r);
        }
        challenges[j] = r;
        eq_bound *= eq_factor(r, point[i]);
    }

    let half = lut_layers.live << (start - lut_layers.log_trees);
    let (left, right) = bound_children[..2 * half].split_at_mut(half);
    let piece = lut_layers.piece();
    let weights = [Field::ONE + challenges[0], challenges[0]];
    let expand = |left: &mut [Field], right: &mut [Field], positions: Range<usize>| {
        let bound = &challenges[1..];
        if LAYER == LAYER3 {
            let (words, lookup) = layer3_words(lut_layers, positions, Some(weights));
            let pairs = words.map(|w| (0..NIBBLES_IN_WORD).map(move |i| (w, i)));
            bind_piece(left, right, pairs, |(w, i)| lookup(w, i));
        } else if extra_round {
            if positions.len() >= BYTE_BUCKET_MIN {
                let (words, lookup) = byte_eighths::<LAYER>(lut_layers, positions, bound, weights);
                let pairs = words.map(|w| (0..NIBBLES_IN_WORD).map(move |i| (w, i)));
                bind_piece(left, right, pairs, |(w, i)| lookup(w, i));
            } else {
                let (pairs, lookup) = eighths::<LAYER>(lut_layers, positions, bound, weights);
                bind_piece(left, right, pairs, lookup);
            }
        } else {
            let (luts, pairs) = lut_layers.pairs::<LAYER2>(positions);
            if LAYER == LAYER2 {
                let cache: [[Field; LUT_ENTRIES]; 4] =
                    std::array::from_fn(|j| std::array::from_fn(|i| weights[j % 2] * luts[j][i]));
                bind_piece(left, right, pairs, |idx| {
                    std::array::from_fn(|i| cache[i][idx[i]])
                });
            } else {
                let lookup = quarter_lookup::<LAYER>(luts, bound, weights);
                bind_piece(left, right, pairs, lookup);
            }
        }
    };
    // A pair of lookup pieces supplies all four inputs of a coefficient
    // block. Accumulate while those pieces are still hot. Their source
    // addresses differ by the full stride even when scratch omits padding.
    let pending = if half >= FUSE_MIN_LANES && start > lut_layers.log_trees {
        let (a, b) = left.split_at_mut(half / 2);
        let (c, d) = right.split_at_mut(half / 2);
        let eq = eq_tables.round(start - 1);
        let stride = 1usize << (start - 1);
        debug_assert_eq!(piece * eq.outer.len(), half / 2);
        let is_one = sends_one(point[start - 1]);
        Some(
            (
                a.par_chunks_exact_mut(piece),
                b.par_chunks_exact_mut(piece),
                c.par_chunks_exact_mut(piece),
                d.par_chunks_exact_mut(piece),
                lut_layers.pieces(half / 2),
                eq.outer.par_iter(),
            )
                .into_par_iter()
                .map(|(a, b, c, d, pos, &outer)| {
                    let next = pos.start + stride..pos.end + stride;
                    expand(a, c, pos);
                    expand(b, d, next);
                    let entries = vectors(a).zip(vectors(b)).zip(vectors(c).zip(vectors(d)));
                    if is_one {
                        block_sums::<true>(&eq.inner[..piece], outer, entries)
                    } else {
                        block_sums::<false>(&eq.inner[..piece], outer, entries)
                    }
                })
                .reduce(no_sums, add_sums),
        )
    } else {
        left.par_chunks_mut(piece)
            .zip(right.par_chunks_mut(piece))
            .zip(lut_layers.pieces(half))
            .for_each(|((left, right), positions)| expand(left, right, positions));
        None
    };
    prove_rounds(
        ps,
        &eq_tables,
        point,
        challenges,
        (left, right),
        lut_layers,
        security,
        pending,
    )
}

/// The LUT round's sum at the boolean point `b` (`1` if `AT_ONE`) and its leading
/// coefficient, unreduced, as [`round_sums`] gives them. The first rounds
/// use buckets of 16 keys. Long runs of four nibbles use buckets of 256
/// keys. Shorter runs and the eight-nibble round use direct products.
#[tracing::instrument(name = "Accumulate LUT round coefficients", level = "debug", skip_all)]
fn lut_sums<const LAYER: usize, const AT_ONE: bool>(
    lut_layers: &LutLayers,
    eq: EqFactors,
    bound: &[Field],
) -> (Wide256, Wide256) {
    match (LAYER, bound) {
        (LAYER3, []) => piece_sums(lut_layers, eq, |layers, positions, inner| {
            let (words, lookup) = layer3_words(layers, positions, None);
            sum_words::<AT_ONE, _>(words, inner, |w, i| lookup(*w, i))
        }),
        (LEAVES, []) => piece_sums(lut_layers, eq, leaf_buckets::<AT_ONE>),
        (LEAVES, [_]) => piece_sums(lut_layers, eq, pair_buckets::<BOUND_LEAVES, AT_ONE>),
        (LAYER1, []) => piece_sums(lut_layers, eq, pair_buckets::<LAYER1, AT_ONE>),
        (LAYER2, []) | (LAYER1, [_]) | (LEAVES, [_, _]) => {
            piece_sums(lut_layers, eq, |layers, positions, inner| {
                let (luts, pairs) = layers.pair_words::<LAYER2>(positions);
                if inner.len() >= BYTE_BUCKET_MIN {
                    let lookup = quarter_lookup::<LAYER>(luts, bound, [Field::ONE; 2]);
                    quarter_buckets::<LAYER, AT_ONE>(pairs, inner, lookup)
                } else if LAYER == LAYER2 {
                    node_sums::<AT_ONE, _>(pairs.map(nibbles), inner, |idx| {
                        std::array::from_fn(|i| luts[i][idx[i]])
                    })
                } else {
                    let lookup = quarter_lookup::<LAYER>(luts, bound, [Field::ONE; 2]);
                    node_sums::<AT_ONE, _>(pairs.map(nibbles), inner, lookup)
                }
            })
        }
        (LAYER2, [_]) | (LAYER1, [_, _]) | (LEAVES, [_, _, _]) => {
            piece_sums(lut_layers, eq, |layers, positions, inner| {
                let weights = [Field::ONE; 2];
                if inner.len() >= BYTE_BUCKET_MIN {
                    let (words, lookup) = byte_eighths::<LAYER>(layers, positions, bound, weights);
                    sum_words::<AT_ONE, _>(words, inner, |w, i| lookup(*w, i))
                } else {
                    let (pairs, lookup) = eighths::<LAYER>(layers, positions, bound, weights);
                    node_sums::<AT_ONE, _>(pairs, inner, lookup)
                }
            })
        }
        _ => unreachable!("invalid lookup round"),
    }
}

/// Sum a LUT round one piece at a time: `sums` gives those of a piece under its
/// inner eq weights, which stay in cache, and the outer weight of the
/// piece's block joins them once.
fn piece_sums(
    lut_layers: &LutLayers,
    eq: EqFactors,
    sums: impl Fn(&LutLayers, Range<usize>, &[Field]) -> (Wide256, Wide256) + Sync,
) -> (Wide256, Wide256) {
    let block = eq.inner.len();
    // A piece lies in one block, as it lies in one lookup table's run.
    lut_layers
        .pieces(block.min(lut_layers.live) * eq.outer.len())
        .map(|positions| {
            let e = eq.outer[positions.start / block];
            let inner = &eq.inner[positions.start % block..][..positions.len()];
            scale_sums(e, sums(lut_layers, positions, inner))
        })
        .reduce(no_sums, add_sums)
}

/// The piece of round 1 for the leaves at `positions`, its weights in `eq`.
/// Every operand is one bit of the same nibble, so both sums are functions of
/// the nibble: each position adds its weight into its nibble's bucket, and
/// each of the 16 buckets is multiplied once.
fn leaf_buckets<const AT_ONE: bool>(
    lut_layers: &LutLayers,
    positions: Range<usize>,
    eq: &[Field],
) -> (Wide256, Wide256) {
    let ([lut, ..], pairs) = lut_layers.pairs::<LEAVES>(positions);
    // Use independent accumulators so repeated nibble values within a
    // word don't form a single load-XOR-store dependency chain.
    let mut partial = [[Field::ZERO; LUT_ENTRIES]; 4];
    for (word, eq) in pairs.zip(eq.as_chunks::<NIBBLES_IN_WORD>().0) {
        for (i, ([a, ..], &e)) in word.zip(eq).enumerate() {
            partial[i % 4][a] += e;
        }
    }
    let bucket =
        std::array::from_fn(|i| (partial[0][i] + partial[1][i]) + (partial[2][i] + partial[3][i]));
    // `L(b)·R(b)` is the node of bits 0 and 2, or 1 and 3, and `L(∞)·R(∞)` is
    // `(l1 − l0)(r1 − r0)`.
    let b_mask = if AT_ONE { 0b1010 } else { 0b0101 };
    let at_b = std::array::from_fn(|a| lut[a & b_mask]);
    let at_inf = std::array::from_fn(|a| {
        (lut[a & 0b0010] + lut[a & 0b0001]) * (lut[a & 0b1000] + lut[a & 0b0100])
    });
    (dot(&bucket, &at_b), dot(&bucket, &at_inf))
}

/// Layer 1 and the second leaf round both read two nibbles per position,
/// nibble `n0` and the nibble `n1` one stride later. In characteristic 2,
/// `(l1 − l0)(r1 − r0)` is `l0·r0 + l1·r1 + l1·r0 + l0·r1`, and each product
/// reads two disjoint 2-bit masks: 16 buckets each, keyed by the bits it
/// reads.
fn pair_buckets<const LAYER: usize, const AT_ONE: bool>(
    lut_layers: &LutLayers,
    positions: Range<usize>,
    eq: &[Field],
) -> (Wide256, Wide256) {
    // `l0` and `r0` read nibble `n0` in its lookup table, `l1` and `r1`
    // nibble `n1`.
    let ([lut0, lut1, ..], pairs) = lut_layers.pairs::<LAYER>(positions);
    let mut bucket = [[Field::ZERO; LUT_ENTRIES]; 4];
    // Cross terms take the left operand's bits from one nibble and the
    // right operand's bits from the other. The masks partition all four.
    let [l, _, r, _] = MASK[LAYER];
    let mut deposit = |n0: usize, n1: usize, e: Field| {
        bucket[0][n0] += e;
        bucket[1][n1] += e;
        bucket[2][(n1 & l) | (n0 & r)] += e;
        bucket[3][(n0 & l) | (n1 & r)] += e;
    };
    // For long runs, update one bucket per weight and scatter only the
    // 256 distinct nibble pairs. Alternate two tables so repeated bytes
    // don't form a single read-modify-write dependency chain.
    if eq.len() >= BYTE_BUCKET_MIN {
        let mut table = [[Field::ZERO; 256]; 2];
        for (word, eq) in pairs.zip(eq.as_chunks::<NIBBLES_IN_WORD>().0) {
            for (i, ([a, b, ..], &e)) in word.zip(eq).enumerate() {
                table[i % 2][a | (b << 4)] += e;
            }
        }
        for i in 0..256 {
            deposit(i & 15, i >> 4, table[0][i] + table[1][i]);
        }
    } else {
        for (word, eq) in pairs.zip(eq.chunks_exact(NIBBLES_IN_WORD)) {
            for ([n0, n1, ..], &e) in word.zip(eq) {
                deposit(n0, n1, e);
            }
        }
    }
    // `l0·r0`, `l1·r1`, `l1·r0` and `l0·r1` at every key.
    let product: [[Field; LUT_ENTRIES]; 4] = [
        *lut0,
        *lut1,
        std::array::from_fn(|x| lut1[x & l] * lut0[x & r]),
        std::array::from_fn(|x| lut0[x & l] * lut1[x & r]),
    ];
    // Product `b` is `l_b·r_b`.
    let b = usize::from(AT_ONE);
    let sums: [_; 4] = std::array::from_fn(|j| dot(&bucket[j], &product[j]));
    (sums[b], sums[0] ^ sums[1] ^ sums[2] ^ sums[3])
}

/// `Σ bucket · value`, unreduced.
fn dot(bucket: &[Field; LUT_ENTRIES], value: &[Field; LUT_ENTRIES]) -> Wide256 {
    bucket
        .iter()
        .zip(value)
        .fold(Wide256::ZERO, |acc, (&b, &v)| {
            acc ^ Field::mul_unreduced(b, v)
        })
}

/// Read four quarters of the nibble matrix. Layer 2 reads one node
/// per nibble. In the lower layers each nibble holds both a left and a
/// right value. The preceding round paired quarters 0 and 2, and 1 and 3.
/// Interpolate them at its challenge before combining the even and odd
/// quarters. Fold the weights of the new challenge into the same table.
fn quarter_lookup<const LAYER: usize>(
    luts: [&[Field; LUT_ENTRIES]; 4],
    bound: &[Field],
    weights: [Field; 2],
) -> impl Fn([usize; 4]) -> [Field; 4] + use<LAYER> {
    let [left, _, right, _] = MASK[if LAYER == LEAVES { BOUND_LEAVES } else { LAYER }];
    let cache: [[(Field, Field); LUT_ENTRIES]; 4] = std::array::from_fn(|j| {
        if LAYER == LAYER2 {
            return std::array::from_fn(|i| (weights[j % 2] * luts[j][i], Field::ZERO));
        }
        let r = bound[0];
        let weight = weights[j % 2] * if j < 2 { Field::ONE + r } else { r };
        // Each side reads only its two mask bits. Scale the seven
        // distinct entries before expanding the sixteen lookup keys.
        let mut scaled = [Field::ZERO; LUT_ENTRIES];
        for (i, x) in scaled.iter_mut().enumerate() {
            if i & left == i || i & right == i {
                *x = weight * luts[j][i];
            }
        }
        std::array::from_fn(|i| (scaled[i & left], scaled[i & right]))
    });
    move |indices| {
        let [a, b, c, d] = std::array::from_fn(|i| cache[i][indices[i]]);
        if LAYER == LAYER2 {
            [a.0, b.0, c.0, d.0]
        } else {
            [a.0 + c.0, b.0 + d.0, a.1 + c.1, b.1 + d.1]
        }
    }
}

// With at least four positions per possible byte, grouping the products
// amortizes the cost of visiting all 256 entries.
const BYTE_BUCKET_MIN: usize = 1024;

/// Pack every tree's left and right keys into separate nibbles.
/// Layer 2 already uses a whole nibble per operand. Lower layers
/// take two bits from each of two nibbles. The masks repeat 0101
/// for layer 1 or 0011 for bound leaves across the entire word.
fn operands<const LAYER: usize>(a: u64, b: u64) -> [u64; 2] {
    if LAYER == LAYER2 {
        return [a, b];
    }
    let shift = if LAYER == LAYER1 { 1 } else { 2 };
    let mask = u64::MAX / ((1 << shift) + 1);
    [
        (a & mask) | ((b & mask) << shift),
        ((a & !mask) >> shift) | (b & !mask),
    ]
}

/// Replicate key i in both operands, so a single lookup supplies
/// the left and right values for this key at both endpoints.
fn duplicate_key<const LAYER: usize>(i: usize) -> [usize; 2] {
    if LAYER == LAYER2 {
        return [i, i];
    }
    let shift = if LAYER == LAYER1 { 1 } else { 2 };
    let factor = (1 << shift) + 1;
    let mask = 15 / factor;
    [(i & mask) * factor, ((i >> shift) & mask) * factor]
}

/// Each pair of opposite nibbles contains the bits for both operands at
/// one endpoint. Group their weights by byte, including the same two
/// cross terms as in `pair_buckets`. Low nibble = left, high = right.
fn quarter_buckets<const LAYER: usize, const AT_ONE: bool>(
    pairs: impl Iterator<Item = [u64; 4]>,
    eq: &[Field],
    lookup: impl Fn([usize; 4]) -> [Field; 4],
) -> (Wide256, Wide256) {
    let mut bucket = [[Field::ZERO; 256]; 4];
    for ([a, b, c, d], weights) in pairs.zip(eq.as_chunks::<NIBBLES_IN_WORD>().0) {
        let [l0, r0] = operands::<LAYER>(a, c);
        let [l1, r1] = operands::<LAYER>(b, d);
        for ([x, y, u, v], &e) in nibbles([l0, l1, r0, r1]).zip(weights) {
            bucket[0][x | (u << 4)] += e;
            bucket[1][y | (v << 4)] += e;
            bucket[2][x | (v << 4)] += e;
            bucket[3][y | (u << 4)] += e;
        }
    }
    let mut inputs = [[Field::ZERO; 16]; 4];
    for i in 0..16 {
        let [x, y] = duplicate_key::<LAYER>(i);
        let values = lookup([x, x, y, y]);
        for k in 0..4 {
            inputs[k][i] = values[k];
        }
    }
    // For one high nibble, every bucket in the row shares the same
    // right operand. Sum the sixteen weighted left values first. This
    // takes 16 + 1 multiplications per row instead of 16 pairs.
    let products = [(0, 2), (1, 3), (0, 3), (1, 2)];
    let sums: [_; 4] = std::array::from_fn(|j| {
        let (left, right) = products[j];
        let low = inputs[left].as_chunks::<8>().0;
        let lo = V::from_array(&low[0]);
        let hi = V::from_array(&low[1]);
        let mut raw = Wide256::ZERO;
        for (row, &y) in bucket[j].as_chunks::<16>().0.iter().zip(&inputs[right]) {
            let weights = row.as_chunks::<8>().0;
            let mut prod = lo.mul_unreduced(V::from_array(&weights[0]));
            prod ^= hi.mul_unreduced(V::from_array(&weights[1]));
            raw ^= y.mul_unreduced(prod.reduce());
        }
        raw
    });
    (
        sums[usize::from(AT_ONE)],
        sums[0] ^ sums[1] ^ sums[2] ^ sums[3],
    )
}

/// Each lookup supplies the four operands as in [`round_sums`].
fn node_sums<const AT_ONE: bool, Idx>(
    pairs: impl Iterator<Item = impl Iterator<Item = Idx>>,
    eq: &[Field],
    lookup: impl Fn(Idx) -> [Field; 4],
) -> (Wide256, Wide256) {
    sum_words::<AT_ONE, _>(pairs, eq, |word, _| lookup(word.next().unwrap()))
}

/// A word spans sixteen positions. Process both halves in tree order,
/// so the weights of each vector are one contiguous load.
fn sum_words<const AT_ONE: bool, Word>(
    pairs: impl Iterator<Item = Word>,
    eq: &[Field],
    lookup: impl Fn(&mut Word, usize) -> [Field; 4],
) -> (Wide256, Wide256) {
    let at = |v0: Field, v1: Field| if AT_ONE { v1 } else { v0 };
    let mut raw = Prod8::ZERO;
    let mut delta = Prod8::ZERO;
    for (mut word, eq) in pairs.zip(eq.as_chunks::<16>().0) {
        for (j, w) in eq.as_chunks::<8>().0.iter().enumerate() {
            let mut x = [Field::ZERO; 8];
            let mut y = x;
            let mut u = x;
            let mut v = x;
            for i in 0..8 {
                let [l0, l1, r0, r1] = lookup(&mut word, 8 * j + i);
                x[i] = at(l0, l1);
                y[i] = at(r0, r1);
                u[i] = l0 + l1;
                v[i] = r0 + r1;
            }
            let e = V::from_array(w);
            raw ^= (e * V::from_array(&x)).mul_unreduced(V::from_array(&y));
            delta ^= (e * V::from_array(&u)).mul_unreduced(V::from_array(&v));
        }
    }
    (raw.reduce().into(), delta.reduce().into())
}

type EightNibbles = ([usize; 4], [usize; 4]);

/// Pair the first and second half of every quarter. Each side performs
/// the preceding bind using its own four tables. Scale the two sides by
/// one for the sum, or by the next challenge weights for the final bind.
fn eighth_words<'a, const LAYER: usize>(
    lut_layers: &'a LutLayers,
    positions: Range<usize>,
    bound: &[Field],
    weights: [Field; 2],
) -> (
    impl Iterator<Item = ([u64; 4], [u64; 4])> + 'a,
    impl Fn(EightNibbles) -> [Field; 4] + 'a,
) {
    let stride = lut_layers.nodes::<LAYER2>() / 8;
    let (luts0, low) = lut_layers.pair_words::<LAYER2>(positions.clone());
    let (luts1, high) =
        lut_layers.pair_words::<LAYER2>(positions.start + stride..positions.end + stride);
    let r = bound[0];
    let scale = |w| [w * (Field::ONE + r), w * r];
    let at0 = quarter_lookup::<LAYER>(luts0, &bound[1..], scale(weights[0]));
    let at1 = quarter_lookup::<LAYER>(luts1, &bound[1..], scale(weights[1]));
    let lookup = move |(i, j)| {
        let [a, b, c, d] = at0(i);
        let [e, f, g, h] = at1(j);
        [a + b, e + f, c + d, g + h]
    };
    (low.zip(high), lookup)
}

fn eighths<'a, const LAYER: usize>(
    lut_layers: &'a LutLayers,
    positions: Range<usize>,
    bound: &[Field],
    weights: [Field; 2],
) -> (
    impl Iterator<Item = impl Iterator<Item = EightNibbles>> + 'a,
    impl Fn(EightNibbles) -> [Field; 4] + 'a,
) {
    let (words, lookup) = eighth_words::<LAYER>(lut_layers, positions, bound, weights);
    (words.map(|(x, y)| nibbles(x).zip(nibbles(y))), lookup)
}

/// Pack two nibbles into a byte for each tree. The two words contain
/// alternating trees, keeping each nibble at its original byte offset.
fn pack_bytes(a: u64, b: u64) -> [u64; 2] {
    const LO: u64 = 0x0f0f0f0f0f0f0f0f;
    [(a & LO) | ((b & LO) << 4), ((a >> 4) & LO) | (b & !LO)]
}

/// Each operand in the eight-nibble round uses eight bits. Layer 2 pairs
/// two complete nibbles. The lower layers take two bits from each of four
/// nibbles, alternating bits for layer 1 or adjacent bits for bound leaves.
fn eighth_keys<const LAYER: usize>([a, b, c, d]: [u64; 4]) -> [[u64; 2]; 2] {
    if LAYER == LAYER2 {
        return [pack_bytes(a, b), pack_bytes(c, d)];
    }
    let [l0, r0] = operands::<LAYER>(a, b);
    let [l1, r1] = operands::<LAYER>(c, d);
    [pack_bytes(l0, l1), pack_bytes(r0, r1)]
}

/// Each byte key chooses a sum of two independent nibble contributions.
/// Recover both halves from the direct lookup. The all-zero entry occurs
/// in both lookups, so add it once more to retain it in the result.
/// Replicate each key in both operands to build all four tables at once.
fn byte_eighths<'a, const LAYER: usize>(
    lut_layers: &'a LutLayers,
    positions: Range<usize>,
    bound: &[Field],
    weights: [Field; 2],
) -> (
    impl Iterator<Item = [[u64; 2]; 4]> + 'a,
    impl Fn([[u64; 2]; 4], usize) -> [Field; 4] + 'a,
) {
    let (words, lookup) = eighth_words::<LAYER>(lut_layers, positions, bound, weights);
    let mut table = [[Field::ZERO; 256]; 4];
    let mut low = [[Field::ZERO; 16]; 4];
    let zero = lookup(([0; 4], [0; 4]));
    for i in 0..16 {
        let [a, b] = duplicate_key::<LAYER>(i);
        let (x, y) = if LAYER == LAYER2 {
            ([a, 0, b, 0], [0, a, 0, b])
        } else {
            ([a, b, 0, 0], [0, 0, a, b])
        };
        let lo = lookup((x, x));
        let hi = lookup((y, y));
        for j in 0..4 {
            low[j][i] = lo[j];
            table[j][16 * i] = hi[j] + zero[j];
        }
    }
    for j in 0..4 {
        for row in table[j].as_chunks_mut::<16>().0 {
            let high = row[0];
            for lane in 0..16 {
                row[lane] = low[j][lane] + high;
            }
        }
    }
    (
        words.map(|(x, y)| {
            let [a, c] = eighth_keys::<LAYER>(x);
            let [b, d] = eighth_keys::<LAYER>(y);
            [a, b, c, d]
        }),
        move |word, i| {
            std::array::from_fn(|k| table[k][((word[k][i % 2] >> (8 * (i / 2))) & 255) as usize])
        },
    )
}

fn bind_piece<Idx>(
    left: &mut [Field],
    right: &mut [Field],
    pairs: impl Iterator<Item = impl Iterator<Item = Idx>>,
    lookup: impl Fn(Idx) -> [Field; 4],
) {
    for ((l, r), word) in left
        .as_chunks_mut::<NIBBLES_IN_WORD>()
        .0
        .iter_mut()
        .zip(right.as_chunks_mut::<NIBBLES_IN_WORD>().0)
        .zip(pairs)
    {
        for ((x, y), idx) in l.iter_mut().zip(r).zip(word) {
            let [l0, l1, r0, r1] = lookup(idx);
            *x = l0 + l1;
            *y = r0 + r1;
        }
    }
}

/// The line through `at0` (at `0`) and `at1` (at `1`), at `r`: a multilinear
/// function of one variable.
fn interpolate(at0: Field, at1: Field, r: Field) -> Field {
    // Narrow multiply, as the next round will multiply with this result.
    at0 + r * (at1 + at0)
}

/// The quadratic through `at0` (at `0`) and `at1` (at `1`) with leading
/// coefficient `at_inf`, at `r`: `at0 + r·(at1 - at0) + r·(r - 1)·at_inf`, with
/// `r` factored out.
fn quadratic_at(at0: Field, at1: Field, at_inf: Field, r: Field) -> Field {
    at0 + r * ((at1 + at0) + (r + Field::ONE) * at_inf)
}

/// Whether round `i` sends `sum_i(1)` rather than `sum_i(0)`. The verifier
/// recovers the other one from `c = (1 - z_i) · sum_i(0) + z_i · sum_i(1)`,
/// which divides by `z_i` to get `sum_i(1)`; at `z_i = 0` it gives
/// `sum_i(0) = c` directly instead.
fn sends_one(z: Field) -> bool {
    z == Field::ZERO
}

/// `eq(r, z) = r*z + (1 - r)*(1 - z)`. Expanding gives
/// `1 + r + z + 2*r*z`, and in characteristic 2 `2*r*z = r*z + r*z = 0`, so
/// this is just `1 + r + z` -- no multiplication at all, and so nothing for
/// widemul to help with.
fn eq_factor(r: Field, z: Field) -> Field {
    Field::ONE + r + z
}

/// `eq(z_{<i}, ·)` for every round `i` of a layer, as two factors. Index bit
/// `split` divides a position, `x = (g << split) | k`, and
/// `eq(z_{<i}, x) = eq(z_{[split, i)}, g) · eq(z_{<split}, k)`.
///
/// The split in defined in ePrint 2025/1117, 5.2. "Algorithm 5: Additional Speedup
/// via Splitting Eq-Poly" in "Speeding Up Sum-Check Proving".
///
/// Rounds bind the top coordinate first, so the low factor is the one that stays,
/// and its positions are contiguous: a round above the split sums each block of
/// `2^split` positions under the low weights, then multiplies the block's
/// sums by its high weight. A round at or below the split has one block, and
/// its weights are a low table.
#[derive(Debug)]
struct SplitEqTables<'a> {
    /// `eq(z_{<j}, ·)` for `j in 0..=split`.
    low: EqTables<'a>,
    /// `eq(z_{[split, split + j)}, ·)` for `j in 0..=(top - split)`, where `top`
    /// is the index of the top coordinate.
    high: EqTables<'a>,
    /// Split point between `low` and `high`.
    /// Minimum of requested split, and index of the top coordinate.
    split: usize,
}

impl SplitEqTables<'_> {
    /// The weights of round `i`, which sums over the index bits below `i`.
    fn round(&self, i: usize) -> EqFactors<'_> {
        let above_split = i.saturating_sub(self.split);
        EqFactors {
            inner: self.low.below(i - above_split),
            outer: self.high.below(above_split),
        }
    }
}

/// The eq weights of a round:
/// Position `(g << m) | k` weighs `outer[g] · inner[k]`, where `inner` has `2^m` weights.
/// At or below the split `outer` is `[1]`.
#[derive(Debug)]
struct EqFactors<'a> {
    inner: &'a [Field],
    outer: &'a [Field],
}

/// The lowest split point: round 1 of the LUT-backed layers reads whole words
/// of nibbles, so a block holds at least one.
const MIN_EQ_SPLIT: usize = NIBBLES_IN_WORD.ilog2() as usize;

/// The buffers of [`SplitEqTables`], allocated once for all layers.
#[derive(Debug)]
struct EqMemory {
    low: Vec<Field>,
    high: Vec<Field>,
    split: usize,
    /// The longest point the buffers have room for.
    coordinates: usize,
}

impl EqMemory {
    /// Room for the tables of every sumcheck whose parent layer has up to
    /// `nodes` nodes. Its point has a coordinate per index bit of the parent,
    /// and its tables split at `split`, or at its top coordinate if that is
    /// lower: `2^(split + 1) - 1` low entries, and as many high ones as the
    /// positions above the split count.
    ///
    /// # Panics
    ///
    /// If `split` is below [`MIN_EQ_SPLIT`].
    fn new(nodes: usize, split: usize) -> Self {
        assert!(
            split >= MIN_EQ_SPLIT,
            "a block of the eq split holds at least a word of nibbles"
        );
        let coordinates = nodes.ilog2() as usize;
        let split_bit = split.min(coordinates.saturating_sub(1));
        Self {
            low: vec![Field::ZERO; (2 << split_bit) - 1],
            high: vec![Field::ZERO; (1 << (coordinates - split_bit)) - 1],
            split,
            coordinates,
        }
    }

    /// Builds the tables of `point`; nothing is allocated here.
    ///
    /// # Panics
    ///
    /// If `point` is empty or longer than the buffers have room for.
    #[tracing::instrument(name = "Build eq tables", level = "debug", skip_all)]
    fn tables(&mut self, point: &[Field]) -> SplitEqTables<'_> {
        assert!(
            point.len() <= self.coordinates,
            "the point has more coordinates than the eq tables have room for"
        );
        let top = point
            .len()
            .checked_sub(1)
            .expect("a sumcheck has a round per coordinate, so at least one");
        let split = self.split.min(top);
        SplitEqTables {
            low: EqTables::new(&mut self.low, &point[..=split]),
            high: EqTables::new(&mut self.high, &point[split..]),
            split,
        }
    }
}

/// `eq(z_{<i}, ·)` for every `i` below the length of a point `z`, in one
/// buffer: a factor of [`SplitEqTables`].
///
/// The former `SuffixTable` with the point little-endian instead of reversed:
/// the summed coordinates are the prefix `z[..i]`, not a suffix. Same entries.
#[derive(Debug)]
struct EqTables<'a> {
    storage: &'a [Field],
}

impl<'a> EqTables<'a> {
    /// `eq(z_{<i}, x)` for `x ∈ {0,1}^i`, in the order of
    /// `poly::eq_table(&z[..i])`. Table `i` sits at
    /// `2^i - 1 .. 2^(i+1) - 1`.
    fn below(&self, i: usize) -> &[Field] {
        let start = (1 << i) - 1;
        let end = (1 << (i + 1)) - 1;
        &self.storage[start..end]
    }

    /// Builds every table of `point` in `storage`, `2^point.len() - 1`
    /// entries; nothing is allocated here.
    // Inlining or not doesn't improve performance, but it does hide it in
    // profiling therefore it has been annotated with inline never.
    #[inline(never)]
    fn new(storage: &'a mut [Field], point: &[Field]) -> EqTables<'a> {
        // Table `i` reads only the coordinates below `i`, so the top one
        // never enters a table.
        let (_, below_top) = point
            .split_last()
            .expect("a sumcheck has a round per coordinate, so at least one");
        // Establishes the whole table's space budget up front so LLVM can
        // prove the `low`/`hi` writes in the loop below are in bounds
        let needed = (1usize << point.len()) - 1;
        assert!(storage.len() >= needed);

        storage[0] = Field::ONE;
        let (mut prev, mut remaining) = storage.split_at_mut(1);

        // Each coordinate doubles the table, as its new top index bit.
        for &z in below_top {
            let size = prev.len() << 1;
            let (entry, next) = remaining.split_at_mut(size);
            let (low, hi) = entry.split_at_mut(entry.len() >> 1);

            for ((l, h), &e) in low.iter_mut().zip(hi.iter_mut()).zip(prev.iter()) {
                let tmp = z * e;
                // (1-z)*e, z*e
                (*l, *h) = (e + tmp, tmp)
            }

            prev = entry;
            remaining = next;
        }
        EqTables { storage }
    }
}

/// Verifies what [`gpgkr_prove`] proves: `layers` layer sumchecks, from
/// `claim`, the output's MLE at `point`, down to a claim on the leaves.
///
/// Returns the leaves' point, `point.len() + layers` coordinates, and the
/// claim on it; `None` if a check fails or the proof runs short.
#[must_use]
#[tracing::instrument(name = "Verify GKR", skip_all)]
pub fn gpgkr_verify(
    vs: &mut VerifierState,
    mut claim: Field,
    point: &[Field],
    layers: usize,
    security: SecurityLevel,
) -> Option<(Vec<Field>, Field)> {
    let mut point = point.to_owned();
    for _ in 0..layers {
        (point, claim) = verify_layer(vs, claim, &point, security)?
    }
    Some((point, claim))
}

/// Per round, recovers the sum at the other boolean point from
/// `c = (1 - z_i) · sum_i(0) + z_i · sum_i(1)` and moves the claim to
/// `s_i(r_i)`.
/// Then checks `c = eq(z, r) · L(r) · R(r)` and continues at
/// `W(r, t) = L(r) + t · (R(r) - L(r))`.
fn verify_layer(
    vs: &mut VerifierState,
    mut claim: Field,
    point: &[Field],
    security: SecurityLevel,
) -> Option<(Vec<Field>, Field)> {
    let n = point.len();
    let mut next_point = vec![Field::ZERO; n + 1];
    let mut eq_bound = Field::ONE;

    for (i, &z) in point.iter().enumerate().rev() {
        let [sum_b, sum_inf]: [Field; 2] = pair(vs)?;
        // `claim = (1 - z) * sum0 + z * sum1`.
        let (sum0, sum1) = if sends_one(z) {
            (claim, sum_b)
        } else {
            (sum_b, (claim + (Field::ONE + z) * sum_b) * z.inv())
        };

        vs.grind(CUBIC_GRINDING_LABEL, security.grinding_bits(3))
            .ok()?;
        let r = challenge(vs.verifier_message());
        next_point[i] = r;
        let eq_r = eq_factor(r, z);
        claim = eq_r * quadratic_at(sum0, sum1, sum_inf, r);
        eq_bound *= eq_r;
    }

    // Every coordinate is bound now: `eq_bound = eq(z, r)`.
    let [left_r, right_r]: [Field; 2] = pair(vs)?;
    if eq_bound * left_r * right_r != claim {
        return None;
    }
    let t = challenge(vs.verifier_message());
    next_point[n] = t;
    Some((next_point, interpolate(left_r, right_r, t)))
}

const NIBBLE_BITS: usize = 4;
const NIBBLES_IN_WORD: usize = u64::BITS as usize / NIBBLE_BITS;
/// A lookup table has an entry per nibble value.
const LUT_ENTRIES: usize = 1 << NIBBLE_BITS;

/// Layers 0 to 2 as lookup tables, one per four images: `lut[nibble]` is the
/// layer-2 node whose four leaves are the bits of `nibble`.
///
/// Each lookup table takes one image from each quarter of `images`.
fn lower_luts(images: &[Field]) -> Vec<[Field; LUT_ENTRIES]> {
    /// `lut[nibble]` is the product of the inputs whose bit is set in
    /// `nibble`, `a` on bit 0 through `d` on bit 3 (`0b0000 -> 1`,
    /// `0b0001 -> a`, `0b0011 -> a*b`, ...), so a nibble indexes its
    /// multilinear value directly.
    ///
    /// Built by doubling: entries `2^i..2^(i+1)` are entries `0..2^i`
    /// times the `i`-th input. The first entry of each new half is the
    /// input itself, so it is copied rather than multiplied by one,
    /// leaving 11 multiplications -- one per entry with two or more
    /// factors, which is the minimum.
    fn create_lut(c: [Field; NIBBLE_BITS]) -> [Field; LUT_ENTRIES] {
        let mut lut = [Field::ONE; LUT_ENTRIES];
        for (i, x) in c.into_iter().enumerate() {
            let half = 1 << i;
            lut[half] = x;
            for k in 1..half {
                lut[half + k] = lut[k] * x;
            }
        }
        lut
    }

    let quart = images.len() / 4;
    let (a, rest) = images.split_at(quart);
    let (b, rest) = rest.split_at(quart);
    let (c, d) = rest.split_at(quart);
    a.par_iter()
        .zip(b)
        .zip(c)
        .zip(d)
        // A lookup table writes `LUT_ENTRIES` entries.
        .with_min_len(PARALLEL_MIN_LANES / LUT_ENTRIES)
        .map(|(((&a, &b), &c), &d)| create_lut([a, b, c, d]))
        .collect()
}

/// All products from two lookup tables, indexed by two four-bit keys.
fn product_table(
    a: &[Field; LUT_ENTRIES],
    b: &[Field; LUT_ENTRIES],
) -> [[Field; LUT_ENTRIES]; LUT_ENTRIES] {
    b.map(|y| {
        let mut row = [Field::ZERO; LUT_ENTRIES];
        let yy = V::splat(y);
        for (dst, x) in row
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .zip(a.as_chunks::<8>().0)
        {
            *dst = (V::from_array(x) * yy).to_array();
        }
        row
    })
}

/// Layer 3 multiplies nibbles from opposite halves of layer 2.
/// Distribute the bind weights into just one factor before building
/// each 256-entry product table. Both the initial layer-5 construction
/// and the first sumcheck message read the unscaled products.
fn layer3_words<'a>(
    layers: &'a LutLayers,
    positions: Range<usize>,
    weights: Option<[Field; 2]>,
) -> (
    impl Iterator<Item = ([u64; 4], [u64; 4])> + 'a,
    impl Fn(([u64; 4], [u64; 4]), usize) -> [Field; 4] + 'a,
) {
    let half = layers.nodes::<LAYER3>();
    let (first, low) = layers.pair_words::<LAYER3>(positions.clone());
    let (last, high) = layers.pair_words::<LAYER3>(positions.start + half..positions.end + half);
    let tables: [_; 4] = std::array::from_fn(|j| {
        let mut a = *first[j];
        if let Some(weights) = weights {
            for x in &mut a {
                *x *= weights[j % 2];
            }
        }
        product_table(&a, last[j])
    });
    (low.zip(high), move |(a, b), i| {
        std::array::from_fn(|j| {
            let nibble = |word: u64| ((word >> (4 * i)) & 15) as usize;
            tables[j][nibble(b[j])][nibble(a[j])]
        })
    })
}

/// Multiply four equally spaced nodes of the given layer per tree.
fn product_layer<const LAYER: usize>(lut_layers: &LutLayers, output: &mut [Field]) {
    let half = output.len();

    output
        .par_chunks_mut(lut_layers.piece())
        .zip(lut_layers.pieces(half))
        .for_each(|(nodes, positions)| {
            if LAYER == LAYER3 {
                let (words, lookup) = layer3_words(lut_layers, positions, None);
                for (chunk, word) in nodes
                    .as_chunks_mut::<NIBBLES_IN_WORD>()
                    .0
                    .iter_mut()
                    .zip(words)
                {
                    for (i, dst) in chunk.iter_mut().enumerate() {
                        let [a, b, c, d] = lookup(word, i);
                        *dst = (a * b) * (c * d);
                    }
                }
                return;
            }
            let ([lut0, lut1, lut2, lut3], pairs) = lut_layers.pairs::<LAYER>(positions);
            // In a long run each pair of nibbles indexes one of 256
            // products. Compute the table once for all trees in this piece.
            if nodes.len() >= BYTE_BUCKET_MIN {
                let first = product_table(lut0, lut1);
                let last = (LAYER == LAYER2).then(|| product_table(lut2, lut3));
                for (nodes, mut word) in nodes
                    .as_chunks_mut::<NIBBLES_IN_WORD>()
                    .0
                    .iter_mut()
                    .zip(pairs)
                {
                    for chunk in nodes.as_chunks_mut::<4>().0 {
                        let idx: [_; 4] = std::array::from_fn(|_| word.next().unwrap());
                        let ab = idx.map(|[a, b, _, _]| first[b][a]);
                        *chunk = if let Some(cd) = &last {
                            primitives::field::mul4(ab, idx.map(|[_, _, c, d]| cd[d][c]))
                        } else {
                            ab
                        };
                    }
                }
                return;
            }
            for (nodes, word) in nodes
                .as_chunks_mut::<NIBBLES_IN_WORD>()
                .0
                .iter_mut()
                .zip(pairs)
            {
                let mut word = word;
                for dst in nodes.as_chunks_mut::<4>().0 {
                    let idx: [_; 4] = std::array::from_fn(|_| word.next().unwrap());
                    use primitives::field::mul4;
                    let first = mul4(idx.map(|j| lut0[j[0]]), idx.map(|j| lut1[j[1]]));
                    *dst = if LAYER == LAYER2 {
                        let last = mul4(idx.map(|j| lut2[j[2]]), idx.map(|j| lut3[j[3]]));
                        mul4(first, last)
                    } else {
                        first
                    };
                }
            }
        });
}

fn fold_layer(layer: &[Field], next: &mut [Field]) {
    let (l, r) = layer.split_at(layer.len() / 2);

    // Split Rayon work into blocks. Within each block the three
    // iterators yield fixed-size arrays directly to the field kernel.
    next.par_chunks_mut(PARALLEL_MIN_LANES)
        .zip(l.par_chunks(PARALLEL_MIN_LANES))
        .zip(r.par_chunks(PARALLEL_MIN_LANES))
        .for_each(|((dst, x), y)| {
            for ((out, a), b) in dst
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip(x.as_chunks::<8>().0)
                .zip(y.as_chunks::<8>().0)
            {
                *out = (V::from_array(a) * V::from_array(b)).to_array();
            }
        });
}

#[test]
fn lookup_rounds_match_expanded_layers() {
    fn compare<const LAYER: usize>(
        rows: usize,
        columns: usize,
        live: usize,
        zero: Option<usize>,
        extra_round: bool,
    ) {
        let mut bits = vec![0u128; rows * columns / 128];
        for (i, word) in bits[..rows * live / 128].iter_mut().enumerate() {
            *word = (i as u128 + 1).wrapping_mul(0x9e3779b97f4a7c15_6a09e667f3bcc909);
        }
        let field = |i: usize| Field::new(i as u64 + 2, !(i as u64));
        let images: Vec<_> = (0..rows).map(field).collect();
        let n = (rows * columns / (2 << LAYER)).ilog2() as usize;
        let mut point: Vec<_> = (rows..rows + n).map(field).collect();
        if let Some(i) = zero {
            point[n - 1 - i] = Field::ZERO;
        }
        let matrix = BitMatrix::new(&bits[..], rows.ilog2() as usize);
        let mut lut = LutLayers::new(matrix.clone(), &images, live);
        assert_eq!(
            lut.matrix.len() * 128,
            rows * live.next_multiple_of(32).min(columns)
        );
        let mut memory = EqMemory::new(rows * columns / 2, lut.eq_split());
        let prover = || transcript::build_prover(b"leaf-test", &[42u8; 32]);
        let mut compact = prover();
        let claim = prove_lut_layer::<LAYER>(
            &mut compact,
            &mut memory,
            &point,
            &mut lut,
            &mut vec![Field::ZERO; (rows * live / 8) >> usize::from(extra_round)],
            extra_round,
            crate::SECURITY,
        );

        let mut leaves: Vec<_> = (0..rows * columns)
            .map(|i| {
                let bit = (i % columns) * rows + i / columns;
                if bits[bit / 128] >> (bit % 128) & 1 == 0 {
                    Field::ONE
                } else {
                    images[i / columns]
                }
            })
            .collect();
        // Build the reference directly from the expanded leaf values.
        for _ in 0..LAYER {
            let half = leaves.len() / 2;
            let (l, r) = leaves.split_at_mut(half);
            for (x, y) in l.iter_mut().zip(r) {
                *x *= *y;
            }
            leaves.truncate(half);
        }
        // Compare to direct products of four expanded nodes.
        if LAYER != LEAVES && zero.is_none() && (LAYER == LAYER3 || !extra_round) {
            let quarter = leaves.len() / 4;
            let mut products = vec![Field::ZERO; quarter / columns * live];
            product_layer::<LAYER>(&lut, &mut products);
            for (i, &product) in products.iter().enumerate() {
                let j = i / live * columns + i % live;
                let expected = (leaves[j] * leaves[j + quarter])
                    * (leaves[j + 2 * quarter] * leaves[j + 3 * quarter]);
                assert_eq!(product, expected);
            }
        }
        let layout = LutLayers::new(matrix, &images, columns);
        let mut memory = EqMemory::new(rows * columns / 2, layout.eq_split());
        let mut dense = prover();
        let reference = prove_layer(
            &mut dense,
            &mut memory,
            &point,
            &mut leaves,
            &layout,
            crate::SECURITY,
        );
        assert_eq!(claim, reference);
        assert!(compact.finish() == dense.finish());
    }

    // Exercise the paired lookup expansion and a subsequent fused bind
    // on a compact row, including both choices of the evaluation point.
    compare::<LAYER3>(1024, 2048, 1600, None, true);
    compare::<LAYER3>(64, 8192, 8192, None, true);
    compare::<LAYER3>(128, 1024, 1024, Some(0), true);
    compare::<LEAVES>(1024, 2048, 1600, Some(4), true);
    compare::<LAYER1>(1024, 2048, 1600, Some(3), false);

    // Both endpoints for the two- and four-nibble rounds, below, at
    // and above the byte-bucket cutoff in whole words of trees.
    let cut = BYTE_BUCKET_MIN;
    for (columns, live) in [
        (cut * 2, cut - NIBBLES_IN_WORD),
        (cut, cut),
        (cut * 2, cut),
        (cut * 2, cut + NIBBLES_IN_WORD),
    ] {
        // The extra round uses the byte-keyed eight-nibble lookup for
        // both sums and expansion. Exercise both choices of endpoint.
        for zero in [None, Some(1)] {
            compare::<LAYER2>(128, columns, live, zero, true);
            compare::<LAYER1>(128, columns, live, zero.map(|i| i + 1), true);
            compare::<LEAVES>(128, columns, live, zero.map(|i| i + 2), true);
        }
        for zero in [None, Some(0)] {
            compare::<LAYER2>(128, columns, live, zero, false);
        }
        for zero in [None, Some(0), Some(1)] {
            compare::<LAYER1>(128, columns, live, zero, false);
        }
        for zero in [None, Some(1), Some(2)] {
            compare::<LEAVES>(128, columns, live, zero, false);
        }
    }

    // Include a missing suffix, a full row split across pieces and both
    // choices of the boolean evaluation point in each lookup round.
    for (rows, columns, live, zero) in [
        (64, 16, 16, None),
        (128, 64, 48, Some(0)),
        (128, 64, 48, Some(1)),
        (128, 64, 48, Some(2)),
        (128, 64, 48, Some(3)),
        (64, 8192, 8192, None),
    ] {
        for extra in [false, true] {
            compare::<LEAVES>(rows, columns, live, zero, extra);
            compare::<LAYER1>(rows, columns, live, zero, extra);
            compare::<LAYER2>(rows, columns, live, zero, extra);
        }
    }
}

#[test]
fn compact_rounds_match_across_pool_sizes_and_scratch_reuse() {
    // Partial 416-tree rows exercise both fused and ordinary round passes.
    let (rows, columns, live) = (8192usize, 512usize, 416usize);
    let mut bits = vec![0u128; rows * columns / 128];
    for (i, word) in bits[..rows * live / 128].iter_mut().enumerate() {
        *word = (i as u128 + 1).wrapping_mul(0x9e3779b97f4a7c15_6a09e667f3bcc909);
    }
    let field = |i: usize| Field::new(i as u64 + 2, !(i as u64));
    let images: Vec<_> = (0..rows).map(field).collect();
    let point: Vec<_> = (rows..rows + columns.ilog2() as usize).map(field).collect();
    let prove = |threads, scratch: &mut Box<[Field]>| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            let mut ps = transcript::build_prover(b"compact-rounds", &[13u8; 32]);
            let matrix = BitMatrix::new(&bits[..], rows.ilog2() as usize);
            let claim = gpgkr_prove(
                &mut ps,
                &point,
                matrix,
                &images,
                scratch,
                live,
                crate::SECURITY,
            );
            (claim, ps.finish())
        })
    };
    let mut scratch = Box::default();
    let reference = prove(1, &mut scratch);
    scratch.fill(Field::ONE);
    assert!(reference == prove(8, &mut scratch));
    drop(scratch);
    assert!(reference == prove(8, &mut Box::default()));
}

#[test]
fn scratch_reuses_capacity_and_grows_without_doubling() {
    let mut scratch = Box::default();
    let bits = [0u128; 32];
    let point = [Field::ONE; 6];
    for (live, reserved) in [(32, 32), (48, 48), (16, 48), (64, 64)] {
        let mut ps = transcript::build_prover(b"scratch-test", &[11u8; 32]);
        let matrix = BitMatrix::new(&bits[..], 6);
        let _ = gpgkr_prove(
            &mut ps,
            &point,
            matrix,
            &[Field::ONE; 64],
            &mut scratch,
            live,
            crate::SECURITY,
        );
        assert_eq!(scratch.len(), reserved * 64 / 8);
    }
}

#[test]
fn all_quarter_patterns_match_direct_lookup() {
    const N: usize = 1 << 16;
    let field = |i: usize| Field::new(i as u64 + 7, !(i as u64));
    // Every possible tuple of four source nibbles in each of the
    // two halves. Visit the second in reverse order so swapping
    // the two halves would change the result.
    let mut bits = vec![0u128; 8 * N / 32];
    for group in 0..8 {
        for i in 0..N {
            let idx = group * N + i;
            let value = if group % 2 == 0 { i } else { N - 1 - i };
            let nibble = (value >> (4 * (group / 2))) & 15;
            bits[idx / 32] |= (nibble as u128) << (4 * (idx % 32));
        }
    }
    let mut layers = LutLayers {
        live: N,
        matrix: bits,
        row_stride: N,
        luts: lower_luts(&(0..32).map(field).collect::<Vec<_>>()),
        log_trees: 16,
    };
    fn compare<const LAYER: usize>(layers: &LutLayers, bound: &[Field]) {
        let weights = [Field::new(9, 10), Field::new(32, 161)];
        let (raw, direct) = eighths::<LAYER>(layers, 0..N, bound, weights);
        let (packed, lookup) = byte_eighths::<LAYER>(layers, 0..N, bound, weights);
        let mut count = 0;
        for (word, keys) in raw.zip(packed) {
            for (i, source) in word.enumerate() {
                assert_eq!(direct(source), lookup(keys, i));
                count += 1;
            }
        }
        assert_eq!(count, N);
    }
    compare::<LAYER2>(&layers, &[field(41)]);
    compare::<LAYER1>(&layers, &[field(41), field(42)]);
    layers.bind_leaves(field(45));
    compare::<LEAVES>(&layers, &[field(41), field(42), field(43)]);
}
