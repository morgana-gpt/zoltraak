//! R1CS and the product tree share instance and component challenges,
//! then row challenges for as long as both have rows. The Keccak base joins
//! on its high-instance and wire coordinates. RS64 normalizes the low row bits last.
use super::*;
use cubic::{Boolean, Cubic, Row};
use donor::__generic as basis;

const ONE: F128 = F128::ONE;
const ZERO: F128 = F128::ZERO;

fn native_rows(parts: &[Part], z: usize) -> Vec<Row> {
    let mut out = Vec::new();
    for (c, p) in parts.iter().enumerate().filter(|(_, p)| p.n != 0) {
        let ch = &p.channels[..3];
        let width = ch.iter().map(Vec::len).max().unwrap();
        for j in 0..width {
            let values = (0..p.n)
                .map(|y| std::array::from_fn(|i| ch[i].get(j).map_or(ZERO, |v| v.field(y))))
                .collect();
            out.push(Row::new((j << z) | c, values));
        }
    }
    out
}

fn native_cubic(rows: Vec<Row>, tau: &LocalPoint) -> Cubic {
    let axes = [&tau.y, &tau.z, &tau.a];
    // The empty sum stays empty on every axis. Only the scalar at index
    // zero is needed when moving to the next axis. Keep all transcript
    // draws and all zero messages on their usual schedule.
    let weights = if rows.is_empty() {
        std::array::from_fn(|_| vec![ONE])
    } else {
        axes.map(|v| eq_table(&native_point(v)))
    };
    Cubic::new(axes.map(Vec::len), rows, weights)
}

#[test]
fn empty_native_layer_matches_dense_zero_rows() {
    let tau = LocalPoint::from_rounds(
        (0..18).map(|i| scalar(F128::new(i + 2, 17))).collect(),
        3,
        12,
    );
    let mut empty = native_cubic(Vec::new(), &tau);
    let mut dense = native_cubic(vec![Row::new(3, vec![[ZERO; 3]; 2049])], &tau);
    for (axis, bits) in [12, 3, 3].into_iter().enumerate() {
        if axis != 0 {
            empty.next();
            dense.next();
        }
        for i in 0..bits {
            assert_eq!(empty.message(), dense.message());
            let r = F128::new(i + 5, 23);
            empty.bind(r);
            dense.bind(r);
        }
    }
    assert_eq!(empty.value(), dense.value());
}

struct ComponentPack {
    component: usize,
    row: usize,
    n: usize,
    words: [Vec<u64>; 3],
}

// Missing operands are zero over every instance, including a partial
// final message segment. All materialized columns have their full length.
fn column_slice(words: &[u64], start: usize, end: usize) -> &[u64] {
    if words.is_empty() {
        words
    } else {
        &words[start..end]
    }
}

impl ComponentPack {
    fn operands(&self) -> impl Iterator<Item = rs64::Operands<'_>> {
        let groups = self.words.iter().map(Vec::len).max().unwrap() / self.n;
        (0..groups).filter_map(move |i| {
            let words = self
                .words
                .each_ref()
                .map(|col| column_slice(col, i * self.n, (i + 1) * self.n));
            // Fully zero packs have already been removed. A short pack can
            // contain zero groups between live groups. Preserve their indices.
            if groups > 1 && words.iter().all(|col| col.iter().all(|&v| v == 0)) {
                return None;
            }
            Some(rs64::Operands {
                component: self.component,
                row: self.row + i,
                words,
            })
        })
    }
}

const GATHER_INSTANCES: usize = 256;

fn short_generated(part: &Part) -> bool {
    part.n <= GATHER_INSTANCES && matches!(part.packed, Some(tables::Packed::Generated(_)))
}

