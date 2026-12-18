//! Independent public-matrix polynomial oracle, including inactive huge widths.
pub use rcs::{E, Error, ErrorPath, Result};
#[path = "../../src/word_chiplets/weight_table.rs"]
pub(crate) mod weight_table;
mod word_chiplets {
    pub(crate) use crate::weight_table;
    pub use rcs::word_chiplets::{matrix, tiling};
}
#[path = "../../src/word_chiplets/staged_matrix.rs"]
mod staged_matrix;
use rcs::word_chiplets::{
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    tiling::ComponentImages,
};
use staged_matrix::ImageWeights;
use std::collections::BTreeSet;

fn eq(point: &[E], index: usize) -> E {
    point.iter().enumerate().fold(E::ONE, |value, (bit, &r)| {
        value * if index >> bit & 1 == 0 { E::ONE + r } else { r }
    })
}
fn point(bits: usize, seed: u64) -> Vec<E> {
    (0..bits)
        .map(|i| {
            E::new(
                (seed + i as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15),
                (seed + 13 * i as u64 + 7).wrapping_mul(0xd1b54a32d192ed03),
            )
        })
        .collect()
}
fn fold(mut table: Vec<E>, point: &[E]) -> E {
    assert_eq!(table.len(), 1 << point.len());
    for &r in point {
        for i in 0..table.len() / 2 {
            table[i] = table[2 * i] + r * (table[2 * i] + table[2 * i + 1]);
        }
        table.truncate(table.len() / 2);
    }
    table[0]
}
fn literal_matrix(
    components: &[ComponentImages],
    used: &[BTreeSet<usize>],
    row: &[E],
    out: &[E],
    column: &[E],
    input: &[E],
) -> E {
    let mut value = E::ZERO;
    for (c, rows) in used.iter().enumerate() {
        for &r in rows {
            for term in &components[c].matrix.rows[r].terms {
                value += eq(out, c)
                    * eq(input, c)
                    * eq(row, r)
                    * eq(column, term.column as usize)
                    * E::new(term.coefficient, 0);
            }
        }
    }
    value
}
fn literal_affine(
    components: &[ComponentImages],
    used: &[BTreeSet<usize>],
    counts: &[usize],
    visit: &[E],
    row: &[E],
    out: &[E],
) -> E {
    let mut value = E::ZERO;
    for (c, rows) in used.iter().enumerate() {
        for &r in rows {
            for v in 0..counts[c] {
                value += eq(visit, v)
                    * eq(out, c)
                    * eq(row, r)
                    * E::new(components[c].matrix.rows[r].constant, 0);
            }
        }
    }
    value
}
fn dense_matrix(
    components: &[ComponentImages],
    used: &[BTreeSet<usize>],
    row: &[E],
    out: &[E],
    column: &[E],
    input: &[E],
) -> E {
    let point = [row, out, column, input].concat();
    assert!(point.len() <= 16);
    let mut table = vec![E::ZERO; 1 << point.len()];
    for (c, rows) in used.iter().enumerate() {
        for &r in rows {
            for term in &components[c].matrix.rows[r].terms {
                let address = r
                    | (c << row.len())
                    | ((term.column as usize) << (row.len() + out.len()))
                    | (c << (row.len() + out.len() + column.len()));
                table[address] += E::new(term.coefficient, 0);
            }
        }
    }
    fold(table, &point)
}
fn dense_affine(
    components: &[ComponentImages],
    used: &[BTreeSet<usize>],
    counts: &[usize],
    visit: &[E],
    row: &[E],
    out: &[E],
) -> E {
    let point = [visit, row, out].concat();
    let mut table = vec![E::ZERO; 1 << point.len()];
    for (c, rows) in used.iter().enumerate() {
        for &r in rows {
            for v in 0..counts[c] {
                table[v | (r << visit.len()) | (c << (visit.len() + row.len()))] +=
                    E::new(components[c].matrix.rows[r].constant, 0);
            }
        }
    }
    fold(table, &point)
}
fn components(high: bool) -> (Vec<ComponentImages>, Vec<BTreeSet<usize>>, Vec<usize>) {
    let used: Vec<BTreeSet<usize>> = vec![
        [0, 2, 4].into_iter().collect(),
        [1, 3].into_iter().collect(),
        [0, 4].into_iter().collect(),
    ];
    let components = (0..3)
        .map(|c| ComponentImages {
            matrix: ComponentMatrix {
                witness_words: if high && c == 1 { u32::MAX } else { 13 },
                rows: (0..5)
                    .map(|r| {
                        AffineWord::new(
                            (17 * c + r + 1) as u64,
                            [
                                WordTerm {
                                    column: if high && c == 1 {
                                        u32::MAX - 2
                                    } else {
                                        ((3 * c + r) % 13) as u32
                                    },
                                    coefficient: ((c + r + 1) as u64) << 57,
                                },
                                WordTerm {
                                    column: if high && c == 1 {
                                        1 << 31
                                    } else {
                                        ((r + 7) % 13) as u32
                                    },
                                    coefficient: 0x123456789abcdef0,
                                },
                            ],
                        )
                    })
                    .collect(),
            },
            invocations: vec![],
        })
        .collect();
    (components, used, vec![3, 0, 5])
}
fn main() -> Result<()> {
    let mut checked = 0;
    for high in [false, true] {
        let (components, used, counts) = components(high);
        for seed in 0..48u64 {
            let extra = usize::from(seed % 7 == 0);
            let visit = point(3, seed + 1);
            let row = point(3 + extra, seed + 31);
            let out = point(2 + extra, seed + 61);
            let input = point(2 + extra, seed + 91);
            let column = point(if high { 32 } else { 4 }, seed + 121);
            let mut cached = ImageWeights::new(&row, &out, components.len());
            let live = counts
                .iter()
                .enumerate()
                .filter(|(_, n)| **n != 0)
                .map(|(c, &n)| (c, (0..n).map(|v| eq(&visit, v)).sum()));
            let affine = cached.affine_at(&components, &used, live);
            assert_eq!(
                affine,
                literal_affine(&components, &used, &counts, &visit, &row, &out)
            );
            let matrix = cached.matrix_at(&components, &used, &column, &input);
            assert_eq!(
                matrix,
                literal_matrix(&components, &used, &row, &out, &column, &input)
            );
            if !high {
                assert_eq!(
                    matrix,
                    dense_matrix(&components, &used, &row, &out, &column, &input)
                );
                assert_eq!(
                    affine,
                    dense_affine(&components, &used, &counts, &visit, &row, &out)
                );
            }
            // A second source point must not reuse stale column weights.
            let other = point(column.len(), seed + 313);
            assert_eq!(
                cached.matrix_at(&components, &used, &other, &input),
                literal_matrix(&components, &used, &row, &out, &other, &input)
            );
            checked += 1;
        }
    }
    let (components, used, counts) = components(false);
    for address in 0..16usize {
        let boolean = |width: usize, shift: usize| {
            (0..width)
                .map(|bit| {
                    if address >> (bit + shift) & 1 == 0 {
                        E::ZERO
                    } else {
                        E::ONE
                    }
                })
                .collect::<Vec<_>>()
        };
        let visit = boolean(3, 0);
        let row = boolean(3, 1);
        let out = boolean(2, 0);
        let input = boolean(2, 2);
        let column = boolean(4, 0);
        let mut cached = ImageWeights::new(&row, &out, components.len());
        let live = counts
            .iter()
            .enumerate()
            .filter(|(_, n)| **n != 0)
            .map(|(c, &n)| (c, (0..n).map(|v| eq(&visit, v)).sum()));
        assert_eq!(
            cached.affine_at(&components, &used, live),
            dense_affine(&components, &used, &counts, &visit, &row, &out)
        );
        assert_eq!(
            cached.matrix_at(&components, &used, &column, &input),
            dense_matrix(&components, &used, &row, &out, &column, &input)
        );
    }
    // One zero-visit component has a nonzero off-cube matrix value, while
    // its affine prefix is exactly zero. Count-based matrix pruning fails.
    let components = vec![ComponentImages {
        matrix: ComponentMatrix {
            witness_words: u32::MAX,
            rows: vec![AffineWord::new(
                7,
                [WordTerm {
                    column: u32::MAX - 2,
                    coefficient: 9,
                }],
            )],
        },
        invocations: vec![],
    }];
    let used = vec![[0].into_iter().collect()];
    let column = point(32, 719);
    let mut cached = ImageWeights::new(&[], &[], 1);
    assert_eq!(
        cached.affine_at(&components, &used, std::iter::empty()),
        E::ZERO
    );
    let expected = literal_matrix(&components, &used, &[], &[], &column, &[]);
    assert_ne!(expected, E::ZERO);
    assert_eq!(cached.matrix_at(&components, &used, &column, &[]), expected);
    // Empty matrix rows and a zero-dimensional one-cell source.
    let components = vec![ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 0,
            rows: vec![AffineWord::new(3, [])],
        },
        invocations: vec![],
    }];
    let mut cached = ImageWeights::new(&[], &[], 1);
    assert_eq!(
        cached.affine_at(&components, &used, [(0, E::ONE)].into_iter()),
        E::new(3, 0)
    );
    assert_eq!(cached.matrix_at(&components, &used, &[], &[]), E::ZERO);
    println!(
        "{}",
        serde_json::json!({"sparse_non_power_of_two_queries":checked,"independent_dense_crosschecks":48,
            "boolean_boundary_queries":16,"high_column_bits":32,"zero_visit_off_cube_matrix_preserved":true,"stale_column_cache_rejected":true,
        "zero_dimensional_and_constant_only":true,"prover_native":cfg!(feature="prover"),"oracle_field":"independent portable E"})
    );
    Ok(())
}
