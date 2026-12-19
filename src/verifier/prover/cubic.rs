//! A common quadratic layer over ragged rows. Only materialize the next
//! axis after the previous one has collapsed, so different component widths
//! and call counts do not multiply one another.
use super::*;
use primitives::field::F128Unreduced;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::OnceLock;
mod ranges;
#[cfg(test)]
mod scheduling_tests;
pub(super) type Abc = [F128; 3];
const EMPTY: Abc = [F128::ZERO; 3];
pub(super) struct Row {
    pub index: usize,
    pub values: Vec<Abc>,
}
/// Original Boolean columns, before any instance challenge is bound.
pub(super) struct BooleanRow {
    pub index: usize,
    pub length: usize,
    pub bits: [Vec<u64>; 3],
}
struct BooleanRows {
    rows: Vec<BooleanRow>,
    challenges: Vec<F128>,
    lookup: Vec<F128>,
}
impl BooleanRows {
    fn value(&self, row: &BooleanRow, instance: usize) -> Abc {
        let block = 1usize << self.challenges.len();
        let first = instance * block;
        if first >= row.length {
            return EMPTY;
        }
        let mask = (1u64 << block.min(row.length - first)) - 1;
        std::array::from_fn(|operand| {
            // Block widths are 1, 2, 4 or 8 bits, so no block straddles a word.
            let word = row.bits[operand].get(first / 64).copied().unwrap_or(0);
            self.lookup[((word >> (first % 64)) & mask) as usize]
        })
    }
    fn length(&self, row: &BooleanRow) -> usize {
        row.length.div_ceil(1 << self.challenges.len())
    }
    fn bind(&mut self, challenge: F128) {
        self.challenges.push(challenge);
        let weights = eq_table(&self.challenges);
        self.lookup = vec![F128::ZERO; 1 << weights.len()];
        for (bit, weight) in weights.into_iter().enumerate() {
            let (low, high) = self.lookup[..2 << bit].split_at_mut(1 << bit);
            for (previous, value) in low.iter().zip(high) {
                *value = *previous + weight;
            }
        }
    }
    fn materialize(self) -> Vec<Row> {
        parallel::map_collect(self.rows.len(), |index| {
            let row = &self.rows[index];
            Row {
                index: row.index,
                values: (0..self.length(row))
                    .map(|instance| self.value(row, instance))
                    .collect(),
            }
        })
    }
}
pub(super) struct Weight {
    pub scale: F128,
    pub axes: [Vec<F128>; 4],
}
/// Nonzero triples on the current component cube. Indices are the original
/// component coordinates with only already-bound low bits removed.
struct ComponentRow {
    index: usize,
    values: Vec<(usize, Abc)>,
}
#[derive(Default)]
struct ComponentScratch {
    pairs: Vec<usize>,
    table: Vec<[F128; 4]>,
}
struct FactoredWeight {
    /// Normalized leaves: the nonzero odd leaf is one. If it is zero,
    /// the even leaf is one instead; the dense axis retains its scalar.
    axes: [Vec<[F128; 2]>; 4],
    rounds: [usize; 4],
    claim: Option<F128>,
    polynomial: OnceLock<[F128; 4]>,
}
pub(super) struct Cubic {
    widths: [usize; 4],
    axis: usize,
    pub rows: Vec<Row>,
    boolean: Option<BooleanRows>,
    components: Option<Vec<ComponentRow>>,
    weights: Vec<Weight>,
    kappa: F128,
    bounded_instance_jobs: bool,
    factored: Option<FactoredWeight>,
}
impl Cubic {
    pub fn new(widths: [usize; 4], rows: Vec<Row>, weights: Vec<Weight>, kappa: F128) -> Self {
        Self {
            widths,
            axis: 0,
            rows,
            boolean: None,
            components: None,
            weights,
            kappa,
            bounded_instance_jobs: false,
            factored: None,
        }
    }
    /// Opt in when the one weight is a tensor product of these exact leaf
    /// pairs. The RS64 caller supplies its fixed-basis and equality factors.
    /// Other weights and malformed dimensions retain the generic reducer.
    pub fn with_factored_axes(mut self, axes: [Vec<[F128; 2]>; 4]) -> Self {
        if self.weights.len() != 1
            || axes.iter().zip(self.widths).any(|(axis, width)| axis.len() != width)
            || self.weights[0].axes.iter().zip(self.widths)
                .any(|(axis, width)| axis.len() != 1usize << width)
        {
            return self;
        }
        let axes = axes.map(|axis| axis.into_iter().map(|[a, b]| {
            if b != F128::ZERO { [a * b.inv(), F128::ONE] }
            else if a != F128::ZERO { [F128::ONE, F128::ZERO] }
            else { [F128::ZERO; 2] }
        }).collect());
        self.factored = Some(FactoredWeight {
            axes,
            rounds: [0; 4],
            claim: None,
            polynomial: OnceLock::new(),
        });
        self
    }
    /// Bound long instance messages and give each row its own bind job.
    /// Existing backends retain their original scheduling unless they opt in.
    pub fn with_bounded_instance_jobs(mut self) -> Self {
        self.bounded_instance_jobs = true;
        self
    }
    pub fn from_boolean_rows(
        widths: [usize; 4],
        rows: Vec<BooleanRow>,
        weights: Vec<Weight>,
    ) -> Self {
        let mut result = Self::new(widths, vec![], weights, F128::ONE);
        result.boolean = Some(BooleanRows {
            rows,
            challenges: vec![],
            lookup: vec![F128::ZERO, F128::ONE],
        });
        result
    }
    fn tail(&self, w: &Weight, mut index: usize) -> F128 {
        let mut v = w.scale;
        for d in self.axis + 1..4 {
            let len = 1 << self.widths[d];
            v *= w.axes[d][index & (len - 1)];
            index >>= self.widths[d];
        }
        v
    }
    /// A cheap scheduling heuristic before either O(rows) partition scan.
    /// Production weights cover the current instance domain and halve with
    /// every bind. Empty weights and short domains retain the old schedule.
    fn instance_plan(
        &self,
        rows: usize,
        weight: impl Fn(usize) -> usize,
    ) -> Option<Vec<Range<usize>>> {
        if self.axis != 0
            || self.weights.iter().map(|w| w.axes[0].len()).max().unwrap_or(0) <= 256
        {
            return None;
        }
        ranges::plan(rows, parallel::num_threads(), weight)
    }
    pub fn message(&self) -> [F128; 4] {
        if let Some(weight) = &self.factored {
            return *weight.polynomial.get_or_init(|| self.compute_message());
        }
        self.compute_message()
    }
    fn compute_message(&self) -> [F128; 4] {
        if let Some(rows) = &self.boolean {
            return self.boolean_message(rows);
        }
        if let Some(rows) = &self.components {
            return self.component_message(rows);
        }
        if let Some(weight) = &self.factored {
            if let Some(&leaves) = weight.axes[self.axis].get(weight.rounds[self.axis]) {
                return self.factored_message(leaves, weight.claim);
            }
        }
        if self.bounded_instance_jobs
            && self.axis == 0
            && self.rows.iter().any(|row| row.values.len() > 2048)
        {
            return self.dense_message_blocked();
        }
        let ranges = self.instance_plan(self.rows.len(), |i| self.rows[i].values.len());
        self.dense_message(ranges.as_deref())
    }
    /// The established equality-factor optimization, also valid for RS64's
    /// seven fixed tensor factors. The first message computes its actual
    /// linear moment rather than assuming the incoming claim is satisfied.
    fn factored_message(&self, [leaf0, leaf1]: [F128; 2], claim: Option<F128>) -> [F128; 4] {
        if leaf0 == F128::ZERO && leaf1 == F128::ZERO { return [F128::ZERO; 4]; }
        let mut h = if claim.is_none() || leaf1 == F128::ZERO {
            self.factored_moments::<true>(leaf1 != F128::ZERO)
        } else {
            self.factored_moments::<false>(true)
        };
        let slope = leaf0 + leaf1;
        if let Some(claim) = claim {
            if leaf1 != F128::ZERO {
                // leaf1 is normalized to one; no division in the hot path.
                h[1] = claim + slope * h[0] + h[2];
            }
        }
        [
            leaf0 * h[0],
            leaf0 * h[1] + slope * h[0],
            leaf0 * h[2] + slope * h[1],
            slope * h[2],
        ]
    }
    fn factored_moments<const LINEAR: bool>(&self, odd: bool) -> [F128; 3] {
        const BLOCK: usize = 2048;
        let weight = &self.weights[0];
        let jobs: Vec<_> = self.rows.iter().enumerate().flat_map(|(row, values)| {
            (0..values.values.len()).step_by(BLOCK).map(move |first| (row, first))
        }).collect();
        parallel::map_reduce(
            jobs.len(),
            || [F128::ZERO; 3],
            |job| {
                let (index, first) = jobs[job];
                let row = &self.rows[index];
                let scale = self.tail(weight, row.index);
                if scale == F128::ZERO { return [F128::ZERO; 3]; }
                let end = row.values.len().min(first + BLOCK);
                let mut out = [F128Unreduced::ZERO; 3];
                for position in (first..end).step_by(2) {
                    let coefficient = weight.axes[self.axis].get(position + usize::from(odd))
                        .copied().unwrap_or(F128::ZERO);
                    if coefficient == F128::ZERO { continue; }
                    let a = row.values[position];
                    let b = row.values.get(position + 1).copied().unwrap_or(EMPTY);
                    let c0 = if self.kappa == F128::ONE { a[2] } else { self.kappa * a[2] };
                    out[0] ^= coefficient.mul_unreduced(a[0] * a[1] + c0);
                    out[2] ^= coefficient.mul_unreduced((a[0] + b[0]) * (a[1] + b[1]));
                    if LINEAR {
                        let c1 = if self.kappa == F128::ONE { a[2] + b[2] }
                            else { self.kappa * (a[2] + b[2]) };
                        out[1] ^= coefficient.mul_unreduced(a[0] * b[1] + b[0] * a[1] + c1);
                    }
                }
                out.map(|value| scale * value.reduce())
            },
            |a, b| std::array::from_fn(|j| a[j] + b[j]),
        )
    }
    /// A round is the sum of its adjacent-pair contributions. Even segment
    /// boundaries retain those pairs and use the original instance weights.
    fn dense_message_blocked(&self) -> [F128; 4] {
        debug_assert_eq!(self.axis, 0);
        const BLOCK: usize = 2048;
        let jobs: Vec<_> = self.rows.iter().enumerate().flat_map(|(row, values)| {
            (0..values.values.len()).step_by(BLOCK).map(move |first| (row, first))
        }).collect();
        parallel::map_reduce_with_state(
            jobs.len(),
            Vec::new,
            || [F128::ZERO; 4],
            |buffer: &mut Vec<[F128; 4]>, out, i| {
                let (index, first) = jobs[i];
                let row = &self.rows[index];
                let live = (row.values.len() - first).min(BLOCK);
                buffer.resize(live.next_multiple_of(2), [F128::ZERO; 4]);
                for (offset, entry) in buffer.iter_mut().enumerate() {
                    *entry = [F128::ZERO; 4];
                    entry[1..].copy_from_slice(row.values.get(first + offset).unwrap_or(&EMPTY));
                }
                for weight in &self.weights {
                    let scale = self.tail(weight, row.index);
                    if scale == F128::ZERO { continue; }
                    let axis = weight.axes[0].get(first..).unwrap_or_default();
                    for (entry, &value) in buffer.iter_mut().zip(axis) {
                        entry[0] += scale * value;
                    }
                }
                let message = local_round_part(buffer, self.kappa);
                for j in 0..4 { out[j] += message[j]; }
            },
            |a, b| std::array::from_fn(|j| a[j] + b[j]),
        )
    }
    fn dense_message(&self, ranges: Option<&[Range<usize>]>) -> [F128; 4] {
        parallel::map_reduce_with_state(
            ranges.map_or(self.rows.len(), <[Range<usize>]>::len),
            Vec::new,
            || [F128::ZERO; 4],
            |buffer: &mut Vec<[F128; 4]>, out, i| {
                let range = ranges.map_or(i..i + 1, |ranges| ranges[i].clone());
                for row in &self.rows[range] {
                    let n = row.values.len().next_multiple_of(2);
                    buffer.resize(n, [F128::ZERO; 4]);
                    for (j, q) in buffer.iter_mut().enumerate() {
                        *q = [F128::ZERO; 4];
                        q[1..].copy_from_slice(row.values.get(j).unwrap_or(&EMPTY));
                    }
                    for w in &self.weights {
                        let v = self.tail(w, row.index);
                        if v == F128::ZERO {
                            continue;
                        }
                        for (q, &x) in buffer.iter_mut().zip(&w.axes[self.axis]) {
                            q[0] += v * x;
                        }
                    }
                    let msg = local_round_part(buffer, self.kappa);
                    for j in 0..4 {
                        out[j] += msg[j];
                    }
                }
            },
            |a, b| std::array::from_fn(|j| a[j] + b[j]),
        )
    }
    fn boolean_message(&self, rows: &BooleanRows) -> [F128; 4] {
        if self.axis == 0
            && self.kappa == F128::ONE
            && rows.challenges.is_empty()
            && rows.lookup.as_slice() == [F128::ZERO, F128::ONE]
        {
            return self.boolean_first_message(rows);
        }
        self.boolean_message_generic(rows)
    }
    /// The initial Boolean operands need only six bit-mask weight projections.
    /// Each weight retains its own row tail; no folded field operand uses this path.
    fn boolean_first_message(&self, rows: &BooleanRows) -> [F128; 4] {
        let _span = tracing::info_span!("Packed Boolean first message").entered();
        parallel::map_reduce(
            rows.rows.len(),
            || [F128::ZERO; 4],
            |index| {
                let row = &rows.rows[index];
                let mut message = [F128::ZERO; 4];
                for weight in &self.weights {
                    let tail = self.tail(weight, row.index);
                    if tail == F128::ZERO {
                        continue;
                    }
                    // For each of e_even, e_odd and d, project onto the even
                    // and odd coordinates of THIS weight's instance axis.
                    let mut projections = [[F128::ZERO; 2]; 3];
                    for word in 0..row.length.div_ceil(64) {
                        let start = 64 * word;
                        let live = (row.length - start).min(64);
                        let mask = if live == 64 { u64::MAX } else { (1u64 << live) - 1 };
                        let [a, b, c] = std::array::from_fn(|operand|
                            row.bits[operand].get(word).copied().unwrap_or(0) & mask);
                        let (a0, a1) = (compact_even_bits(a), compact_even_bits(a >> 1));
                        let (b0, b1) = (compact_even_bits(b), compact_even_bits(b >> 1));
                        let (c0, c1) = (compact_even_bits(c), compact_even_bits(c >> 1));
                        let planes = [(a0 & b0) ^ c0, (a1 & b1) ^ c1, (a0 ^ a1) & (b0 ^ b1)];
                        for (projection, plane) in projections.iter_mut().zip(planes) {
                            projection[0] += project_pair_mask(plane, &weight.axes[0], start, false);
                            // An odd missing SOURCE is zero; its actual beta
                            // weight is still needed by the off-cube polynomial.
                            projection[1] += project_pair_mask(plane, &weight.axes[0], start, true);
                        }
                    }
                    let [
                        [even_residual_even, even_residual_odd],
                        [odd_residual_even, odd_residual_odd],
                        [difference_even, difference_odd],
                    ] = projections;
                    let coefficients = [
                        even_residual_even,
                        even_residual_odd + odd_residual_even + difference_even,
                        even_residual_even + even_residual_odd + odd_residual_even
                            + odd_residual_odd + difference_odd,
                        difference_even + difference_odd,
                    ];
                    for (total, coefficient) in message.iter_mut().zip(coefficients) {
                        *total += tail * coefficient;
                    }
                }
                message
            },
            |left, right| std::array::from_fn(|channel| left[channel] + right[channel]),
        )
    }
    /// Retain the original field-valued path for later rounds and as an oracle.
    fn boolean_message_generic(&self, rows: &BooleanRows) -> [F128; 4] {
        let ranges = self.instance_plan(rows.rows.len(), |i| {
            rows.length(&rows.rows[i])
        });
        self.boolean_message_with_ranges(rows, ranges.as_deref())
    }
    fn boolean_message_with_ranges(
        &self,
        rows: &BooleanRows,
        ranges: Option<&[Range<usize>]>,
    ) -> [F128; 4] {
        parallel::map_reduce_with_state(
            ranges.map_or(rows.rows.len(), <[Range<usize>]>::len),
            Vec::new,
            || [F128::ZERO; 4],
            |buffer: &mut Vec<[F128; 4]>, out, index| {
                let range = ranges.map_or(index..index + 1, |ranges| ranges[index].clone());
                for row in &rows.rows[range] {
                    buffer.resize(rows.length(row).next_multiple_of(2), [F128::ZERO; 4]);
                    for (instance, value) in buffer.iter_mut().enumerate() {
                        *value = [F128::ZERO; 4];
                        value[1..].copy_from_slice(&rows.value(row, instance));
                    }
                    for weight in &self.weights {
                        let scale = self.tail(weight, row.index);
                        if scale == F128::ZERO {
                            continue;
                        }
                        for (value, &coordinate) in buffer.iter_mut().zip(&weight.axes[self.axis]) {
                            value[0] += scale * coordinate;
                        }
                    }
                    let message = local_round_part(buffer, self.kappa);
                    for channel in 0..4 {
                        out[channel] += message[channel];
                    }
                }
            },
            |left, right| std::array::from_fn(|channel| left[channel] + right[channel]),
        )
    }
    fn materialize_boolean(&mut self) {
        if let Some(rows) = self.boolean.take() {
            self.rows = tracing::info_span!("Packed Boolean materialization")
                .in_scope(|| rows.materialize());
        }
    }
    fn component_message(&self, rows: &[ComponentRow]) -> [F128; 4] {
        parallel::map_reduce_with_state(
            rows.len(),
            ComponentScratch::default,
            || [F128::ZERO; 4],
            |scratch, out, i| {
                let row = &rows[i];
                scratch.pairs.clear();
                scratch.table.clear();
                for &(index, value) in &row.values {
                    let pair = index >> 1;
                    if scratch.pairs.last() != Some(&pair) {
                        scratch.pairs.push(pair);
                        scratch.table.extend([[F128::ZERO; 4]; 2]);
                    }
                    let position = 2 * (scratch.pairs.len() - 1) + (index & 1);
                    scratch.table[position][1..].copy_from_slice(&value);
                }
                for w in &self.weights {
                    let scale = self.tail(w, row.index);
                    if scale == F128::ZERO {
                        continue;
                    }
                    for (&pair, table) in scratch
                        .pairs
                        .iter()
                        .zip(scratch.table.as_chunks_mut::<2>().0)
                    {
                        // The absent sibling's equality weight still matters
                        // off the Boolean cube, even though its ABC is zero.
                        for (side, entry) in table.iter_mut().enumerate() {
                            entry[0] += scale
                                * w.axes[self.axis]
                                    .get(2 * pair + side)
                                    .copied()
                                    .unwrap_or(F128::ZERO);
                        }
                    }
                }
                let message = local_round_part(&scratch.table, self.kappa);
                for j in 0..4 {
                    out[j] += message[j];
                }
            },
            |a, b| std::array::from_fn(|j| a[j] + b[j]),
        )
    }
    pub fn bind(&mut self, r: F128) {
        // Callers may bind without requesting a message. Obtain the exact
        // current polynomial once, including its nonzero actual claim.
        let polynomial = self.factored.as_ref().map(|_| self.message());
        if let Some(rows) = &mut self.boolean {
            debug_assert_eq!(self.axis, 0);
            rows.bind(r);
            if rows.challenges.len() == 3 {
                self.materialize_boolean();
            }
        } else if let Some(rows) = &mut self.components {
            parallel::chunks_mut(rows, 16, |_, rows| {
                for row in rows {
                    let mut read = 0;
                    let mut write = 0;
                    while read < row.values.len() {
                        let parent = row.values[read].0 >> 1;
                        let mut children = [EMPTY; 2];
                        while read < row.values.len() && row.values[read].0 >> 1 == parent {
                            let (index, value) = row.values[read];
                            children[index & 1] = value;
                            read += 1;
                        }
                        let [a, b] = children;
                        let value = std::array::from_fn(|j| a[j] + r * (a[j] + b[j]));
                        if value != EMPTY {
                            row.values[write] = (parent, value);
                            write += 1;
                        }
                    }
                    row.values.truncate(write);
                }
            });
        } else {
            let ranges = self.instance_plan(self.rows.len(), |i| self.rows[i].values.len());
            let bind_rows = |rows: &mut [Row]| {
                for row in rows {
                    let n = row.values.len().div_ceil(2);
                    for i in 0..n {
                        let a = row.values[2 * i];
                        let b = row.values.get(2 * i + 1).copied().unwrap_or(EMPTY);
                        row.values[i] = std::array::from_fn(|j| a[j] + r * (a[j] + b[j]));
                    }
                    row.values.truncate(n);
                }
            };
            if let Some(ranges) = ranges {
                ranges::for_each_mut(&mut self.rows, &ranges, bind_rows);
            } else {
                let grain = if self.bounded_instance_jobs
                    && self.axis == 0
                    && self.rows.iter().any(|row| row.values.len() > 256)
                {
                    1
                } else {
                    16
                };
                parallel::chunks_mut(&mut self.rows, grain, |_, rows| bind_rows(rows));
            }
        }
        for w in &mut self.weights {
            poly::fold(&mut w.axes[self.axis], r);
        }
        if let Some(weight) = &mut self.factored {
            weight.claim = polynomial.map(|p| primitives::multilinear::poly_eval(&p, r));
            weight.rounds[self.axis] += 1;
            weight.polynomial.take();
        }
    }
    pub fn next(&mut self) {
        if let Some(weight) = &mut self.factored { weight.polynomial.take(); }
        self.materialize_boolean();
        for w in &mut self.weights {
            w.scale *= w.axes[self.axis][0];
        }
        self.axis += 1;
        if self.axis == 4 {
            return;
        }
        if let Some(rows) = self.components.take() {
            self.rows = rows
                .into_iter()
                .map(|row| Row {
                    index: row.index,
                    values: vec![row.values.first().map_or(EMPTY, |entry| {
                        debug_assert_eq!(entry.0, 0);
                        entry.1
                    })],
                })
                .collect();
        }
        let b = self.widths[self.axis];
        if self.axis == 1 {
            self.component_axis(b);
            return;
        }
        let mut groups = BTreeMap::<usize, Vec<Abc>>::new();
        for row in self.rows.drain(..) {
            let j = row.index & ((1 << b) - 1);
            let values = groups.entry(row.index >> b).or_default();
            if values.len() <= j {
                values.resize(j + 1, EMPTY);
            }
            values[j] = row.values[0];
        }
        self.rows = groups
            .into_iter()
            .map(|(index, values)| Row { index, values })
            .collect();
    }
    fn component_axis(&mut self, width: usize) {
        let mask = (1 << width) - 1;
        let mut groups = BTreeMap::<usize, Vec<(usize, Abc)>>::new();
        for row in self.rows.drain(..) {
            groups
                .entry(row.index >> width)
                .or_default()
                .push((row.index & mask, row.values[0]));
        }
        let mut nonzero = 0;
        let mut dense = 0;
        for values in groups.values_mut() {
            values.sort_by_key(|entry| entry.0);
            // Match the dense assignment even if a caller supplies duplicate
            // coordinates: the last original entry is the one retained.
            values.dedup_by(|later, earlier| {
                if later.0 != earlier.0 {
                    return false;
                }
                earlier.1 = later.1;
                true
            });
            nonzero += values.iter().filter(|entry| entry.1 != EMPTY).count();
            dense += values.last().map_or(0, |entry| entry.0 + 1);
        }
        if nonzero * 2 >= dense {
            // Small or dense component sets avoid indexed-vector overhead.
            self.rows = groups
                .into_iter()
                .map(|(index, entries)| {
                    let mut values = vec![EMPTY; entries.last().map_or(0, |entry| entry.0 + 1)];
                    for (j, value) in entries {
                        values[j] = value;
                    }
                    Row { index, values }
                })
                .collect();
        } else {
            self.components = Some(
                groups
                    .into_iter()
                    .filter_map(|(index, mut values)| {
                        values.retain(|entry| entry.1 != EMPTY);
                        (!values.is_empty()).then_some(ComponentRow { index, values })
                    })
                    .collect(),
            );
        }
    }
    pub fn value(&self) -> Abc {
        if let Some(rows) = &self.boolean {
            return rows.rows.first().map_or(EMPTY, |row| rows.value(row, 0));
        }
        self.rows.first().map_or(EMPTY, |r| r.values[0])
    }
}