fn component_packs(parts: &[Part]) -> Vec<ComponentPack> {
    let groups: Vec<_> = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.n != 0)
        .flat_map(|(component, p)| {
            let width = p.channels[3..6].iter().map(Vec::len).max().unwrap();
            let groups = p.packed.as_ref().map_or(width.div_ceil(64), |w| w.groups());
            // A short column fits in one gather job. Allocate and fill adjacent
            // groups together, with at most 8 KiB per operand in each batch.
            let batch = if short_generated(p) { 1024 / p.n } else { 1 };
            (0..groups)
                .step_by(batch)
                .map(move |row| (component, row, batch.min(groups - row)))
        })
        .collect();
    // Allocate columns across workers too. Reusing large heap pages can
    // otherwise make zeroing the columns a serial pass through every pack.
    let mut rows = parallel::map_collect(groups.len(), |i| {
        let (component, row, count) = groups[i];
        let part = &parts[component];
        let n = part.n;
        let words = std::array::from_fn(|operand| {
            let mut words = vec![0; n * count];
            if short_generated(part) {
                let packed = part.packed.as_ref().unwrap();
                for (i, column) in words.chunks_exact_mut(n).enumerate() {
                    packed.boolean(row + i, operand, 0, column);
                }
            }
            words
        });
        ComponentPack {
            component,
            row,
            n,
            words,
        }
    });
    drop(groups);
    // Dispatch across both row groups and instance blocks. A single hot
    // component must not reduce this conversion to one task per row group.
    let mut jobs = Vec::new();
    for group in rows.chunk_by_mut(|x, y| x.component == y.component) {
        let part = &parts[group[0].component];
        if short_generated(part) {
            continue;
        }
        // WG2 stores consecutive groups of one instance together. Visit a
        // short block of instances across adjacent groups before moving on
        // so the same input cache lines serve several output columns.
        let count = match &part.packed {
            Some(tables::Packed::Generated(_)) if group.len() > 1 => GATHER_INSTANCES,
            Some(_) => 4096,
            None => 64,
        };
        let mut columns: Vec<_> = group
            .iter_mut()
            .map(|row| (row.row, row.words.each_mut().map(|w| w.chunks_mut(count))))
            .collect();
        for first in (0..part.n).step_by(count) {
            for (row, column) in &mut columns {
                jobs.push((
                    part,
                    *row,
                    first,
                    column.each_mut().map(|c| c.next().unwrap()),
                ));
            }
        }
    }
    parallel::chunks_mut(&mut jobs, 1, |_, job| {
        let (part, row, first, dst) = &mut job[0];
        for (operand, dst) in dst.iter_mut().enumerate() {
            if let Some(packed) = &part.packed {
                packed.boolean(*row, operand, *first, dst);
                continue;
            }
            let mut bits = [0u64; 64];
            for (local, word) in bits.iter_mut().enumerate() {
                *word = part.channels[3 + operand]
                    .get(*row * 64 + local)
                    .and_then(|row| row.bits().get(*first / 64))
                    .copied()
                    .unwrap_or(0);
            }
            basis::transpose64(&mut bits);
            dst.copy_from_slice(&bits[..dst.len()]);
        }
    });
    drop(jobs);
    // The input images retain the original WG2 columns. Drop each
    // identically zero copy before building the product tree and folded rows.
    parallel::chunks_mut(&mut rows, 1, |_, batch| {
        let row = &mut batch[0];
        if matches!(
            parts[row.component].packed,
            Some(tables::Packed::Generated(_))
        ) {
            for column in &mut row.words {
                if column.iter().all(|&w| w == 0) {
                    *column = Vec::new();
                }
            }
        }
    });
    // An identically zero ABC group has no
    // contribution to either the product polynomial or its normalization.
    // Keep original group indices, including gaps, for the public row weights.
    rows.retain(|row| {
        row.words
            .iter()
            .any(|words| words.iter().any(|&word| word != 0))
    });
    rows
}

