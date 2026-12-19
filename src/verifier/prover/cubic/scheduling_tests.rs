//! Coefficient/state oracles, including arbitrary unsatisfied relations.
use super::*;

fn field(seed: &mut u64) -> F128 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    F128::new(*seed, seed.rotate_left(19) ^ 0x7317512efdae)
}

fn weights(widths: [usize; 4]) -> Vec<Weight> {
    let mut seed = 173;
    [F128::new(7, 3), F128::new(51, 47), F128::ZERO]
        .into_iter()
        .map(|scale| Weight {
            scale,
            // Deliberately arbitrary field weights, not only equality tables.
            axes: widths.map(|width| (0..1 << width).map(|_| field(&mut seed)).collect()),
        })
        .collect()
}

#[test]
fn bounded_instance_jobs_match_full_ragged_messages_and_binds() {
    let widths = [14, 3, 4, 0];
    let rows = || {
        let mut seed = 71;
        [0usize, 1, 2, 3, 2047, 2048, 2049, 4097, 8193]
            .into_iter().enumerate().map(|(index, length)| Row {
                index: index * 11,
                values: (0..length).map(|_| std::array::from_fn(|_| field(&mut seed))).collect(),
            }).collect()
    };
    let kappa = F128::new(79, 83);
    let mut reference = Cubic::new(widths, rows(), weights(widths), kappa);
    let mut bounded = Cubic::new(widths, rows(), weights(widths), kappa).with_bounded_instance_jobs();
    let mut seed = 89;
    for _ in 0..widths[0] {
        let expected = reference.dense_message(None);
        assert_eq!(bounded.dense_message_blocked(), expected);
        assert_eq!(bounded.message(), expected);
        let challenge = field(&mut seed);
        reference.bind(challenge);
        bounded.bind(challenge);
        for (actual, expected) in bounded.rows.iter().zip(&reference.rows) {
            assert_eq!(actual.index, expected.index);
            assert_eq!(actual.values, expected.values);
        }
    }
}

fn tensor_values(factors: &[[F128; 2]]) -> Vec<F128> {
    let mut values = vec![F128::ONE];
    for &[a, b] in factors {
        let old = values.len();
        values.resize(2 * old, F128::ZERO);
        for index in 0..old {
            let value = values[index];
            values[index] = a * value;
            values[index + old] = b * value;
        }
    }
    values
}

#[test]
fn gruen_tensor_factors_preserve_actual_nonzero_claims_and_every_coefficient() {
    let widths = [14, 7, 4, 0];
    for variant in 0..4 {
        let mut seed = 991;
        let mut factors: [Vec<[F128; 2]>; 4] = widths.map(|width| (0..width).map(|_| {
            let r = field(&mut seed);
            [F128::ONE + r, r]
        }).collect());
        for bit in 0..7 {
            factors[0][bit] = [F128::ONE, native(crate::verifier::rs64::inner()[1 << bit])];
        }
        if variant == 2 {
            factors[0][3] = [F128::ONE, F128::ZERO];
            factors[1][1] = [F128::ZERO, F128::ONE];
            factors[2][2] = [F128::new(13, 17); 2];
        }
        if variant == 3 { factors[2][1] = [F128::ZERO; 2]; }
        let rows = || {
            let mut seed = 997;
            let mut result = vec![];
            let mut job = 0;
            let components = if variant == 1 { [0, 70, 127] } else { [0, 1, 2] };
            let lengths = [0usize, 1, 3, 2047, 2048, 2049, 4097, 8193, 129];
            for component in components {
                for row in [0, 4, 15] {
                    let length = lengths[job];
                    job += 1;
                    if length == 0 { continue; }
                    result.push(Row {
                        index: row << widths[1] | component,
                        values: (0..length).map(|_| std::array::from_fn(|_| field(&mut seed))).collect(),
                    });
                }
            }
            result
        };
        let weight = || vec![Weight {
            scale: F128::new(1009, 1013),
            axes: std::array::from_fn(|axis| tensor_values(&factors[axis])),
        }];
        let kappa = if variant == 1 { F128::new(1019, 1021) } else { F128::ONE };
        let mut reference = Cubic::new(widths, rows(), weight(), kappa);
        let mut actual = Cubic::new(widths, rows(), weight(), kappa).with_factored_axes(factors);
        assert!(actual.factored.is_some());
        let mut seed = 1031;
        let mut round = 0;
        for width in widths {
            for _ in 0..width {
                let expected = direct_message(&reference);
                if round == 0 && variant < 2 {
                    assert_ne!(expected[1] + expected[2] + expected[3], F128::ZERO);
                }
                // Also cover bind without an earlier message request.
                if round != 0 || variant != 1 {
                    assert_eq!(actual.message(), expected);
                    assert_eq!(actual.message(), expected);
                }
                let challenge = if variant >= 2 && round % 3 < 2 {
                    if round % 3 == 0 { F128::ZERO } else { F128::ONE }
                } else { field(&mut seed) };
                actual.bind(challenge);
                reference_bind(&mut reference, challenge);
                assert_state(&actual, &reference);
                let cached = actual.factored.as_ref().unwrap();
                assert!(cached.polynomial.get().is_none());
                assert_eq!(cached.claim, Some(primitives::multilinear::poly_eval(&expected, challenge)));
                round += 1;
            }
            assert_eq!(actual.message(), direct_message(&reference));
            actual.next();
            reference.next();
            assert_state(&actual, &reference);
        }
        assert_eq!(actual.value(), reference.value());
    }
}