/// Bits 0,2,...,62 of one source word, in pair order. Portable SWAR, no ISA gate.
fn compact_even_bits(mut bits: u64) -> u32 {
    bits &= 0x5555_5555_5555_5555;
    bits = (bits | (bits >> 1)) & 0x3333_3333_3333_3333;
    bits = (bits | (bits >> 2)) & 0x0f0f_0f0f_0f0f_0f0f;
    bits = (bits | (bits >> 4)) & 0x00ff_00ff_00ff_00ff;
    bits = (bits | (bits >> 8)) & 0x0000_ffff_0000_ffff;
    ((bits | (bits >> 16)) & 0xffff_ffff) as u32
}

/// Sum arbitrary field weights at set pair bits; missing coordinates are zero.
fn project_pair_mask(mut mask: u32, weights: &[F128], word_start: usize, odd: bool) -> F128 {
    let mut result = F128::ZERO;
    while mask != 0 {
        let pair = mask.trailing_zeros() as usize;
        if let Some(&weight) = weights.get(word_start + 2 * pair + usize::from(odd)) {
            result += weight;
        }
        mask &= mask - 1;
    }
    result
}

pub(crate) fn local_round_part(tables: &[[F128; 4]], kappa: F128) -> [F128; 4] {
    let mut h = [F128::ZERO; 4];
    for pair in tables.as_chunks::<2>().0 {
        let [w, a, b, c] = std::array::from_fn(|k| (pair[0][k], pair[0][k] + pair[1][k]));
        let p = [
            a.0 * b.0 + kappa * c.0,
            a.0 * b.1 + a.1 * b.0 + kappa * c.1,
            a.1 * b.1,
        ];
        h[0] += w.0 * p[0];
        h[1] += w.0 * p[1] + w.1 * p[0];
        h[2] += w.0 * p[2] + w.1 * p[1];
        h[3] += w.1 * p[2];
    }
    h
}

