//! R1CS and the product tree share high-instance and component challenges,
//! then row challenges for as long as both have rows. The Keccak base joins
//! on its high-instance and wire coordinates. RMFE normalizes low instances last.
use super::*;
use cubic::{BooleanRow, Cubic, Row, Weight};
use donor::{__generic as basis, kernels};

const ONE: F128 = F128::ONE;
const ZERO: F128 = F128::ZERO;

fn eq_axes(q: &LocalPoint, low: usize) -> [Vec<F128>; 4] {
    [&q.y[low..], q.z.as_slice(), q.a.as_slice(), &q.y[..low]].map(|v| eq_table(&native_point(v)))
}
fn gate_rows(parts: &[Part], start: usize, z: usize, a: usize, low: usize) -> Vec<Row> {
    let count = 1 << low;
    // Enumerate the original component/row/low-instance order before the
    // workers allocate each row's one owned ABC vector. Only this small job
    // list is additional storage; no ABC payload is copied.
    let mut jobs = Vec::new();
    for (c, p) in parts.iter().enumerate() {
        let ch = &p.channels[start..start + 3];
        let width = ch.iter().map(Vec::len).max().unwrap();
        for j in 0..width {
            for l in 0..count.min(p.n) {
                jobs.push((c, j, l));
            }
        }
    }
    parallel::map_collect(jobs.len(), |job| {
        let (c, j, l) = jobs[job];
        let p = &parts[c];
        let ch = &p.channels[start..start + 3];
        let values = (l..p.n)
            .step_by(count)
            .map(|y| std::array::from_fn(|i| ch[i].get(j).map_or(ZERO, |v| v.field(y))))
            .collect();
        Row {
            index: ((l << a | j) << z) | c,
            values,
        }
    })
}
/// Predict before allocating: only original packed Boolean channels qualify.
fn packed_boolean_qualifies(parts: &[Part], widths: [usize; 4]) -> bool {
    let mut rows = 0u128;
    let mut dense = 0u128;
    let mut successor = 0u128;
    for part in parts.iter().filter(|part| part.n != 0) {
        let channels = &part.channels[3..6];
        let width = channels.iter().map(Vec::len).max().unwrap();
        rows += width as u128;
        dense += width as u128 * part.n as u128 * std::mem::size_of::<cubic::Abc>() as u128;
        successor +=
            width as u128 * part.n.div_ceil(8) as u128 * std::mem::size_of::<cubic::Abc>() as u128;
    }
    // Small executions avoid even scanning the channel representations.
    if widths[0] < 3 || dense < 64 << 20 {
        return false;
    }
    let mut packed = 0u128;
    let mut bits_only = true;
    for part in parts.iter().filter(|part| part.n != 0) {
        for value in part.channels[3..6].iter().flatten() {
            match value {
                tables::Values::Bits(words) => packed += words.len() as u128 * 8,
                _ => bits_only = false,
            }
        }
    }
    let initial = dense + rows * std::mem::size_of::<Row>() as u128;
    let transition = successor
        + packed
        + rows * (std::mem::size_of::<BooleanRow>() + std::mem::size_of::<Row>()) as u128;
    bits_only && initial.saturating_sub(transition) >= 32 << 20
}
pub(super) fn ordinary_boolean(parts: &[Part], widths: [usize; 4], weights: Vec<Weight>) -> Cubic {
    if packed_boolean_qualifies(parts, widths) {
        let captured = tracing::info_span!("Packed Boolean capture").in_scope(|| {
            let jobs: Vec<_> = parts
                .iter()
                .enumerate()
                .filter(|(_, part)| part.n != 0)
                .flat_map(|(component, part)| {
                    let width = part.channels[3..6].iter().map(Vec::len).max().unwrap();
                    (0..width).map(move |row| (component, part, row))
                })
                .collect();
            parallel::map_collect(jobs.len(), |index| {
                let (component, part, row) = jobs[index];
                BooleanRow {
                    index: (row << widths[1]) | component,
                    length: part.n,
                    bits: std::array::from_fn(|operand| {
                        match part.channels[3 + operand].get(row) {
                            Some(tables::Values::Bits(words)) => words.clone(),
                            None => vec![],
                            _ => unreachable!("Boolean capture was checked before allocation"),
                        }
                    }),
                }
            })
        });
        return Cubic::from_boolean_rows(widths, captured, weights);
    }
    Cubic::new(
        widths,
        gate_rows(parts, 3, widths[1], widths[2], 0),
        weights,
        ONE,
    )
}
struct PackedRow {
    component: usize,
    row: usize,
    operands: Vec<[u32; 3]>,
}
fn embedded(parts: &[Part]) -> Vec<PackedRow> {
    let jobs: Vec<_> = parts
        .iter()
        .enumerate()
        .flat_map(|(c, part)| {
            let rows = part.channels[3..6].iter().map(Vec::len).max().unwrap();
            (0..rows).map(move |row| (c, part, row))
        })
        .collect();
    parallel::map_collect(jobs.len(), |i| {
        let (component, p, row) = jobs[i];
        let ch = &p.channels[3..6];
        if ch.iter().all(|col| {
            col.get(row)
                .is_none_or(|r| r.bits().iter().all(|&v| v == 0))
        }) {
            return None;
        }
        let mut operands = Vec::with_capacity(p.n.div_ceil(16));
        for block in 0..p.n.div_ceil(512) {
            let [aa, bb, cc] = std::array::from_fn(|j| {
                let mut v = [0; 8];
                if let Some(r) = ch[j].get(row) {
                    let words = &r.bits()[8 * block..];
                    let n = words.len().min(8);
                    v[..n].copy_from_slice(&words[..n]);
                }
                kernels::embed(&v)
            });
            operands.extend(
                aa.into_iter()
                    .zip(bb)
                    .zip(cc)
                    .take(p.n.div_ceil(16) - 32 * block)
                    .map(|((a, b), c)| [a, b, c]),
            );
        }
        Some(PackedRow {
            component,
            row,
            operands,
        })
    })
    .into_iter()
    .flatten()
    .collect()
}
fn rmfe_products(rows: &[PackedRow], w: &Weight) -> Vec<F128> {
    parallel::map_reduce_with_state(
        rows.len(),
        || (),
        || vec![ZERO; 47],
        |(), out, j| {
            let row = &rows[j];
            let scale = w.axes[1][row.component] * w.axes[2][row.row];
            if scale == ZERO {
                return;
            }
            let mut bits = [0u64; 64];
            for (g, block) in row.operands.chunks(32).enumerate() {
                let e: [[u32; 32]; 3] = std::array::from_fn(|j| {
                    std::array::from_fn(|i| block.get(i).map_or(0, |v| v[j]))
                });
                bits[..32].copy_from_slice(&crate::kernels::packed::products(&e[0], &e[1], &e[2]));
                bits[32..].fill(0);
                basis::transpose64(&mut bits);
                let weights = &w.axes[0][32 * g..];
                let n = weights.len().min(block.len());
                // Each 32-bit mask selects the live packs contributing to this coefficient.
                for (j, &mask) in bits[..47].iter().enumerate() {
                    let mut mask = mask as u32;
                    let mut sum = ZERO;
                    while mask != 0 {
                        let i = mask.trailing_zeros() as usize;
                        if i < n {
                            sum += weights[i];
                        }
                        mask &= mask - 1;
                    }
                    out[j] += scale * sum;
                }
            }
        },
        |mut a, b| {
            for (v, w) in a.iter_mut().zip(b) {
                *v += w;
            }
            a
        },
    )
}
fn packed_boolean(
    ps: &mut ProverState,
    s: &Shape,
    parts: &[Part],
    q: &LocalPoint,
) -> (Cubic, [F128; 16]) {
    let rows = tracing::info_span!("RMFE16 embedding").in_scope(|| embedded(parts));
    let mut axes = eq_axes(q, 4);
    axes[3] = vec![ONE];
    let weight = Weight { scale: ONE, axes };
    let products =
        tracing::info_span!("RMFE16 product projection").in_scope(|| rmfe_products(&rows, &weight));
    ps.add_scalars(&products);
    ps.grind(grinding_bits(crate::verifier::rmfe::PROJECTION_DEGREE));
    let xi = ps.sample();
    let mu = basis::mu_at(xi);
    let evaluate = basis::PolyEval::new(xi, 3);
    let rows = tracing::info_span!("RMFE16 field table construction").in_scope(|| {
        parallel::map_collect(rows.len(), |i| {
            let r = &rows[i];
            Row {
                index: r.row << s.z() | r.component,
                values: r
                    .operands
                    .iter()
                    .map(|v| v.map(|x| evaluate.eval(&[u64::from(x)])))
                    .collect(),
            }
        })
    });
    (
        Cubic::new(
            [s.y() - 4, s.z(), s.a(), 0],
            rows,
            vec![weight],
            mu.iter().sum(),
        ),
        mu,
    )
}
fn rs64_factors(high: &[E], z: &[E], a: &[E]) -> [Vec<[F128; 2]>; 4] {
    let fixed = crate::verifier::rs64::INNER.min(high.len());
    let equality = |point: &[E]| point.iter().map(|&r| {
        let r = native(r);
        [ONE + r, r]
    }).collect::<Vec<_>>();
    let mut packs: Vec<_> = (0..fixed).map(|bit| {
        [ONE, native(crate::verifier::rs64::inner()[1 << bit])]
    }).collect();
    packs.extend(equality(&high[fixed..]));
    [packs, equality(z), equality(a), vec![]]
}
fn packed_rs64(
    ps: &mut ProverState,
    s: &Shape,
    parts: &[Part],
    q: &LocalPoint,
) -> (Cubic, Vec<F128>) {
    use crate::verifier::rs64::{LOW, PRODUCT_DEGREE, weights};
    let rows: Vec<rs64::Operands> = parts
        .iter()
        .enumerate()
        .flat_map(|(component, p)| {
            let ch = &p.channels[3..6];
            let rows = ch.iter().map(Vec::len).max().unwrap();
            (0..rows).filter_map(move |row| {
                let words: [&[u64]; 3] =
                    std::array::from_fn(|j| ch[j].get(row).map_or(&[][..], |r| r.bits()));
                words
                    .iter()
                    .any(|w| w.iter().any(|&v| v != 0))
                    .then_some(rs64::Operands {
                        component,
                        row,
                        words,
                    })
            })
        })
        .collect();
    let (packs, rest) = rs64::pack_weights(&native_point(&q.y[LOW..]));
    let zz = eq_table(&native_point(&q.z));
    let aa = eq_table(&native_point(&q.a));
    let sent = tracing::info_span!("RS64 message")
        .in_scope(|| rs64::message(&rows, &rest, |r| zz[r.component] * aa[r.row]));
    ps.add_scalars(&sent);
    ps.grind(grinding_bits(PRODUCT_DEGREE));
    let mu: Vec<F128> = weights(scalar(ps.sample()))
        .into_iter()
        .map(native)
        .collect();
    let folded = tracing::info_span!("RS64 fold").in_scope(|| rs64::fold(&rows, &mu));
    let rows = rows
        .iter()
        .zip(folded)
        .map(|(r, values)| Row {
            index: r.row << s.z() | r.component,
            values,
        })
        .collect();
    let weight = Weight {
        scale: ONE,
        axes: [packs, zz, aa, vec![ONE]],
    };
    (
        Cubic::new([s.y() - LOW, s.z(), s.a(), 0], rows, vec![weight], ONE)
            .with_factored_axes(rs64_factors(&q.y[LOW..], &q.z, &q.a)),
        mu,
    )
}

