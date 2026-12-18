//! Ordinary equality pieces against one shared witness. The first response
//! reads K words; subsequent responses reuse the existing factored reducer.
use crate::verifier::prover::tiles::{
    Piece,
    product::{message, word_product},
};
use primitives::{
    field::{F64, F128, F128Unreduced},
    multilinear::eq_table_serial,
    transcript::ProverState,
};
use std::collections::HashMap;

pub(super) struct WordSegment<'a> {
    pub start: usize,
    pub words: &'a [u64],
}
pub(super) struct WordView<'a> {
    pub live: usize,
    pub segments: Vec<WordSegment<'a>>,
}
impl<'a> WordView<'a> {
    fn contiguous(words: &'a [u64]) -> Self {
        Self {
            live: words.len(),
            segments: vec![WordSegment { start: 0, words }],
        }
    }
    pub(super) fn get(&self, index: usize) -> u64 {
        if index >= self.live {
            return 0;
        }
        let end = self
            .segments
            .partition_point(|segment| segment.start <= index);
        if end == 0 {
            return 0;
        }
        let segment = &self.segments[end - 1];
        segment
            .words
            .get(index - segment.start)
            .copied()
            .unwrap_or(0)
    }
    fn range(&self, start: usize, length: usize) -> &'a [u64] {
        if length == 0 {
            return &[];
        }
        let end = self
            .segments
            .partition_point(|segment| segment.start <= start);
        assert!(end > 0, "public word segment missing");
        let segment = &self.segments[end - 1];
        &segment.words[start - segment.start..start - segment.start + length]
    }
}

fn first_message(pieces: &[Piece], words: &WordView<'_>) -> [F128; 3] {
    let mut indices = HashMap::new();
    let mut tables = Vec::new();
    let mut rows = Vec::new();
    let mut singletons = [F128::ZERO; 2];
    for pc in pieces {
        if pc.scale == F128::ZERO || pc.base / 2 >= words.live.div_ceil(2) {
            continue;
        }
        if pc.point.is_empty() {
            let even = pc.base & !1;
            let a = words.get(even);
            let b = words.get(even + 1);
            if pc.base == even {
                singletons[0] += pc.scale.mul_base(F64(a));
            }
            singletons[1] += pc.scale.mul_base(F64(a ^ b));
            continue;
        }
        let (low, high) = pc.point.split_at(pc.point.len().min(10));
        let table = *indices.entry(low).or_insert_with(|| {
            tables.push(eq_table_serial(low));
            tables.len() - 1
        });
        let size = 1usize << low.len();
        let live = (1usize << pc.point.len()).min(words.live - pc.base);
        let highs = crate::kernels::packed::eq_prefix(high, live.div_ceil(size));
        for (values, weight) in words.range(pc.base, live).chunks(size).zip(highs) {
            rows.push((values, table, pc.scale * weight));
        }
    }
    let message = |index: usize| {
        let (values, table, scale) = rows[index];
        let weights = &tables[table];
        let (mut zero, mut infinity) = (F128Unreduced::ZERO, F128Unreduced::ZERO);
        for i in 0..values.len().div_ceil(2) {
            let a = values[2 * i];
            let b = values.get(2 * i + 1).copied().unwrap_or(0);
            zero ^= weights[2 * i].mul_base_unreduced(F64(a));
            infinity ^= (weights[2 * i] + weights[2 * i + 1]).mul_base_unreduced(F64(a ^ b));
        }
        [scale * zero.reduce(), scale * infinity.reduce()]
    };
    let add = |a: [F128; 2], b: [F128; 2]| [a[0] + b[0], a[1] + b[1]];
    let result = if words.live < 4096 {
        (0..rows.len()).map(message).fold(singletons, add)
    } else {
        add(
            singletons,
            parallel::map_reduce(rows.len(), || [F128::ZERO; 2], message, add),
        )
    };
    [result[0], F128::ZERO, result[1]]
}

pub(super) fn packed_message(pieces: &[Piece], words: &[u64]) -> [F128; 3] {
    first_message(pieces, &WordView::contiguous(words))
}

/// Same adjacent-pair polynomials as a dense coefficient/product reduction.
/// Fixed selectors always see the same globally folded word witness.
pub(super) fn prove(
    ps: &mut ProverState,
    bits: usize,
    mut pieces: Vec<Piece>,
    words: Vec<u64>,
) -> (Vec<F128>, F128) {
    if bits == 0 {
        return (vec![], F128::from(F64(words.first().copied().unwrap_or(0))));
    }
    ps.add_round_poly(
        &first_message(&pieces, &WordView::contiguous(&words)),
        false,
    );
    let r = ps.sample();
    // Reserve the public zero sibling in the initial allocation. Appending
    // one field element later could otherwise double an odd prefix's capacity.
    let live = words.len().div_ceil(2);
    let values = parallel::map_collect(live.next_multiple_of(2), |i| {
        if i >= live {
            return F128::ZERO;
        }
        let a = words[2 * i];
        let b = words.get(2 * i + 1).copied().unwrap_or(0);
        F128::from(F64(a)) + r.mul_base(F64(a ^ b))
    });
    drop(words);
    for pc in &mut pieces {
        let q = pc.point.first().copied().unwrap_or_else(|| {
            if pc.base & 1 == 0 {
                F128::ZERO
            } else {
                F128::ONE
            }
        });
        pc.scale *= F128::ONE + r + q;
        pc.base >>= 1;
        if !pc.point.is_empty() {
            pc.point.remove(0);
        }
    }
    let (mut point, value) = word_product(ps, bits - 1, pieces, values);
    point.insert(0, r);
    (point, value)
}

