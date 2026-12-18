//! Dense Boolean-cube oracle versus exact routed MLE and sparse full rounds.
pub use rcs::{E, Error, ErrorPath, ErrorType, Result};
#[path = "../../src/word_chiplets/fused_coefficients.rs"]
mod fused_coefficients;
#[path = "../../src/word_chiplets/fused_prefix.rs"]
mod fused_prefix;
#[path = "../../src/kernels/sumcheck.rs"]
pub(crate) mod sumcheck;
#[path = "../../src/word_chiplets/weight_table.rs"]
mod weight_table;
mod kernels {
    pub(crate) use crate::sumcheck;
}
use fused_coefficients::{Dimensions, LocalFunctional, RoutePiece, RoutedCoefficients, RowShape};
use fused_prefix::{PrefixRow, SparseQuadratic};
use primitives::{field::F128, multilinear::poly_eval};
use serde_json::json;
fn value(seed: u64) -> F128 {
    F128::new(
        seed.wrapping_mul(0x9e3779b97f4a7c15),
        seed.wrapping_mul(0xd1b54a32d192ed03),
    )
}
fn scalar(v: F128) -> E {
    E::new(v.c0, v.c1)
}
fn native(v: E) -> F128 {
    F128::new(v.c0, v.c1)
}
fn eq(point: &[F128], address: usize) -> F128 {
    point.iter().enumerate().fold(F128::ONE, |out, (bit, &r)| {
        out * if address >> bit & 1 == 0 {
            F128::ONE + r
        } else {
            r
        }
    })
}
fn dense_mle(table: &[F128], point: &[F128]) -> F128 {
    table
        .iter()
        .enumerate()
        .map(|(i, &v)| eq(point, i) * v)
        .sum()
}
fn dense_round(a: &[F128], b: &[F128]) -> [F128; 3] {
    let mut p = [F128::ZERO; 3];
    for i in 0..a.len() / 2 {
        let (a0, a1, b0, b1) = (a[2 * i], a[2 * i + 1], b[2 * i], b[2 * i + 1]);
        p[0] += a0 * b0;
        p[1] += a0 * (b0 + b1) + (a0 + a1) * b0;
        p[2] += (a0 + a1) * (b0 + b1);
    }
    p
}
fn dense_bind(table: &mut Vec<F128>, challenge: F128) {
    for i in 0..table.len() / 2 {
        table[i] = table[2 * i] + challenge * (table[2 * i] + table[2 * i + 1]);
    }
    table.truncate(table.len() / 2);
}
fn direct_weight(function: &LocalFunctional, address: usize) -> F128 {
    let point: Vec<_> = function.point.iter().copied().map(native).collect();
    let mut power = eq(&point, address);
    let mut sum = F128::ZERO;
    for &coefficient in &function.coefficients {
        sum += native(coefficient) * power;
        power = power * power;
    }
    native(function.scale) * sum
}
fn check(seed: u64, variant: usize) -> (usize, usize, usize) {
    let dimensions = Dimensions {
        visit_bits: if variant % 5 == 0 { 0 } else { 4 },
        row_bits: if variant == 0 { 0 } else { 2 },
        component_bits: if variant == 0 { 0 } else { 2 },
    };
    let mut rows = if variant == 0 {
        vec![RowShape {
            component: 0,
            row: 0,
            live_visits: 1,
        }]
    } else if dimensions.visit_bits == 0 {
        vec![
            RowShape {
                component: 0,
                row: 0,
                live_visits: 1,
            },
            RowShape {
                component: 2,
                row: 3,
                live_visits: 0,
            },
        ]
    } else {
        vec![
            RowShape {
                component: 0,
                row: 0,
                live_visits: 0,
            },
            RowShape {
                component: 0,
                row: 2,
                live_visits: 3,
            },
            RowShape {
                component: 1,
                row: 1,
                live_visits: 5,
            },
            RowShape {
                component: 3,
                row: 0,
                live_visits: 9,
            },
            RowShape {
                component: 3,
                row: 3,
                live_visits: 1,
            },
        ]
    };
    if variant == 1 {
        for row in &mut rows {
            row.live_visits = 0;
        }
    }
    let mut functions: Vec<LocalFunctional> = vec![];
    for role in 0..3 {
        let mut point: Vec<_> = (0..dimensions.visit_bits as usize + 3)
            .map(|bit| scalar(value(seed + 17 * role as u64 + bit as u64 + 1)))
            .collect();
        if variant % 3 == 0 && role == 1 {
            for bit in 0..dimensions.visit_bits as usize {
                point[bit] = functions[0].point[bit];
            }
        }
        let scale = if variant % 7 == 0 && role == 1 {
            E::ZERO
        } else {
            scalar(value(seed + 107 + role as u64))
        };
        if role == 0 {
            functions.push(LocalFunctional::ordinary(point, scale));
        } else {
            let mut coefficients = [E::ZERO; 64];
            for i in [0usize, 1, 7, 63] {
                coefficients[i] = scalar(value(seed + 211 + 13 * role as u64 + i as u64));
            }
            if variant % 4 == 0 && role == 2 {
                for (i, c) in coefficients.iter_mut().enumerate() {
                    *c = scalar(value(seed + 701 + i as u64));
                }
            }
            functions.push(LocalFunctional {
                point,
                scale,
                coefficients,
            });
        }
    }
    if variant == 19 {
        for function in &mut functions {
            function.scale = E::ZERO;
        }
    }
    if variant == 18 {
        for function in &mut functions[1..] {
            function.coefficients = [E::ZERO; 64];
        }
    }
    if variant == 17 {
        functions[0].scale = E::ZERO;
    }
    if variant % 3 == 0 {
        let last = functions[1].point.len() - 1;
        functions[1].point[last] = E::ONE;
    }
    let mut pieces = vec![];
    for (row_index, row) in rows.iter().enumerate() {
        for role in 0..3 {
            for block in rcs::word_chiplets::primary::intervals(row.live_visits) {
                pieces.push(RoutePiece {
                    functional: role,
                    component: row.component,
                    row: row.row,
                    local_visit_start: block.start,
                    dense_start: u64::from(block.start)
                        + (row_index as u64 % 2) * (1u64 << dimensions.visit_bits),
                    visit_log: block.log_size,
                });
            }
        }
    }
    let oracle = RoutedCoefficients::new(dimensions, rows, functions, pieces).unwrap();
    let bits = dimensions.coordinates();
    let size = 1usize << bits;
    let visit_mask = (1usize << dimensions.visit_bits) - 1;
    let row_mask = (1usize << dimensions.row_bits) - 1;
    let mut dense_q = vec![F128::ZERO; size];
    let mut dense_y = vec![F128::ZERO; size];
    let mut dense_linear = vec![F128::ZERO; size];
    let mut dense_constant = vec![F128::ZERO; size];
    let mut values = vec![];
    let mut constants = vec![];
    for (index, row) in oracle.rows().iter().enumerate() {
        let constant = value(seed + 1009 + index as u64);
        constants.push(constant);
        let mut data = Vec::with_capacity((row.live_visits as usize).next_multiple_of(2));
        for visit in 0..row.live_visits as usize {
            let linear = value(seed + 2003 + visit as u64 + 53 * index as u64)
                * value(seed + 3007 + visit as u64)
                + value(seed + 4001 + visit as u64 + 19 * index as u64) * value(seed + 5003);
            let address = visit
                + ((row.row as usize + ((row.component as usize) << dimensions.row_bits))
                    << dimensions.visit_bits);
            dense_y[address] = linear + constant;
            dense_linear[address] = linear;
            dense_constant[address] = constant;
            data.push(linear + constant);
        }
        values.push(data);
    }
    // Independent Boolean-table enumeration from routed address membership.
    for (address, out) in dense_q.iter_mut().enumerate() {
        let visit = address & visit_mask;
        let row = (address >> dimensions.visit_bits) & row_mask;
        let component = address >> (dimensions.visit_bits + dimensions.row_bits);
        for piece in oracle.pieces() {
            if piece.row as usize != row || piece.component as usize != component {
                continue;
            }
            let start = piece.local_visit_start as usize;
            let width = 1usize << piece.visit_log;
            if visit >= start && visit < start + width {
                *out += direct_weight(
                    &oracle.functions()[piece.functional],
                    piece.dense_start as usize + visit - start,
                );
            }
        }
    }
    let weights = oracle.materialize_native();
    for budget in [0, 64, 16 << 20] {
        assert_eq!(
            weights,
            oracle.materialize_native_with_cache_limit(budget),
            "cache budget changes routed coefficients"
        );
    }
    for (i, row) in oracle.rows().iter().enumerate() {
        let base = (row.row as usize + ((row.component as usize) << dimensions.row_bits))
            << dimensions.visit_bits;
        assert_eq!(
            weights[i],
            dense_q[base..base + row.live_visits as usize],
            "routed row materialization"
        );
    }
    let mut mle_checks = 0;
    for sample in 0..7 {
        let point: Vec<_> = (0..bits)
            .map(|axis| {
                if sample == 0 {
                    F128::ZERO
                } else if sample == 1 {
                    F128::ONE
                } else {
                    value(seed + 6007 + sample * 29 + axis as u64)
                }
            })
            .collect();
        assert_eq!(
            native(
                oracle
                    .evaluate(&point.iter().copied().map(scalar).collect::<Vec<_>>())
                    .unwrap()
            ),
            dense_mle(&dense_q, &point),
            "off-cube routed MLE"
        );
        mle_checks += 1;
    }
    let claim = dense_q.iter().zip(&dense_y).map(|(&a, &b)| a * b).sum();
    let inputs = oracle
        .rows()
        .iter()
        .enumerate()
        .map(|(i, row)| PrefixRow {
            component: row.component,
            row: row.row,
            weights: weights[i].clone(),
            values: values[i].clone(),
        })
        .collect();
    let mut state = SparseQuadratic::new(dimensions, inputs, claim).unwrap();
    let original_y = dense_y.clone();
    let original_q = dense_q.clone();
    let mut point = vec![];
    let mut rounds = 0;
    let mut snapshots = 0;
    while state.rounds() != 0 {
        let remaining_visit = (dimensions.visit_bits as usize).saturating_sub(state.axis());
        if let Some(rows) = state.prefix_rows() {
            for row in rows {
                let base = (row.row as usize + ((row.component as usize) << dimensions.row_bits))
                    << remaining_visit;
                assert_eq!(
                    row.weights,
                    dense_q[base..base + row.weights.len()],
                    "globally folded row coefficients"
                );
                assert_eq!(
                    row.values,
                    dense_y[base..base + row.values.len()],
                    "globally folded row witness"
                );
                snapshots += 1;
            }
        } else {
            for row in state.scalar_rows().unwrap() {
                let remaining_row = (dimensions.visit_bits as usize + dimensions.row_bits as usize)
                    .saturating_sub(state.axis());
                let address = row.row as usize + ((row.component as usize) << remaining_row);
                assert_eq!(row.weight, dense_q[address], "globally folded row selector");
                assert_eq!(
                    row.value, dense_y[address],
                    "globally folded component selector"
                );
                snapshots += 1;
            }
        }
        let actual = state.message().unwrap();
        let expected = dense_round(&dense_q, &dense_y);
        assert_eq!(actual, expected, "full degree-two round polynomial");
        let challenge = value(seed + 7001 + rounds);
        assert_eq!(
            poly_eval(&actual, F128::ZERO) + poly_eval(&actual, F128::ONE),
            state.claim()
        );
        state.bind(challenge, actual).unwrap();
        dense_bind(&mut dense_q, challenge);
        dense_bind(&mut dense_y, challenge);
        point.push(challenge);
        rounds += 1;
    }
    let (coefficient, image) = state.terminal().unwrap();
    assert_eq!(coefficient, dense_q[0]);
    assert_eq!(image, dense_y[0]);
    assert_eq!(state.claim(), coefficient * image);
    assert_eq!(coefficient, dense_mle(&original_q, &point));
    assert_eq!(image, dense_mle(&original_y, &point));
    assert_eq!(
        native(
            oracle
                .evaluate(&point.iter().copied().map(scalar).collect::<Vec<_>>())
                .unwrap()
        ),
        coefficient
    );
    // Affine constants must remain masked by each canonical row's live prefix.
    let visit_point = &point[..dimensions.visit_bits as usize];
    let row_point = &point[dimensions.visit_bits as usize
        ..dimensions.visit_bits as usize + dimensions.row_bits as usize];
    let component_point = &point[dimensions.visit_bits as usize + dimensions.row_bits as usize..];
    let masked_constant: F128 = oracle
        .rows()
        .iter()
        .zip(constants)
        .map(|(row, constant)| {
            let mass: F128 = rcs::word_chiplets::primary::intervals(row.live_visits)
                .into_iter()
                .map(|block| {
                    eq(
                        &visit_point[block.log_size as usize..],
                        (block.start >> block.log_size) as usize,
                    )
                })
                .sum();
            constant
                * mass
                * eq(row_point, row.row as usize)
                * eq(component_point, row.component as usize)
        })
        .sum();
    assert_eq!(masked_constant, dense_mle(&dense_constant, &point));
    assert_eq!(
        image + masked_constant,
        dense_mle(&dense_linear, &point),
        "masked affine image-to-M handoff"
    );
    (mle_checks, rounds as usize, snapshots)
}
fn check_long_blocks() -> usize {
    let mut materializations = 0;
    for n in [0usize, 1, 4095, 4096, 4097, 8193] {
        let bits = n.max(1).next_power_of_two().ilog2() as usize;
        let dimensions = Dimensions {
            visit_bits: bits as u8,
            row_bits: 1,
            component_bits: 0,
        };
        let low: Vec<_> = (0..bits).map(|i| scalar(value(193 + i as u64))).collect();
        let functions: Vec<_> = (0..3)
            .map(|role| {
                let mut point = low.clone();
                point.extend([scalar(value(307 + role)), scalar(value(401 + role))]);
                let mut coefficients = [E::ZERO; 64];
                for power in if role == 2 { vec![0] } else { vec![0, 7, 63] } {
                    coefficients[power] = scalar(value(503 + 19 * role + power as u64));
                }
                LocalFunctional {
                    point,
                    scale: scalar(value(601 + role)),
                    coefficients,
                }
            })
            .collect();
        let rows: Vec<_> = (0..2)
            .map(|row| RowShape {
                component: 0,
                row,
                live_visits: n as u32,
            })
            .collect();
        let mut pieces = vec![];
        for row in 0..2 {
            let mut start = 0usize;
            for free in (0..=bits).rev() {
                if n >> free & 1 == 0 {
                    continue;
                }
                for role in [0usize, row as usize + 1] {
                    pieces.push(RoutePiece {
                        functional: role,
                        component: 0,
                        row,
                        local_visit_start: start as u32,
                        dense_start: (((role + 1) << bits) + start) as u64,
                        visit_log: free as u8,
                    });
                }
                start += 1usize << free;
            }
            assert_eq!(start, n);
        }
        let oracle = RoutedCoefficients::new(dimensions, rows, functions, pieces).unwrap();
        let expected: Vec<Vec<_>> = (0..2)
            .map(|row| {
                (0..n)
                    .map(|visit| {
                        [0usize, row + 1]
                            .into_iter()
                            .map(|role| {
                                direct_weight(
                                    &oracle.functions()[role],
                                    ((role + 1) << bits) + visit,
                                )
                            })
                            .sum()
                    })
                    .collect()
            })
            .collect();
        assert_eq!(oracle.materialize_native(), expected);
        materializations += 1;
        for budget in [0, 64, 16 << 20] {
            assert_eq!(
                oracle.materialize_native_with_cache_limit(budget),
                expected,
                "chunk-boundary shared prefix/high selector/map separation {n}/{budget}"
            );
            materializations += 1;
        }
    }
    materializations
}
fn main() {
    parallel::set_num_threads(4);
    parallel::init();
    let long_materializations = check_long_blocks();
    let (mut queries, mut rounds, mut snapshots) = (0, 0, 0);
    for variant in 0..20 {
        let (a, b, c) = check(29 + variant as u64 * 10007, variant);
        queries += a;
        rounds += b;
        snapshots += c;
    }
    let dims = Dimensions {
        visit_bits: 2,
        row_bits: 1,
        component_bits: 1,
    };
    let function = LocalFunctional::ordinary(vec![E::ONE; 3], E::ONE);
    let row = RowShape {
        component: 0,
        row: 0,
        live_visits: 3,
    };
    let mut rejections = 0;
    for piece in [
        RoutePiece {
            functional: 0,
            component: 0,
            row: 0,
            local_visit_start: 1,
            dense_start: 0,
            visit_log: 1,
        },
        RoutePiece {
            functional: 0,
            component: 0,
            row: 0,
            local_visit_start: 2,
            dense_start: 0,
            visit_log: 1,
        },
        RoutePiece {
            functional: 1,
            component: 0,
            row: 0,
            local_visit_start: 0,
            dense_start: 0,
            visit_log: 0,
        },
        RoutePiece {
            functional: 0,
            component: 0,
            row: 1,
            local_visit_start: 0,
            dense_start: 0,
            visit_log: 0,
        },
    ] {
        assert!(
            RoutedCoefficients::new(dims, vec![row], vec![function.clone()], vec![piece]).is_err()
        );
        rejections += 1;
    }
    println!(
        "{}",
        json!({"geometries":20,"long_block_coefficient_materializations":long_materializations,
        "cache_budgets_bytes":[0,64,16<<20],"routed_mle_queries":queries,"full_degree_two_rounds":rounds,
        "global_folded_row_snapshots":snapshots,"masked_affine_handoffs":20,"malformed_routes_rejected":rejections})
    );
}