#[test]
fn gruen_opt_in_keeps_generic_multiweight_and_short_axis_fallbacks() {
    let widths = [3, 1, 1, 0];
    let factors = || widths.map(|width| vec![[F128::ONE, F128::new(7, 11)]; width]);
    let multi = Cubic::new(widths, vec![], weights(widths), F128::ONE).with_factored_axes(factors());
    assert!(multi.factored.is_none());
    let mut short = Weight { scale: F128::ONE, axes: widths.map(|width| vec![F128::ONE; 1 << width]) };
    short.axes[0].pop();
    let short = Cubic::new(widths, vec![], vec![short], F128::ONE).with_factored_axes(factors());
    assert!(short.factored.is_none());
    let mut arbitrary = weights(widths);
    arbitrary.truncate(1);
    let generic = Cubic::new(widths, vec![], arbitrary, F128::ONE);
    assert!(generic.factored.is_none());
    assert_eq!(generic.message(), direct_message(&generic));
}

fn rows_per_component() -> usize {
    parallel::num_threads()
        .saturating_mul(64)
        .saturating_add(512)
        .max(3072)
        .div_ceil(6)
        .next_power_of_two()
}

fn dense_rows(max_length: usize) -> Vec<Row> {
    let lengths = [
        1, 2, 3, 5, 7, 8, 9, 17, 31, 32, 33, 63, 64, 65, 129, 257, 513, 1025,
    ];
    let mut seed = 41;
    let mut rows = vec![];
    for component in [0, 2, 7, 16, 31, 127] {
        for row in 0..rows_per_component() {
            let length = lengths[(row + component) % lengths.len()].min(max_length);
            rows.push(Row {
                index: row << 7 | component,
                values: (0..length)
                    .map(|_| std::array::from_fn(|_| field(&mut seed)))
                    .collect(),
            });
        }
    }
    rows
}

fn boolean_rows(max_length: usize) -> Vec<BooleanRow> {
    dense_rows(max_length)
        .into_iter()
        .map(|row| BooleanRow {
            index: row.index,
            length: row.values.len(),
            bits: std::array::from_fn(|operand| {
                if (row.index + operand) % 11 == 0 {
                    return vec![];
                }
                let mut bits = vec![u64::MAX; row.values.len().div_ceil(64)];
                for i in 0..row.values.len() {
                    if (row.index * 37 + operand * 19 + i * 13) % 11 < 4 {
                        bits[i / 64] &= !(1 << (i % 64));
                    }
                }
                // Nonzero padding beyond the logical extent is intentional.
                bits
            }),
        })
        .collect()
}

fn logical_rows(c: &Cubic) -> Vec<Row> {
    if let Some(rows) = &c.boolean {
        return rows
            .rows
            .iter()
            .map(|row| Row {
                index: row.index,
                values: (0..rows.length(row)).map(|i| rows.value(row, i)).collect(),
            })
            .collect();
    }
    if let Some(rows) = &c.components {
        return rows
            .iter()
            .map(|row| {
                let mut values = vec![EMPTY; row.values.last().map_or(0, |entry| entry.0 + 1)];
                for &(index, value) in &row.values {
                    values[index] = value;
                }
                Row {
                    index: row.index,
                    values,
                }
            })
            .collect();
    }
    c.rows
        .iter()
        .map(|row| Row {
            index: row.index,
            values: row.values.clone(),
        })
        .collect()
}