/// Legacy-layout oracle used only by the packing regression test.
#[cfg(test)]
struct ComponentPack {
    component: usize,
    row: usize,
    words: [Vec<u64>; 3],
}

#[cfg(test)]
fn component_packs(parts: &[Part]) -> Vec<ComponentPack> {
    let mut rows: Vec<_> = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.n != 0)
        .flat_map(|(component, p)| {
            let width = p.channels[3..6].iter().map(Vec::len).max().unwrap();
            (0..width.div_ceil(64)).map(move |row| ComponentPack {
                component,
                row,
                words: std::array::from_fn(|_| vec![0; p.n]),
            })
        })
        .collect();
    // Dispatch across both row groups and instance blocks. A single hot
    // component must not reduce this conversion to one task per row group.
    let mut jobs = Vec::new();
    for row in &mut rows {
        let source = &parts[row.component].channels[3..6];
        let first_row = row.row * 64;
        let [a, b, c] = &mut row.words;
        for (block, ((a, b), c)) in a
            .chunks_mut(64)
            .zip(b.chunks_mut(64))
            .zip(c.chunks_mut(64))
            .enumerate()
        {
            jobs.push((source, first_row, block, [a, b, c]));
        }
    }
    parallel::chunks_mut(&mut jobs, 1, |_, job| {
        let (source, first_row, block, dst) = &mut job[0];
        for operand in 0..3 {
            let mut bits = [0u64; 64];
            for (local, word) in bits.iter_mut().enumerate() {
                *word = source[operand]
                    .get(*first_row + local)
                    .and_then(|row| row.bits().get(*block))
                    .copied()
                    .unwrap_or(0);
            }
            basis::transpose64(&mut bits);
            let live = dst[operand].len();
            dst[operand].copy_from_slice(&bits[..live]);
        }
    });
    drop(jobs);
    // Match the instance-packed path: an identically zero ABC group has no
    // contribution to either the product polynomial or its normalization.
    // Keep original group indices, including gaps, for the public row weights.
    rows.retain(|row| row.words.iter().any(|words| words.iter().any(|&word| word != 0)));
    rows
}