#[test]
fn short_packs_keep_all_operands_and_zero_gaps() {
    let pack = ComponentPack {
        component: 3,
        row: 16,
        n: 2,
        words: [
            vec![1, 2, 0, 0, 0, 0, 0, 0],
            vec![0, 0, 0, 0, 3, 4, 0, 0],
            vec![0, 0, 0, 0, 0, 0, 5, 6],
        ],
    };
    let rows: Vec<_> = pack.operands().collect();
    assert_eq!(rows.iter().map(|r| r.row).collect::<Vec<_>>(), [16, 18, 19]);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row.component, 3);
        assert_eq!(row.words[i], &[2 * i as u64 + 1, 2 * i as u64 + 2]);
    }
}

#[test]
fn absent_first_column_keeps_the_last_live_word() {
    let pack = ComponentPack {
        component: 2,
        row: 17,
        n: 4097,
        words: [Vec::new(), vec![3; 4097], Vec::new()],
    };
    let row = pack.operands().next().unwrap();
    assert_eq!(row.packs(), 4097);
    let tail = row
        .words
        .map(|words| column_slice(words, 4096, row.packs()));
    assert_eq!(tail, [&[][..], &[3][..], &[][..]]);
}

#[test]
fn zero_columns_match_dense_normalization_across_blocks() {
    // Also exercise the ragged multi-worker path with empty operands on
    // either side of a row that spans the 16,384-word job boundary.
    let n = 16_385;
    let live: Vec<_> = (0..n).map(|i| 1u64 << (i % 64)).collect();
    let zeros = vec![0u64; n];
    let weights = vec![F128::new(11, 29); n];
    for mask in 1..8 {
        let sum = |zero: &[u64]| {
            let rows = std::array::from_fn::<_, 3, _>(|i| {
                let scale = F128::new((i + 1) as u64, 17);
                (
                    scale,
                    if mask & (1 << i) == 0 {
                        zero
                    } else {
                        &live[..]
                    },
                )
            });
            rs64::normalize(&rows, &weights)
        };
        assert_eq!(sum(&[]), sum(&zeros), "mask={mask}");
    }
}