#[cfg(test)]
mod boolean_tests {
    use super::*;

    fn weights(widths: [usize; 4]) -> Vec<Weight> {
        let mut seed = 19u64;
        [F128::ONE, F128::new(23, 31), F128::ZERO]
            .into_iter()
            .map(|scale| Weight {
                scale,
                axes: widths.map(|width| {
                    let point: Vec<_> = (0..width)
                        .map(|_| {
                            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                            F128::new(seed, seed.rotate_left(17))
                        })
                        .collect();
                    eq_table(&point)
                }),
            })
            .collect()
    }
    fn arbitrary_weights(widths: [usize; 4]) -> Vec<Weight> {
        let mut seed = 113u64;
        [F128::ONE, F128::new(127, 131), F128::ZERO]
            .into_iter()
            .enumerate()
            .map(|(weight, scale)| Weight {
                scale,
                axes: std::array::from_fn(|axis| (0..1usize << widths[axis])
                    .map(|coordinate| {
                        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                        if axis == 0 && (coordinate + weight) % 7 == 0 {
                            F128::ZERO
                        } else {
                            F128::new(seed, seed.rotate_left(23) ^ 0x9e37_79b9_7f4a_7c15)
                        }
                    }).collect()),
            }).collect()
    }
    fn inputs() -> Vec<BooleanRow> {
        let mut rows = Vec::new();
        for component in [0, 2, 6] {
            for (row, length) in [1usize, 2, 3, 5, 7, 8, 9, 17, 31, 32, 33, 63, 64, 65, 129]
                .into_iter()
                .enumerate()
            {
                rows.push(BooleanRow {
                    index: (row << 3) | component,
                    length,
                    bits: std::array::from_fn(|operand| {
                        if (row + operand) % 7 == 0 {
                            return vec![];
                        }
                        let mut words = vec![u64::MAX; length.div_ceil(64)];
                        for bit in 0..length {
                            let value =
                                (bit * 17 + row * 7 + component * 11 + operand * 5) % 13 < 6;
                            if !value {
                                words[bit / 64] &= !(1 << (bit % 64));
                            }
                        }
                        // Intentionally retain nonzero bits past the logical end.
                        words
                    }),
                });
            }
        }
        rows
    }
    fn dense(rows: &[BooleanRow]) -> Vec<Row> {
        rows.iter()
            .map(|row| Row {
                index: row.index,
                values: (0..row.length)
                    .map(|instance| {
                        std::array::from_fn(|operand| {
                            F128::from(F64(row.bits[operand]
                                .get(instance / 64)
                                .copied()
                                .unwrap_or(0)
                                >> (instance % 64)
                                & 1))
                        })
                    })
                    .collect(),
            })
            .collect()
    }
    #[test]
    fn delayed_boolean_coefficients_and_terminals_match_dense() {
        let widths = [8, 3, 4, 0];
        for (arbitrary, corner_challenges) in [(false, false), (false, true), (true, false), (true, true)] {
            let make_weights = |widths| if arbitrary { arbitrary_weights(widths) } else { weights(widths) };
            let rows = inputs();
            let successor: usize = rows.iter().map(|row| row.length.div_ceil(8)).sum();
            let mut reference = Cubic::new(widths, dense(&rows), make_weights(widths), F128::ONE);
            let mut packed = Cubic::from_boolean_rows(widths, rows, make_weights(widths));
            assert!(packed.rows.is_empty());
            let mut round = 0u64;
            for (axis, width) in widths.into_iter().enumerate() {
                for bound in 0..width {
                    assert_eq!(packed.message(), reference.message());
                    let challenge = if corner_challenges && round % 3 < 2 {
                        if round % 3 == 0 {
                            F128::ZERO
                        } else {
                            F128::ONE
                        }
                    } else {
                        F128::new(37 + 19 * round, 41 + 23 * round)
                    };
                    packed.bind(challenge);
                    reference.bind(challenge);
                    assert_eq!(packed.value(), reference.value());
                    if axis == 0 && bound == 2 {
                        assert!(packed.boolean.is_none());
                        assert_eq!(
                            packed
                                .rows
                                .iter()
                                .map(|row| row.values.len())
                                .sum::<usize>(),
                            successor
                        );
                        for (actual, expected) in packed.rows.iter().zip(&reference.rows) {
                            assert_eq!(actual.index, expected.index);
                            assert_eq!(actual.values, expected.values);
                        }
                    }
                    round += 1;
                }
                assert_eq!(packed.message(), reference.message());
                packed.next();
                reference.next();
            }
            assert_eq!(packed.value(), reference.value());
        }
    }
    #[test]
    fn first_boolean_message_matches_all_bit_pairs_with_arbitrary_weights() {
        let widths = [1, 1, 0, 0];
        for length in [1usize, 2] {
            for pattern in 0..64u64 {
                for weight_length in 0..=3 {
                    let rows = vec![BooleanRow {
                        index: pattern as usize & 1,
                        length,
                        bits: std::array::from_fn(|operand|
                            vec![(pattern >> (2 * operand) & 3) | (!0u64 << 2), u64::MAX]),
                    }];
                    let make_weights = || {
                        let mut result = arbitrary_weights(widths);
                        for weight in &mut result {
                            weight.axes[0].resize(weight_length, F128::new(137, 139));
                        }
                        result
                    };
                    let reference = Cubic::new(widths, dense(&rows), make_weights(), F128::ONE);
                    let packed = Cubic::from_boolean_rows(widths, rows, make_weights());
                    let boolean = packed.boolean.as_ref().unwrap();
                    let expected = reference.message();
                    assert_eq!(packed.boolean_message_generic(boolean), expected);
                    assert_eq!(packed.message(), expected, "length={length}, pattern={pattern}, weight length={weight_length}");
                }
            }
        }
    }
    #[test]
    fn first_boolean_message_masks_dirty_words_and_keeps_odd_weight() {
        let widths = [8, 1, 0, 0];
        for length in [0usize, 1, 2, 3, 31, 32, 33, 63, 64, 65, 66, 127, 128, 129] {
            for missing in 0..4 {
                let rows = vec![BooleanRow {
                    index: missing & 1,
                    length,
                    bits: std::array::from_fn(|operand| {
                        if missing == operand { return vec![]; }
                        let mut words: Vec<_> = (0..length.div_ceil(64) + 2)
                            .map(|word| if missing == 3 { u64::MAX } else {
                                0x96a5_3cc3_f00f_6996u64.rotate_left((11 * operand + 7 * word) as u32)
                            }).collect();
                        if missing == 2 && operand == 0 { words.truncate(1); }
                        words
                    }),
                }];
                let reference = Cubic::new(widths, dense(&rows), arbitrary_weights(widths), F128::ONE);
                let packed = Cubic::from_boolean_rows(widths, rows, arbitrary_weights(widths));
                assert_eq!(packed.message(), reference.message(), "length={length}, missing={missing}");
                assert_eq!(packed.message(), packed.boolean_message_generic(packed.boolean.as_ref().unwrap()));
            }
        }
        let alpha = F128::new(149, 151);
        let beta = F128::new(157, 163);
        let packed = Cubic::from_boolean_rows([1, 0, 0, 0],
            vec![BooleanRow { index: 0, length: 1, bits: [vec![u64::MAX], vec![u64::MAX], vec![u64::MAX]] }],
            vec![Weight { scale: F128::ONE, axes: [vec![alpha, beta], vec![F128::ONE], vec![F128::ONE], vec![F128::ONE]] }]);
        assert_eq!(packed.message(), [F128::ZERO, alpha, beta, alpha + beta]);
    }
    #[test]
    fn first_boolean_message_falls_back_outside_original_state() {
        let widths = [2, 2, 0, 0];
        for changed in 0..4 {
            let rows = vec![BooleanRow { index: 0, length: 3, bits: [vec![5], vec![3], vec![7]] }];
            let mut packed = Cubic::from_boolean_rows(widths, rows, arbitrary_weights(widths));
            match changed {
                0 => packed.kappa = F128::new(167, 173),
                1 => packed.boolean.as_mut().unwrap().lookup[1] = F128::new(179, 181),
                2 => packed.bind(F128::new(191, 193)),
                _ => packed.axis = 1,
            }
            assert_eq!(packed.message(), packed.boolean_message_generic(packed.boolean.as_ref().unwrap()));
        }
    }
    #[test]
    fn delayed_boolean_short_axes_and_empty_rows_match_dense() {
        for bits in 0..=2 {
            let widths = [bits, 0, 0, 0];
            for empty in [false, true] {
                let rows = if empty {
                    vec![]
                } else {
                    vec![BooleanRow {
                        index: 0,
                        length: 1,
                        bits: [vec![1], vec![0], vec![1]],
                    }]
                };
                let mut reference = Cubic::new(widths, dense(&rows), weights(widths), F128::ONE);
                let mut packed = Cubic::from_boolean_rows(widths, rows, weights(widths));
                for _ in 0..bits {
                    assert_eq!(packed.message(), reference.message());
                    let challenge = F128::new(51, 73);
                    packed.bind(challenge);
                    reference.bind(challenge);
                }
                packed.next();
                reference.next();
                assert_eq!(packed.value(), reference.value());
                assert!(packed.boolean.is_none());
            }
        }
    }
}
