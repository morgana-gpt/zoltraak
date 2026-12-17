//! A common quadratic layer over ragged rows. Only materialize the next
//! axis after the previous one has collapsed, so different component widths
//! and call counts do not multiply one another.
use super::*;
use std::collections::BTreeMap;
pub(super) type Abc = [F128; 3];
const EMPTY: Abc = [F128::ZERO; 3];
pub(super) struct Row {
    pub index: usize,
    pub values: Vec<Abc>,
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
pub(super) struct Cubic {
    widths: [usize; 4],
    axis: usize,
    pub rows: Vec<Row>,
    components: Option<Vec<ComponentRow>>,
    weights: Vec<Weight>,
    kappa: F128,
}
impl Cubic {
    pub fn new(widths: [usize; 4], rows: Vec<Row>, weights: Vec<Weight>, kappa: F128) -> Self {
        Self {
            widths,
            axis: 0,
            rows,
            components: None,
            weights,
            kappa,
        }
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
    pub fn message(&self) -> [F128; 4] {
        let _span = match self.axis {
            0 => tracing::info_span!("Cubic instance message"),
            1 => tracing::info_span!("Cubic component message"),
            2 => tracing::info_span!("Cubic row message"),
            _ => tracing::info_span!("Cubic low-instance message"),
        }
        .entered();
        if let Some(rows) = &self.components {
            return self.component_message(rows);
        }
        parallel::map_reduce_with_state(
            self.rows.len(),
            Vec::new,
            || [F128::ZERO; 4],
            |buffer: &mut Vec<[F128; 4]>, out, i| {
                let row = &self.rows[i];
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
            },
            |a, b| std::array::from_fn(|j| a[j] + b[j]),
        )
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
        let _span = match self.axis {
            0 => tracing::info_span!("Cubic instance bind"),
            1 => tracing::info_span!("Cubic component bind"),
            2 => tracing::info_span!("Cubic row bind"),
            _ => tracing::info_span!("Cubic low-instance bind"),
        }
        .entered();
        if let Some(rows) = &mut self.components {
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
            parallel::chunks_mut(&mut self.rows, 16, |_, rows| {
                for row in rows {
                    let n = row.values.len().div_ceil(2);
                    for i in 0..n {
                        let a = row.values[2 * i];
                        let b = row.values.get(2 * i + 1).copied().unwrap_or(EMPTY);
                        row.values[i] = std::array::from_fn(|j| a[j] + r * (a[j] + b[j]));
                    }
                    row.values.truncate(n);
                }
            });
        }
        for w in &mut self.weights {
            poly::fold(&mut w.axes[self.axis], r);
        }
    }
    pub fn next(&mut self) {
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
        let _span = tracing::info_span!("Cubic component regroup").entered();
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
        self.rows.first().map_or(EMPTY, |r| r.values[0])
    }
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