fn packed_component_rs64(
    ps: &mut ProverState,
    s: &Shape,
    parts: &[Part],
    q: &LocalPoint,
) -> (Cubic, Vec<F128>) {
    use crate::verifier::rs64::{INNER, PRODUCT_DEGREE, weights};
    let rows: Vec<_> = parts.iter().enumerate().flat_map(|(component, part)| {
        part.component_packs.as_deref().unwrap_or_default().iter().map(move |row| rs64::Operands {
            component,
            row: row.row,
            words: row.words.each_ref().map(Vec::as_slice),
        })
    }).collect();
    // The first seven *instance* bits now enumerate packs instead of lanes.
    // The same fixed independent weights and arithmetic kernels apply.
    let (packs, _) = rs64::pack_weights(&native_point(&q.y));
    let zz = eq_table(&native_point(&q.z));
    let aa = eq_table(&native_point(&q.a[6..]));
    let sent = tracing::info_span!("RS64 message").in_scope(|| {
        // A hot component can have very few row groups. Split long instance
        // vectors at a power-of-two boundary above the seven fixed pack bits
        // so all workers still use exactly the existing message kernel.
        let chunk_bits = s.y().min(12);
        let chunk = 1usize << chunk_bits;
        let rest = eq_table(&native_point(&q.y[INNER.min(chunk_bits)..chunk_bits]));
        let high = eq_table(&native_point(&q.y[chunk_bits..]));
        let mut segments = Vec::new();
        let mut scales = Vec::new();
        for row in &rows {
            for first in (0..row.words[0].len()).step_by(chunk) {
                let end = (first + chunk).min(row.words[0].len());
                scales.push(zz[row.component] * aa[row.row] * high[first / chunk]);
                segments.push(rs64::Operands {
                    component: row.component,
                    row: segments.len(),
                    words: row.words.map(|words| &words[first..end]),
                });
            }
        }
        rs64::message(&segments, &rest, |r| scales[r.row])
    });
    ps.add_scalars(&sent);
    ps.grind(grinding_bits(PRODUCT_DEGREE));
    let mu: Vec<_> = weights(scalar(ps.sample())).into_iter().map(native).collect();
    let folded = tracing::info_span!("RS64 fold")
        .in_scope(|| rs64::fold_blocked(&rows, &mu, 4096));
    let rows = rows.iter().zip(folded).map(|(r, values)| Row {
        index: r.row << s.z() | r.component,
        values,
    }).collect();
    let bit = Cubic::new(
        [s.y(), s.z(), s.a() - 6, 0],
        rows,
        vec![Weight { scale: ONE, axes: [packs, zz, aa, vec![ONE]] }],
        ONE,
    ).with_bounded_instance_jobs()
        .with_factored_axes(rs64_factors(&q.y, &q.z, &q.a[6..]));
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
    fn message(&self) -> [F128; 4] {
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
fn bus(ps: &mut ProverState, s: &Shape, parts: &[Part], low: usize) -> Bus {
    ps.grind(grinding_bits(quadratic::fingerprint_degree(s)));
    let gamma = ps.sample_vec(s.program.tuple_words as usize);
    let beta = ps.sample();
    let upper = s.slot_bits.saturating_sub(1);
    let width = s.program.words();
    let maps = s.key.maps.get_or_init(|| PreparedMaps::new(s.key));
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
        maps.component(s.key, *c)
            .fingerprints(*channel, *row, &parts[*c], &gamma, beta, *first, dst);
    });
    let jobs: Vec<_> = pairs
        .iter()
        .flat_map(|(side, c, parent, [left, right])| {
            (0..(1 << low).min(left.len()))
                .map(move |l| (*side, ((l << upper | parent) << s.z()) | c, l, left, right))
        })
        .collect();
    let lifted = parallel::map_collect(jobs.len(), |j| {
        let (side, index, l, left, right) = jobs[j];
        let values = (l..left.len())
            .step_by(1 << low)
            .map(|i| {
                let a = left[i] + ONE;
                let b = right.get(i).map_or(ZERO, |&v| v + ONE);
                [a, b, a + b]
            })
            .collect();
        (side, Row { index, values })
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
    let axes = [&y[low..], z, a, &y[..low]].map(eq_table);
    let order = [&y[low..], z, a, &y[..low]].concat();
    let sides = rows.map(|r| {
        Cubic::new(
            [s.y() - low, s.z(), upper, low],
            r,
            vec![Weight {
                scale: ONE,
                axes: axes.clone(),
            }],
            ONE,
        )
    });
    Bus {
        sides,
        mix,
        order,
        bias: ONE + mix,
        round: 0,
        gamma,
    }
}
fn shared(ps: &mut ProverState, messages: &[&[F128]]) -> F128 {
    for m in messages {
        ps.add_scalar(m[0]);
        ps.add_scalars(&m[2..]);
    }
    ps.grind(grinding_bits(
        messages.iter().map(|m| m.len() - 1).max().unwrap() as u128,
    ));
    ps.sample()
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
        let _span = tracing::info_span!("Common axis transitions").entered();
        while self.axis < self.schedule.axis().min(2) {
            self.nat.next();
            self.bit.next();
            self.bus.next();
            self.axis += 1;
        }
    }
    fn round(&mut self, ps: &mut ProverState, k: Option<(&[F128], bool)>) -> F128 {
        let _span = tracing::info_span!("Common reduction round").entered();
        let [n, b, p] = self.schedule.active();
        let messages = [
            n.then(|| {
                tracing::info_span!("Common native messages").in_scope(|| self.nat.message())
            }),
            b.then(|| {
                tracing::info_span!("Common Boolean messages").in_scope(|| self.bit.message())
            }),
            p.then(|| tracing::info_span!("Common bus messages").in_scope(|| self.bus.message())),
        ];
        let transcript_span = tracing::info_span!("Common transcript").entered();
        for msg in messages.into_iter().flatten() {
            ps.add_scalar(msg[0]);
            ps.add_scalars(&msg[2..]);
        }
        if let Some((coeff, normalized)) = k {
            ps.add_round_poly(coeff, normalized);
        } else {
            ps.grind(grinding_bits(3));
        }
        let r = ps.sample();
        drop(transcript_span);
        if n {
            tracing::info_span!("Common native binds").in_scope(|| self.nat.bind(r));
        }
        if b {
            tracing::info_span!("Common Boolean binds").in_scope(|| self.bit.bind(r));
        }
        if p {
            tracing::info_span!("Common bus binds").in_scope(|| self.bus.bind(r));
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
        if self.schedule.keccak_only(axis) {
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
pub(super) fn original_low(
    parts: &[Part],
    a: &[F128],
    z: &[F128],
    high: &[F128],
    scales: &[F128; 3],
) -> Vec<F128> {
    let head = a.len().min(6);
    let mut low = eq_table(&a[..head]);
    low.resize(64, ZERO);
    let fold = crate::kernels::packed::BitColumnWeights::new(&low);
    let aa = eq_table(&a[head..]);
    let zz = eq_table(z);
    let yy = eq_table(high);
    let jobs = parts
        .iter()
        .enumerate()
        .flat_map(|(c, p)| {
            (0..3).flat_map(move |j| {
                p.channels[j + 3]
                    .chunks(64)
                    .enumerate()
                    .map(move |(tile, rows)| (c, j, tile, rows, p.n))
            })
        })
        .collect::<Vec<_>>();
    parallel::map_reduce(
        jobs.len(),
        || [ZERO; 16],
        |i| {
            let (c, j, t, rows, n) = jobs[i];
            let mut total = [ZERO; 16];
            for group in 0..n.div_ceil(64) {
                let mut inputs = [0; 64];
                for (dst, row) in inputs.iter_mut().zip(rows) {
                    *dst = row.bits()[group];
                }
                let sums = fold.fold(&inputs);
                for (h, ch) in sums.as_chunks::<16>().0.iter().enumerate() {
                    if let Some(&w) = yy.get(4 * group + h) {
                        for (d, &v) in total.iter_mut().zip(ch) {
                            *d += w * v;
                        }
                    }
                }
            }
            let scale = aa[t] * zz[c] * scales[j];
            total.map(|v| scale * v)
        },
        |a, b| std::array::from_fn(|i| a[i] + b[i]),
    )
    .to_vec()
}
pub(super) fn prove(
    ps: &mut ProverState,
    s: &Shape,
    parts: &[Part],
    k: Option<prefix::Prefix>,
) -> (
    tensor::Operands,
    Vec<F128>,
    Vec<F128>,
    Option<[keccak::Opening; 2]>,
) {
    let setup_span = tracing::info_span!("Common row and weight setup").entered();
    let mut random =
        || LocalPoint::from_rounds(scalars(&query(ps, s.a() + s.y() + s.z())), s.a(), s.y());
    let tau = random();
    let q = random();
    let backend = s.program.profile.boolean;
    let low = backend.low();
    let nat = Cubic::new(
        [s.y() - low, s.z(), s.a(), low],
        gate_rows(parts, 0, s.z(), s.a(), low),
        vec![Weight {
            scale: ONE,
            axes: eq_axes(&tau, low),
        }],
        ONE,
    );
    let (bit, mu) = match backend {
        BooleanBackend::Rmfe16 => {
            let (bit, mu) = tracing::info_span!("Common RMFE projection")
                .in_scope(|| packed_boolean(ps, s, parts, &q));
            (bit, mu.to_vec())
        }
        BooleanBackend::Rs64 => {
            tracing::info_span!("Common RS64 skip").in_scope(|| packed_rs64(ps, s, parts, &q))
        }
        BooleanBackend::Rs64Component | BooleanBackend::Rs64ComponentWords => {
            tracing::info_span!("Common component RS64 skip")
                .in_scope(|| packed_component_rs64(ps, s, parts, &q))
        }
        BooleanBackend::Ordinary => (
            ordinary_boolean(
                parts,
                [s.y(), s.z(), s.a(), 0],
                vec![Weight {
                    scale: ONE,
                    axes: eq_axes(&q, 0),
                }],
            ),
            vec![],
        ),
    };
    drop(setup_span);
    let bus = tracing::info_span!("Tiled product preparation").in_scope(|| bus(ps, s, parts, low));
    let mut common = Common {
        schedule: quadratic::Schedule::new(s, low),
        axis: 0,
        nat,
        bit,
        bus,
    };
    common.align();
    let endpoints = k.map(|k| {
        if low == 0 {
            let _span = tracing::info_span!("Common before Keccak base").entered();
            for _ in 0..s.y().min(4) {
                common.round(ps, None);
            }
        }
        tracing::info_span!("Tiled packed Keccak base with R1CS").in_scope(|| {
            k.base(ps, s, |ps, axis, coeff, normalized| {
                common.with_keccak(ps, axis, coeff, normalized)
            })
        })
    });
    {
        let _span = tracing::info_span!("Common after Keccak base").entered();
        while common.schedule.axis() < 3 {
            common.round(ps, None);
        }
    }
    let _finalization_span = tracing::info_span!("Common finalization").entered();
    let Common {
        schedule,
        mut nat,
        bit,
        mut bus,
        ..
    } = common;
    let [shared_coords, z, rows] = schedule.points;
    let an = &rows[..s.a()];
    let component = backend.component_rows();
    let mut ab = if component { rows[..s.a() - 6].to_vec() } else { an.to_vec() };
    let mut slot = rows[..s.slot_bits.saturating_sub(1)].to_vec();
    ps.add_scalars(&bit.value());
    nat.next();
    bus.next();
    let mut scales = [ZERO; 8];
    let mut lo = vec![];
    if component {
        let _span = tracing::info_span!("Common RS64 component normalization").entered();
        let bs: [F128; 3] = std::array::from_fn(|_| ps.sample());
        let (aa, zz) = (eq_table(&ab), eq_table(&z));
        let rows: Vec<_> = parts.iter().enumerate().flat_map(|(component, part)| {
            let (aa, zz, bs) = (&aa, &zz, &bs);
            part.component_packs.as_deref().unwrap_or_default().iter().flat_map(move |row| {
                (0..3).map(move |j| (aa[row.row] * zz[component] * bs[j], row.words[j].as_slice()))
            })
        }).collect();
        let mut norm = rs64::normalize(&rows, &eq_table(&shared_coords));
        let mut weights = mu;
        let mut point = Vec::with_capacity(6);
        for _ in 0..6 {
            let prod = crate::kernels::sumcheck::product_round(&weights, &norm);
            let r = shared(ps, &[&prod]);
            point.push(r);
            poly::fold(&mut norm, r);
            poly::fold(&mut weights, r);
        }
        ps.add_scalar(norm[0]);
        point.extend(ab);
        ab = point;
        scales[3..6].copy_from_slice(&bs);
    } else if low != 0 {
        let bs = std::array::from_fn(|_| ps.sample());
        let mut norm = if backend == BooleanBackend::Rs64 {
            tracing::info_span!("Common RS64 normalization").in_scope(|| {
                let (aa, zz) = (eq_table(an), eq_table(&z));
                let rows: Vec<(F128, &[u64])> = parts
                    .iter()
                    .enumerate()
                    .flat_map(|(c, p)| {
                        let (aa, zz, bs) = (&aa, &zz, &bs);
                        (0..3).flat_map(move |j| {
                            p.channels[j + 3]
                                .iter()
                                .enumerate()
                                .map(move |(row, bits)| (aa[row] * zz[c] * bs[j], bits.bits()))
                        })
                    })
                    .collect();
                rs64::normalize(&rows, &eq_table(&shared_coords))
            })
        } else {
            tracing::info_span!("Common RMFE normalization")
                .in_scope(|| original_low(parts, an, &z, &shared_coords, &bs))
        };
        let mut weights = mu;
        for _ in 0..low {
            let prod = crate::kernels::sumcheck::product_round(&weights, &norm);
            let r = shared(ps, &[&nat.message(), &prod, &bus.message()]);
            lo.push(r);
            nat.bind(r);
            bus.bind(r);
            poly::fold(&mut norm, r);
            poly::fold(&mut weights, r);
        }
        ps.add_scalar(norm[0]);
        scales[3..6].copy_from_slice(&bs);
    }
    ps.add_scalars(&nat.value());
    for side in &bus.sides {
        let [a, b, _] = side.value();
        ps.add_scalars(&[ONE + a, ONE + b]);
    }
    slot.insert(0, ps.sample());
    for w in &mut scales[..3] {
        *w = ps.sample();
    }
    if low != 0 || component {
        let a = ps.sample();
        for w in &mut scales[3..6] {
            *w *= a;
        }
    } else {
        for w in &mut scales[3..6] {
            *w = ps.sample();
        }
    }
    for w in &mut scales[6..] {
        *w = ps.sample();
    }
    lo.extend(shared_coords);
    (
        tensor::Operands {
            native: scalars(an),
            boolean: scalars(&ab),
            slot: scalars(&slot),
            gamma: scalars(&bus.gamma),
            scales: scales.map(scalar),
        },
        lo,
        z,
        endpoints,
    )
}

#[cfg(test)]
mod boolean_capture_tests {
    use super::*;

    #[test]
    fn component_pack_transpose_preserves_ragged_rows_and_instances() {
        let parts: Vec<_> = [0usize, 1, 3, 63, 64, 65, 129]
            .into_iter()
            .enumerate()
            .map(|(component, n)| Part {
                n,
                input: vec![],
                word_input: None, component_packs: None,
                channels: std::array::from_fn(|channel| {
                    if channel < 3 { return vec![]; }
                    let width = [65, 130, 129][channel - 3];
                    (0..width).map(|row| {
                        let mut words = vec![u64::MAX; n.div_ceil(64)];
                        for instance in 0..n {
                            let bit = (component * 7 + channel * 11 + row * 3 + instance) % 5 < 2;
                            let mask = 1u64 << (instance % 64);
                            words[instance / 64] = (words[instance / 64] & !mask)
                                | (u64::from(bit) << (instance % 64));
                        }
                        tables::Values::Bits(words)
                    }).collect()
                }),
            }).collect();
        let packed = component_packs(&parts);
        assert_eq!(packed.len(), 6 * 3);
        for row in &packed {
            let p = &parts[row.component];
            for operand in 0..3 {
                assert_eq!(row.words[operand].len(), p.n);
                for instance in 0..p.n {
                    for lane in 0..64 {
                        let source = p.channels[3 + operand].get(64 * row.row + lane)
                            .map_or(0, |v| (v.bits()[instance / 64] >> (instance % 64)) & 1);
                        assert_eq!((row.words[operand][instance] >> lane) & 1, source);
                    }
                }
            }
        }
        // The normalization reconstructs ordinary low-row coordinates rather
        // than the former low-instance coordinates, including the ragged tail.
        let y = eq_table(&[F128::new(3, 5); 8]);
        let high_a = eq_table(&[F128::new(7, 11); 2]);
        let z = eq_table(&[F128::new(13, 17); 3]);
        let bs = [F128::new(19, 23), F128::new(29, 31), F128::new(37, 41)];
        let rows: Vec<_> = packed.iter().flat_map(|r| {
            let (high_a, z, bs) = (&high_a, &z, &bs);
            (0..3).map(move |j| (high_a[r.row] * z[r.component] * bs[j], r.words[j].as_slice()))
        }).collect();
        let normalized = rs64::normalize(&rows, &y);
        for (lane, &actual) in normalized.iter().enumerate() {
            let mut expected = ZERO;
            for (c, p) in parts.iter().enumerate() {
                for (j, &scale) in bs.iter().enumerate() {
                    for (a, row) in p.channels[3 + j].iter().enumerate().filter(|(a, _)| a % 64 == lane) {
                        for (instance, &weight) in y.iter().enumerate().take(p.n) {
                            if row.bits()[instance / 64] >> (instance % 64) & 1 == 1 {
                                expected += high_a[a / 64] * z[c] * scale * weight;
                            }
                        }
                    }
                }
            }
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn capture_precedes_dense_allocation_only_when_public_savings_qualify() {
        for count in [7usize, 1 << 20] {
            let mut parts = vec![Part {
                n: count,
                input: vec![],
                word_input: None, component_packs: None,
                channels: std::array::from_fn(|channel| {
                    if channel >= 3 {
                        vec![tables::Values::Bits(vec![0; count.div_ceil(64)]); 2]
                    } else {
                        vec![]
                    }
                }),
            }];
            let reduction = ordinary_boolean(&parts, [20, 0, 1, 0], vec![]);
            if count == 7 {
                assert_eq!(reduction.rows.len(), 2);
                assert!(reduction.rows.iter().all(|row| row.values.len() == count));
            } else {
                // A dense conversion here would allocate 96 MiB of ABC first.
                assert!(reduction.rows.is_empty());
                // Reject already-projected field values before dense allocation.
                parts[0].channels[3][0] = tables::Values::Fields(vec![F128::new(3, 7)]);
                assert!(!packed_boolean_qualifies(&parts, [20, 0, 1, 0]));
            }
        }
    }
}