fn packed_component_rs64<'a>(
    ps: &mut ProverState,
    s: &Shape,
    rows: &'a [rs64::Operands<'a>],
    q: &LocalPoint,
) -> (Boolean<'a>, Vec<F128>) {
    use crate::verifier::rs64::{INNER, LOW, PRODUCT_DEGREE, weights};
    let (packs, rest) = rs64::pack_weights(&native_point(&q.y));
    let zz = eq_table(&native_point(&q.z));
    let aa = eq_table(&native_point(&q.a[LOW..]));
    // Split long instance columns above the fixed seven pack bits. Dynamic
    // high weights belong to each piece and the low weights repeat within it.
    let sent = if parallel::num_threads() == 1 || s.y() <= 12 {
        rs64::message(rows, &rest, |row| zz[row.component] * aa[row.row])
    } else {
        let low = eq_table(&native_point(&q.y[INNER..12]));
        let high = eq_table(&native_point(&q.y[12..]));
        let mut segments = Vec::new();
        let mut scales = Vec::new();
        for row in rows {
            let n = row.packs();
            for start in (0..n).step_by(4096) {
                let end = (start + 4096).min(n);
                scales.push(zz[row.component] * aa[row.row] * high[start / 4096]);
                segments.push(rs64::Operands {
                    component: row.component,
                    row: segments.len(),
                    words: row.words.map(|words| column_slice(words, start, end)),
                });
            }
        }
        rs64::message(&segments, &low, |r| scales[r.row])
    };
    ps.add_scalars(&sent);
    ps.grind(grinding_bits(PRODUCT_DEGREE));
    let mu: Vec<_> = weights(scalar(ps.sample()))
        .into_iter()
        .map(native)
        .collect();
    let bit = Boolean::new([s.y(), s.z(), s.a() - LOW], rows, [packs, zz, aa], &mu);
    (bit, mu)
}
struct Bus {
    sides: [Cubic<2>; 2],
    order: Vec<F128>,
    round: usize,
    bias: F128,
    mix: F128,
    gamma: Vec<F128>,
}
impl Bus {
    fn message(&self) -> [F128; 3] {
        let a = self.sides[0].message();
        let b = self.sides[1].message();
        let mut msg = std::array::from_fn(|i| a[i] + self.mix * b[i]);
        msg[0] += self.bias * (ONE + self.order[self.round]);
        msg
    }
    fn bind(&mut self, r: F128) {
        self.bias *= ONE + self.order[self.round] + r;
        self.round += 1;
        for side in &mut self.sides {
            side.bind(r);
        }
    }
    fn next(&mut self) {
        for v in &mut self.sides {
            v.next();
        }
    }
}
fn bus(
    ps: &mut ProverState,
    s: &Shape,
    parts: &mut [Part],
    maps: &PreparedMaps,
    stack: &[F64],
) -> Bus {
    ps.grind(grinding_bits(quadratic::fingerprint_degree(s)));
    let gamma = ps.sample_vec(s.program.tuple_words as usize);
    let beta = ps.sample();
    let upper = s.slot_bits.saturating_sub(1);
    let width = s.program.words();
    let segments = std::array::from_fn(|side| {
        let mut runs = Vec::new();
        for (c, p) in parts.iter().enumerate().filter(|(_, p)| p.n != 0) {
            let slots = s.program.components[c].slots[side] as usize;
            for parent in 0..slots.div_ceil(2) {
                let index = (parent << s.z()) | c;
                runs.push((index << s.y(), p.n));
            }
        }
        runs
    });
    let mut trees = crate::kernels::product_gkr::Products::new(s.y() + s.z() + upper, segments);
    let mut pairs: Vec<_> = trees
        .columns_mut()
        .into_iter()
        .enumerate()
        .flat_map(|(side, columns)| {
            columns.into_iter().map(move |(start, column)| {
                let values = primitives::uninit_vec::<[F128; 2]>(column.len());
                (side, start >> s.y(), column, values)
            })
        })
        .collect();
    // Write the parent product and the lifted quadratic row in one pass.
    // Only the right sibling needs block-local scratch.
    const BLOCK: usize = 1024;
    let mut jobs = Vec::new();
    for (side, index, products, values) in &mut pairs {
        assert_eq!(products.len(), values.len());
        let c = *index & ((1 << s.z()) - 1);
        let slot = 2 * (*index >> s.z());
        let has_right = slot + 1 < s.program.components[c].slots[*side] as usize;
        for (i, (dst, row)) in products
            .chunks_mut(BLOCK)
            .zip(values.chunks_mut(BLOCK))
            .enumerate()
        {
            jobs.push((*side, c, slot, has_right, i * BLOCK, dst, row));
        }
    }
    parallel::chunks_mut(&mut jobs, 1, |_, job| {
        let (side, c, slot, has_right, first, left, values) = &mut job[0];
        let fingerprints = |slot: usize, dst: &mut [F128]| match &parts[*c].packed {
            Some(tables::Packed::Generated(images)) => {
                images.fingerprints(*side, slot, &gamma, beta, *first, dst)
            }
            Some(tables::Packed::Mul256(cols)) => {
                debug_assert_eq!((*side, slot), (1, 0));
                cols.mul256_fingerprints(stack, parts[*c].n, *c, &gamma, beta, *first, dst)
            }
            Some(tables::Packed::Words(w)) => {
                w.fingerprints(*side, slot << width, &gamma, beta, *first, dst)
            }
            None => maps.fingerprints(
                *c,
                6 + *side,
                slot << width,
                &parts[*c],
                &gamma,
                beta,
                *first,
                dst,
            ),
        };
        fingerprints(*slot, left);
        if *has_right {
            let mut right = [ZERO; BLOCK];
            let right = &mut right[..left.len()];
            fingerprints(*slot + 1, right);
            for ((l, &r), v) in left.iter_mut().zip(right.iter()).zip(values.iter_mut()) {
                v.write([*l + ONE, r + ONE]);
                *l *= r;
            }
        } else {
            // An absent sibling has value one, hence its lifted value is zero.
            for (&l, v) in left.iter().zip(values.iter_mut()) {
                v.write([l + ONE, ZERO]);
            }
        }
    });
    drop(jobs);
    generated::Consumed::Permutation.release(parts);
    let mut rows: [Vec<Row<2>>; 2] = Default::default();
    for (side, index, _, values) in pairs {
        // SAFETY: both columns have equal lengths and identical chunk boundaries.
        // Each job writes one pair per product, even for a missing sibling.
        let values = unsafe { primitives::assume_init_vec(values) };
        rows[side].push(Row::new(index, values));
    }
    let (point, _) = tracing::info_span!("Tiled upper product tree")
        .in_scope(|| crate::kernels::product_gkr::prove_products(trees, ps));
    let mix = ps.sample();
    let (y, rest) = point.split_at(s.y());
    let (z, a) = rest.split_at(s.z());
    let axes = [y, z, a].map(eq_table);
    let [left, right] = rows;
    let widths = [s.y(), s.z(), upper];
    let sides = [
        Cubic::new(widths, left, axes.clone()),
        Cubic::new(widths, right, axes),
    ];
    Bus {
        sides,
        mix,
        order: point,
        bias: ONE + mix,
        round: 0,
        gamma,
    }
}
// Time each family at the common schedule's call sites. This includes
// rounds run by the Keccak callback without timing individual worker jobs.
macro_rules! phase {
    ($name:literal, $work:expr) => {{
        #[cfg(feature = "profile-prover")]
        let _span = tracing::info_span!($name).entered();
        $work
    }};
}

