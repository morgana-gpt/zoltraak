//! R1CS and the product tree share instance and component challenges,
//! then row challenges for as long as both have rows. The Keccak base joins
//! on its high-instance and wire coordinates. RS64 normalizes the low row bits last.
use super::*;
use cubic::{Cubic, Row};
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
            out.push(Row {
                index: (j << z) | c,
                values,
            });
        }
    }
    out
}

struct ComponentPack {
    component: usize,
    row: usize,
    words: [Vec<u64>; 3],
}

fn component_packs(parts: &[Part]) -> Vec<ComponentPack> {
    let groups: Vec<_> = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.n != 0)
        .flat_map(|(component, p)| {
            let width = p.channels[3..6].iter().map(Vec::len).max().unwrap();
            let groups = p.packed.as_ref().map_or(width.div_ceil(64), |w| w.groups());
            (0..groups).map(move |row| (component, row))
        })
        .collect();
    // Allocate columns across workers too. Reusing large heap pages can
    // otherwise make zeroing the columns a serial pass through every pack.
    let mut rows = parallel::map_collect(groups.len(), |i| {
        let (component, row) = groups[i];
        ComponentPack {
            component,
            row,
            words: std::array::from_fn(|_| vec![0; parts[component].n]),
        }
    });
    drop(groups);
    // Dispatch across both row groups and instance blocks. A single hot
    // component must not reduce this conversion to one task per row group.
    let mut jobs = Vec::new();
    for group in rows.chunk_by_mut(|x, y| x.component == y.component) {
        let part = &parts[group[0].component];
        // WG2 stores consecutive groups of one instance together. Visit a
        // short block of instances across adjacent groups before moving on
        // so the same input cache lines serve several output columns.
        let count = match &part.packed {
            Some(tables::Packed::Generated(_)) if group.len() > 1 => 256,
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

fn packed_component_rs64(
    ps: &mut ProverState,
    s: &Shape,
    rows: &[rs64::Operands],
    q: &LocalPoint,
) -> (Cubic, Vec<F128>) {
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
            for start in (0..row.words[0].len()).step_by(4096) {
                let end = (start + 4096).min(row.words[0].len());
                scales.push(zz[row.component] * aa[row.row] * high[start / 4096]);
                segments.push(rs64::Operands {
                    component: row.component,
                    row: segments.len(),
                    words: row.words.map(|words| &words[start..end]),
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
    let folded = rs64::fold(rows, &mu);
    let rows = rows
        .iter()
        .zip(folded)
        .map(|(r, values)| Row {
            index: r.row << s.z() | r.component,
            values,
        })
        .collect();
    let bit = Cubic::new([s.y(), s.z(), s.a() - LOW], rows, [packs, zz, aa]);
    (bit, mu)
}
struct Bus {
    sides: [Cubic; 2],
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
fn bus(ps: &mut ProverState, s: &Shape, parts: &[Part], maps: &PreparedMaps) -> Bus {
    ps.grind(grinding_bits(quadratic::fingerprint_degree(s)));
    let gamma = ps.sample_vec(s.program.tuple_words as usize);
    let beta = ps.sample();
    let upper = s.slot_bits.saturating_sub(1);
    let width = s.program.words();
    let mut pairs = Vec::new();
    for side in 0..2 {
        for (c, p) in parts.iter().enumerate().filter(|(_, p)| p.n != 0) {
            let slots = s.program.components[c].slots[side] as usize;
            for parent in 0..slots.div_ceil(2) {
                pairs.push((side, c, parent, p.n, 2 * parent + 1 < slots));
            }
        }
    }
    let mut pairs = parallel::map_collect(pairs.len(), |i| {
        let (side, c, parent, n, has_right) = pairs[i];
        // Every live slot is overwritten by its fingerprint job. A missing
        // sibling is the product identity and needs no column.
        (
            side,
            c,
            parent,
            [vec![ZERO; n], vec![ZERO; if has_right { n } else { 0 }]],
        )
    });
    // Share a single dispatch across components, slots and instance blocks.
    const BLOCK: usize = 2048;
    let mut jobs = Vec::new();
    for (side, c, parent, children) in &mut pairs {
        let slots = s.program.components[*c].slots[*side] as usize;
        for (j, child) in children.iter_mut().enumerate() {
            let slot = 2 * *parent + j;
            if slot < slots {
                for (i, dst) in child.chunks_mut(BLOCK).enumerate() {
                    jobs.push((*c, 6 + *side, slot << width, i * BLOCK, dst));
                }
            }
        }
    }
    parallel::chunks_mut(&mut jobs, 1, |_, job| {
        let (c, channel, row, first, dst) = &mut job[0];
        match &parts[*c].packed {
            Some(tables::Packed::Generated(images)) => {
                images.fingerprints(*channel - 6, *row >> width, &gamma, beta, *first, dst)
            }
            Some(tables::Packed::Words(w)) => {
                w.fingerprints(*channel - 6, *row, &gamma, beta, *first, dst)
            }
            None => maps.fingerprints(*c, *channel, *row, &parts[*c], &gamma, beta, *first, dst),
        }
    });
    let lifted = parallel::map_collect(pairs.len(), |j| {
        let (side, c, parent, [left, right]) = &pairs[j];
        let values = left
            .iter()
            .enumerate()
            .map(|(i, &l)| {
                let a = l + ONE;
                let b = right.get(i).map_or(ZERO, |&v| v + ONE);
                [a, b, a + b]
            })
            .collect();
        (
            *side,
            Row {
                index: (parent << s.z()) | c,
                values,
            },
        )
    });
    let mut rows: [Vec<Row>; 2] = Default::default();
    for (side, row) in lifted {
        rows[side].push(row);
    }
    let mut products = Vec::new();
    for (_, _, _, [left, right]) in &mut pairs {
        products.extend(left.chunks_mut(BLOCK).zip(right.chunks(BLOCK)));
    }
    parallel::chunks_mut(&mut products, 1, |_, job| {
        let (left, right) = &mut job[0];
        for (v, &r) in left.iter_mut().zip(right.iter()) {
            *v *= r;
        }
    });
    let mut trees: [crate::kernels::product_gkr::Segments; 2] = Default::default();
    for (side, c, parent, [left, _]) in pairs {
        let first = (parent << s.z() | c) << s.y();
        trees[side].push((first, left));
    }
    let (point, _) = tracing::info_span!("Tiled upper product tree")
        .in_scope(|| crate::kernels::product_gkr::prove_products(s.y() + s.z() + upper, trees, ps));
    let mix = ps.sample();
    let (y, rest) = point.split_at(s.y());
    let (z, a) = rest.split_at(s.z());
    let axes = [y, z, a].map(eq_table);
    let sides = rows.map(|r| Cubic::new([s.y(), s.z(), upper], r, axes.clone()));
    Bus {
        sides,
        mix,
        order: point,
        bias: ONE + mix,
        round: 0,
        gamma,
    }
}
struct Common {
    schedule: quadratic::Schedule<F128>,
    axis: usize,
    nat: Cubic,
    bit: Cubic,
    bus: Bus,
}
impl Common {
    fn align(&mut self) {
        while self.axis < self.schedule.axis().min(2) {
            self.nat.next();
            self.bit.next();
            self.bus.next();
            self.axis += 1;
        }
    }
    fn round(&mut self, ps: &mut ProverState, k: Option<(&[F128], bool)>) -> F128 {
        let [n, b, p] = self.schedule.active();
        for msg in [
            n.then(|| self.nat.message()),
            b.then(|| self.bit.message()),
            p.then(|| self.bus.message()),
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
            self.nat.bind(r);
        }
        if b {
            self.bit.bind(r);
        }
        if p {
            self.bus.bind(r);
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
    parts: &[Part],
    k: Option<prefix::Prefix>,
    maps: &PreparedMaps,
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
    let nat = Cubic::new(
        [s.y(), s.z(), s.a()],
        native_rows(parts, s.z()),
        [&tau.y, &tau.z, &tau.a].map(|v| eq_table(&native_point(v))),
    );
    let packed = component_packs(parts);
    let operands: Vec<_> = packed
        .iter()
        .map(|row| rs64::Operands {
            component: row.component,
            row: row.row,
            words: row.words.each_ref().map(Vec::as_slice),
        })
        .collect();
    let (bit, mu) = tracing::info_span!("Common component RS64 projection")
        .in_scope(|| packed_component_rs64(ps, s, &operands, &q));
    let bus = tracing::info_span!("Tiled product preparation").in_scope(|| bus(ps, s, parts, maps));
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
            k.base(ps, s, |ps, axis, coeff, normalized| {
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
