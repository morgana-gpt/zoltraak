//! Ordinary equality pieces against one shared witness. The first response
//! reads K words; subsequent responses reuse the existing factored reducer.
use crate::verifier::prover::tiles::{Piece, product::word_product};
use primitives::{
    field::{F64, F128, F128Unreduced},
    multilinear::eq_table_serial,
    transcript::ProverState,
};
use std::collections::HashMap;

fn first_message(pieces: &[Piece], words: &[u64]) -> [F128; 3] {
    let mut indices = HashMap::new();
    let mut tables = Vec::new();
    let mut rows = Vec::new();
    let mut singletons = [F128::ZERO; 2];
    for pc in pieces {
        if pc.scale == F128::ZERO || pc.base / 2 >= words.len().div_ceil(2) {
            continue;
        }
        if pc.point.is_empty() {
            let even = pc.base & !1;
            let a = words.get(even).copied().unwrap_or(0);
            let b = words.get(even + 1).copied().unwrap_or(0);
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
        let live = (1usize << pc.point.len()).min(words.len() - pc.base);
        let highs = crate::kernels::packed::eq_prefix(high, live.div_ceil(size));
        for (values, weight) in words[pc.base..pc.base + live].chunks(size).zip(highs) {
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
    let result = if words.len() < 4096 {
        (0..rows.len()).map(message).fold(singletons, add)
    } else {
        add(
            singletons,
            parallel::map_reduce(rows.len(), || [F128::ZERO; 2], message, add),
        )
    };
    [result[0], F128::ZERO, result[1]]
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
    ps.add_round_poly(&first_message(&pieces, &words), false);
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