/// Independent polynomial convolution, without the production round kernel,
/// scheduling helper or scratch-buffer algorithm.
fn direct_message(c: &Cubic) -> [F128; 4] {
    let mut result = [F128::ZERO; 4];
    for row in logical_rows(c) {
        for pair in 0..row.values.len().div_ceil(2) {
            let mut endpoints = [F128::ZERO; 2];
            for weight in &c.weights {
                let mut remaining = row.index;
                let mut scale = weight.scale;
                for axis in c.axis + 1..4 {
                    let width = c.widths[axis];
                    scale *= weight.axes[axis][remaining % (1 << width)];
                    remaining /= 1 << width;
                }
                for side in 0..2 {
                    endpoints[side] += scale
                        * weight.axes[c.axis]
                            .get(2 * pair + side)
                            .copied()
                            .unwrap_or(F128::ZERO);
                }
            }
            let left = row.values[2 * pair];
            let right = row.values.get(2 * pair + 1).copied().unwrap_or(EMPTY);
            let w = [endpoints[0], endpoints[0] + endpoints[1]];
            let abc: [[F128; 2]; 3] = std::array::from_fn(|i| [left[i], left[i] + right[i]]);
            let mut residual = [F128::ZERO; 3];
            for i in 0..2 {
                for j in 0..2 {
                    residual[i + j] += abc[0][i] * abc[1][j];
                }
                residual[i] += c.kappa * abc[2][i];
            }
            for i in 0..2 {
                for j in 0..3 {
                    result[i + j] += w[i] * residual[j];
                }
            }
        }
    }
    result
}

fn unweighted_message(c: &Cubic) -> [F128; 4] {
    if let Some(rows) = &c.boolean {
        c.boolean_message_with_ranges(rows, None)
    } else if let Some(rows) = &c.components {
        c.component_message(rows)
    } else {
        c.dense_message(None)
    }
}

fn reference_bind(c: &mut Cubic, r: F128) {
    if c.components.is_some() || c.boolean.is_some() {
        // Those bind implementations are unchanged by this candidate.
        c.bind(r);
        return;
    }
    for row in &mut c.rows {
        row.values = row
            .values
            .chunks(2)
            .map(|pair| {
                let right = pair.get(1).copied().unwrap_or(EMPTY);
                std::array::from_fn(|i| pair[0][i] * (F128::ONE + r) + right[i] * r)
            })
            .collect();
    }
    for weight in &mut c.weights {
        let values = &mut weight.axes[c.axis];
        if values.len() > 1 {
            *values = values
                .chunks_exact(2)
                .map(|pair| pair[0] * (F128::ONE + r) + pair[1] * r)
                .collect();
        }
    }
}

fn assert_state(a: &Cubic, b: &Cubic) {
    assert_eq!(a.axis, b.axis);
    let left = logical_rows(a);
    let right = logical_rows(b);
    assert_eq!(left.len(), right.len());
    for (left, right) in left.iter().zip(&right) {
        assert_eq!(left.index, right.index);
        assert_eq!(left.values, right.values);
    }
    for (left, right) in a.weights.iter().zip(&b.weights) {
        assert_eq!(left.scale, right.scale);
        assert_eq!(left.axes, right.axes);
    }
}

#[derive(Default)]
struct Coverage {
    dense_planned: bool,
    dense_fallback: bool,
    boolean_planned: bool,
    boolean_fallback: bool,
}

impl Coverage {
    fn include(&mut self, other: Self) {
        self.dense_planned |= other.dense_planned;
        self.dense_fallback |= other.dense_fallback;
        self.boolean_planned |= other.boolean_planned;
        self.boolean_fallback |= other.boolean_fallback;
    }
}