pub(super) struct PackedRow<'a> {
    pub pieces: Vec<Piece>,
    pub words: WordView<'a>,
}
pub(super) struct FieldRow {
    pieces: Vec<Piece>,
    values: Vec<F128>,
    scratch: Vec<F128>,
    live: usize,
    round: usize,
}
impl FieldRow {
    fn response(&self) -> [F128; 3] {
        message(
            &self.pieces,
            self.round,
            &self.values[..self.live.next_multiple_of(2)],
        )
    }
    fn bind(&mut self, r: F128) {
        for pc in &mut self.pieces {
            let q = pc.point.get(self.round).copied().unwrap_or_else(|| {
                if pc.base >> self.round & 1 == 0 {
                    F128::ZERO
                } else {
                    F128::ONE
                }
            });
            pc.scale *= F128::ONE + r + q;
        }
        let next = self.live.div_ceil(2);
        self.scratch.resize(next.next_multiple_of(2), F128::ZERO);
        let values = &self.values[..self.live.next_multiple_of(2)];
        if next < 2048 {
            crate::kernels::sumcheck::fold_adjacent(&mut self.scratch[..next], values, r);
        } else {
            parallel::chunks_mut(&mut self.scratch[..next], 2048, |i, out| {
                crate::kernels::sumcheck::fold_adjacent(
                    out,
                    &values[4096 * i..][..2 * out.len()],
                    r,
                )
            });
        }
        std::mem::swap(&mut self.values, &mut self.scratch);
        self.live = next;
        if self.values.len() > next {
            self.values[next] = F128::ZERO;
        }
        self.round += 1;
    }
    pub fn terminal(&self) -> (F128, F128) {
        (
            self.pieces.iter().map(|p| p.scale).sum(),
            self.values.first().copied().unwrap_or(F128::ZERO),
        )
    }
    pub fn capacity_bytes(&self) -> usize {
        self.values.capacity() * 16
            + self.scratch.capacity() * 16
            + self.pieces.capacity() * std::mem::size_of::<Piece>()
            + self
                .pieces
                .iter()
                .map(|p| p.point.capacity() * 16)
                .sum::<usize>()
    }
    pub fn field_bound_bytes(&self) -> usize {
        (self.values.capacity() + self.live.div_ceil(2).next_multiple_of(2)) * 16
    }
}
/// Fix one common challenge for all rows, then return owned states so the
/// caller can release the original dense K tables immediately.
pub(super) fn begin_rows(
    rows: Vec<PackedRow<'_>>,
    bits: usize,
    ps: &mut ProverState,
) -> (Vec<FieldRow>, Vec<F128>) {
    if bits == 0 {
        return (
            rows.into_iter()
                .map(|row| FieldRow {
                    pieces: row.pieces,
                    values: if row.words.live == 0 {
                        vec![]
                    } else {
                        vec![F128::from(F64(row.words.get(0)))]
                    },
                    scratch: vec![],
                    live: usize::from(row.words.live != 0),
                    round: 0,
                })
                .collect(),
            vec![],
        );
    }
    let mut polynomial = [F128::ZERO; 3];
    for row in &rows {
        let p = first_message(&row.pieces, &row.words);
        for i in 0..3 {
            polynomial[i] += p[i];
        }
    }
    ps.add_round_poly(&polynomial, false);
    let r = ps.sample();
    let states = rows
        .into_iter()
        .map(|mut row| {
            for pc in &mut row.pieces {
                let q = pc.point.first().copied().unwrap_or_else(|| {
                    if pc.base & 1 == 0 {
                        F128::ZERO
                    } else {
                        F128::ONE
                    }
                });
                pc.scale *= F128::ONE + r + q;
            }
            let live = row.words.live.div_ceil(2);
            let values = parallel::map_collect(live.next_multiple_of(2), |i| {
                if i >= live {
                    return F128::ZERO;
                }
                let a = row.words.get(2 * i);
                let b = row.words.get(2 * i + 1);
                F128::from(F64(a)) + r.mul_base(F64(a ^ b))
            });
            FieldRow {
                pieces: row.pieces,
                values,
                scratch: vec![],
                live,
                round: 1,
            }
        })
        .collect();
    (states, vec![r])
}
pub(super) fn continue_rows(
    states: &mut [FieldRow],
    bits: usize,
    ps: &mut ProverState,
) -> Vec<F128> {
    let mut point = Vec::with_capacity(bits);
    for _ in 0..bits {
        let mut polynomial = [F128::ZERO; 3];
        for row in states.iter() {
            let p = row.response();
            for i in 0..3 {
                polynomial[i] += p[i];
            }
        }
        ps.add_round_poly(&polynomial, false);
        let r = ps.sample();
        point.push(r);
        for row in states.iter_mut() {
            row.bind(r);
        }
    }
    point
}