struct Common<'a> {
    schedule: quadratic::Schedule<F128>,
    axis: usize,
    nat: Cubic,
    bit: Boolean<'a>,
    bus: Bus,
}
impl Common<'_> {
    fn align(&mut self) {
        while self.axis < self.schedule.axis().min(2) {
            phase!("Common field rounds", self.nat.next());
            phase!("Common Boolean rounds", self.bit.next());
            phase!("Common product rounds", self.bus.next());
            self.axis += 1;
        }
    }
    fn round(&mut self, ps: &mut ProverState, k: Option<(&[F128], bool)>) -> F128 {
        let [n, b, p] = self.schedule.active();
        for msg in [
            n.then(|| phase!("Common field rounds", self.nat.message())),
            b.then(|| phase!("Common Boolean rounds", self.bit.message())),
            p.then(|| phase!("Common product rounds", self.bus.message())),
        ]
        .into_iter()
        .flatten()
        {
            ps.add_scalar(msg[0]);
            ps.add_scalars(&msg[1..]);
        }
        if let Some((coeff, normalized)) = k {
            ps.add_round_poly(coeff, normalized);
        } else {
            ps.grind(grinding_bits(3));
        }
        let r = ps.sample();
        if n {
            phase!("Common field rounds", self.nat.bind(r));
        }
        if b {
            phase!("Common Boolean rounds", self.bit.bind(r));
        }
        if p {
            phase!("Common product rounds", self.bus.bind(r));
        }
        self.schedule.push(r);
        self.align();
        r
    }
    fn with_keccak(
        &mut self,
        ps: &mut ProverState,
        axis: crate::verifier::keccak::LayerAxis,
        coeff: &[F128],
        normalized: bool,
    ) -> F128 {
        use crate::verifier::keccak::LayerAxis;
        if matches!(axis, LayerAxis::Pack(0)) {
            return prefix::challenge(ps, axis, coeff, normalized);
        }
        // Local can advance several shared rounds. Subtract this interval
        // from the inclusive Keccak base before adding the paired prefix.
        #[cfg(feature = "profile-prover")]
        let _shared = tracing::info_span!("Common rounds inside Keccak base").entered();
        if matches!(axis, LayerAxis::Local) {
            while self.schedule.axis() < 2 {
                self.round(ps, None);
            }
        }
        self.round(ps, Some((coeff, normalized)))
    }
}
pub(super) fn prove(
    ps: &mut ProverState,
    s: &Shape,
    parts: &mut [Part],
    k: Option<prefix::Prefix>,
    maps: &PreparedMaps,
    stack: &[F64],
) -> (
    tensor::Operands,
    Vec<F128>,
    Vec<F128>,
    Option<[keccak::Opening; 2]>,
) {
    let mut random =
        || LocalPoint::from_rounds(scalars(&query(ps, s.a() + s.y() + s.z())), s.a(), s.y());
    let tau = random();
    let q = random();
    let nat = phase!(
        "Common field setup",
        native_cubic(native_rows(parts, s.z()), &tau)
    );
    #[cfg(feature = "profile-prover")]
    let prepare = tracing::info_span!("Common Boolean preparation").entered();
    let packed = component_packs(parts);
    generated::Consumed::Boolean.release(parts);
    let operands: Vec<_> = packed.iter().flat_map(ComponentPack::operands).collect();
    #[cfg(feature = "profile-prover")]
    drop(prepare);
    let (bit, mu) = tracing::info_span!("Common component RS64 projection")
        .in_scope(|| packed_component_rs64(ps, s, &operands, &q));
    let bus = tracing::info_span!("Tiled product preparation")
        .in_scope(|| bus(ps, s, parts, maps, stack));
    let mut common = Common {
        schedule: quadratic::Schedule::new(s),
        axis: 0,
        nat,
        bit,
        bus,
    };
    common.align();
    let endpoints = k.map(|k| {
        for _ in 0..s.y().min(4) {
            common.round(ps, None);
        }
        tracing::info_span!("Tiled packed Keccak base with R1CS").in_scope(|| {
            k.base(ps, s, parts, |ps, axis, coeff, normalized| {
                common.with_keccak(ps, axis, coeff, normalized)
            })
        })
    });
    while common.schedule.axis() < 3 {
        common.round(ps, None);
    }
    let Common {
        schedule,
        nat,
        bit,
        bus,
        ..
    } = common;
    let [shared_coords, z, rows] = schedule.points;
    let an = &rows[..s.a()];
    let mut slot = rows[..s.slot_bits.saturating_sub(1)].to_vec();
    ps.add_scalars(&bit.value());
    let mut scales = [ZERO; 8];
    let boolean = {
        use crate::verifier::rs64::LOW;
        let _span = tracing::info_span!("Common RS64 component normalization").entered();
        let bs: [F128; 3] = std::array::from_fn(|_| ps.sample());
        let ab = &an[..s.a() - LOW];
        let (aa, zz) = (eq_table(ab), eq_table(&z));
        let rows: Vec<_> = operands
            .iter()
            .flat_map(|row| {
                let scale = aa[row.row] * zz[row.component];
                (0..3).map(move |j| (scale * bs[j], row.words[j]))
            })
            .collect();
        let norm = rs64::normalize(&rows, &eq_table(&shared_coords));
        let (mut point, _, merged) = poly::product(ps, mu, norm);
        ps.add_scalar(merged);
        point.extend_from_slice(ab);
        scales[3..6].copy_from_slice(&bs);
        point
    };
    ps.add_scalars(&nat.value());
    for side in &bus.sides {
        let [a, b, _] = side.value();
        ps.add_scalars(&[ONE + a, ONE + b]);
    }
    slot.insert(0, ps.sample());
    for w in &mut scales[..3] {
        *w = ps.sample();
    }
    let alpha = ps.sample();
    for w in &mut scales[3..6] {
        *w *= alpha;
    }
    for w in &mut scales[6..] {
        *w = ps.sample();
    }
    (
        tensor::Operands {
            native: scalars(an),
            boolean: scalars(&boolean),
            slot: scalars(&slot),
            gamma: scalars(&bus.gamma),
            scales: scales.map(scalar),
        },
        shared_coords,
        z,
        endpoints,
    )
}