fn compare(mut candidate: Cubic, mut reference: Cubic, corners: bool) -> Coverage {
    let mut round = 0;
    let mut seed = 577;
    let mut coverage = Coverage::default();
    for width in candidate.widths {
        for _ in 0..width {
            if candidate.axis == 0 {
                if let Some(rows) = &candidate.boolean {
                    // The initial specialized Boolean method deliberately
                    // bypasses scheduling. Observe the generic production path.
                    if !rows.challenges.is_empty() {
                        let planned = candidate
                            .instance_plan(rows.rows.len(), |i| rows.length(&rows.rows[i]))
                            .is_some();
                        coverage.boolean_planned |= planned;
                        coverage.boolean_fallback |= !planned;
                    }
                } else {
                    let planned = candidate
                        .instance_plan(candidate.rows.len(), |i| candidate.rows[i].values.len())
                        .is_some();
                    coverage.dense_planned |= planned;
                    coverage.dense_fallback |= !planned;
                }
            }
            let expected = direct_message(&reference);
            assert_eq!(candidate.message(), expected);
            assert_eq!(unweighted_message(&reference), expected);
            // Force a weighted partition even on hosts whose larger pool
            // would select the small-vector fast path for this fixture.
            if candidate.axis == 0 {
                if let Some(rows) = &candidate.boolean {
                    let ranges =
                        ranges::plan(rows.rows.len(), 4, |i| rows.length(&rows.rows[i])).unwrap();
                    assert_eq!(
                        candidate.boolean_message_with_ranges(rows, Some(&ranges)),
                        expected
                    );
                } else {
                    let ranges =
                        ranges::plan(candidate.rows.len(), 4, |i| candidate.rows[i].values.len())
                            .unwrap();
                    assert_eq!(candidate.dense_message(Some(&ranges)), expected);
                }
            }
            if round == 0 {
                assert_ne!(
                    expected[1] + expected[2] + expected[3],
                    F128::ZERO,
                    "the oracle must include a genuinely nonzero residual"
                );
            }
            let r = if corners && round % 3 < 2 {
                if round % 3 == 0 {
                    F128::ZERO
                } else {
                    F128::ONE
                }
            } else {
                field(&mut seed)
            };
            candidate.bind(r);
            reference_bind(&mut reference, r);
            assert_state(&candidate, &reference);
            round += 1;
        }
        assert_eq!(candidate.message(), direct_message(&reference));
        candidate.next();
        reference.next();
        assert_state(&candidate, &reference);
    }
    assert_eq!(candidate.value(), reference.value());
    coverage
}

#[test]
fn ordered_ranges_preserve_arbitrary_field_coefficients_and_all_axis_states() {
    let mut coverage = Coverage::default();
    for instance_bits in [8, 12] {
        let widths = [instance_bits, 7, rows_per_component().ilog2() as usize, 0];
        let max_length = 1 << instance_bits;
        for corners in [false, true] {
            coverage.include(compare(
                Cubic::new(
                    widths,
                    dense_rows(max_length),
                    weights(widths),
                    F128::new(19, 23),
                ),
                Cubic::new(
                    widths,
                    dense_rows(max_length),
                    weights(widths),
                    F128::new(19, 23),
                ),
                corners,
            ));
            let input = boolean_rows(max_length);
            let dense = input
                .iter()
                .map(|row| Row {
                    index: row.index,
                    values: (0..row.length)
                        .map(|i| {
                            std::array::from_fn(|operand| {
                                F128::from(F64(row.bits[operand].get(i / 64).copied().unwrap_or(0)
                                    >> (i % 64)
                                    & 1))
                            })
                        })
                        .collect(),
                })
                .collect();
            coverage.include(compare(
                Cubic::from_boolean_rows(widths, input, weights(widths)),
                Cubic::new(widths, dense, weights(widths), F128::ONE),
                corners,
            ));
        }
    }
    // The coefficient/state comparisons above must actually exercise both
    // schedules in both representations, rather than only testing a predicate.
    assert!(coverage.dense_fallback && coverage.boolean_fallback);
    if parallel::num_threads() > 1 {
        assert!(coverage.dense_planned && coverage.boolean_planned);
    }
    // A sequential backend intentionally never selects the production range
    // planner. The forced-range coefficient oracle above still runs there.
}

#[test]
fn empty_and_short_weight_domains_never_scan_row_costs() {
    for bits in [0, 1, 7, 8] {
        let widths = [bits, 0, 0, 0];
        let c = Cubic::new(widths, vec![], weights(widths), F128::ONE);
        assert!(
            c.instance_plan(usize::MAX, |_| panic!("unnecessary row scan"))
                .is_none()
        );
    }
    let c = Cubic::new([12, 0, 0, 0], vec![], vec![], F128::ONE);
    assert!(
        c.instance_plan(usize::MAX, |_| panic!("empty weights must fall back"))
            .is_none()
    );
}

#[test]
fn empty_and_zero_length_dense_rows_match_reference_without_padding_growth() {
    for count in [0, 3072] {
        let widths = [3, 0, 12, 0];
        let make_rows = || {
            (0..count)
                .map(|index| Row {
                    index,
                    values: vec![],
                })
                .collect()
        };
        let mut candidate = Cubic::new(widths, make_rows(), weights(widths), F128::ONE);
        let mut reference = Cubic::new(widths, make_rows(), weights(widths), F128::ONE);
        assert_eq!(candidate.message(), direct_message(&reference));
        candidate.bind(F128::new(31, 7));
        reference_bind(&mut reference, F128::new(31, 7));
        assert_state(&candidate, &reference);
        assert!(candidate.rows.iter().all(|row| row.values.is_empty()));
    }
}
