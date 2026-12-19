//! Exact source-extracted production kernels against independent scalar oracles.
//! This is a correctness gate, never a benchmark.
use serde_json::json;
#[path = "synthetic.rs"]
mod synthetic;
#[path = "../../src/verifier/prover/tables/word_affine.rs"]
mod word_affine;
#[path = "../../src/verifier/prover/tables/word_input.rs"]
mod word_input;

fn check_native_word_affine() -> (usize, usize) {
    type Row = Option<(bool, Vec<usize>)>;
    fn scalar(rows: &[Row], words: &[u64]) -> u64 {
        rows.iter()
            .take(64)
            .enumerate()
            .fold(0, |value, (lane, row)| {
                let bit = row.as_ref().is_some_and(|(constant, columns)| {
                    columns.iter().fold(*constant, |bit, &column| {
                        bit ^ (words.get(column / 64).copied().unwrap_or(0) >> (column % 64) & 1
                            != 0)
                    })
                });
                value | (u64::from(bit) << lane)
            })
    }
    fn compile(rows: &[Row]) -> word_affine::WordAffine {
        word_affine::WordAffine::compile(rows.iter().map(|row| {
            row.as_ref()
                .map(|(constant, columns)| (*constant, columns.as_slice()))
        }))
    }
    fn check_column(
        rows: &[Row],
        plan: &word_affine::WordAffine,
        columns: &[Vec<u64>],
        first: usize,
        count: usize,
    ) -> usize {
        const DIRTY: u64 = 0x736d_4f81_a52b_90c7;
        let mut destination = vec![DIRTY; count + 6];
        plan.evaluate_column(&mut destination[3..3 + count], first, |word| {
            columns.get(word).map_or(&[], Vec::as_slice)
        });
        assert_eq!(&destination[..3], &[DIRTY; 3]);
        assert_eq!(&destination[3 + count..], &[DIRTY; 3]);
        for position in 0..count {
            let words: Vec<_> = columns
                .iter()
                .map(|column| {
                    first
                        .checked_add(position)
                        .and_then(|index| column.get(index))
                        .copied()
                        .unwrap_or(0)
                })
                .collect();
            assert_eq!(
                destination[3 + position],
                scalar(rows, &words),
                "native column logical affine at first {first}, position {position}"
            );
            assert_eq!(
                destination[3 + position],
                plan.evaluate(|word| words.get(word).copied().unwrap_or(0)),
                "native column scalar-plan oracle"
            );
        }
        count
    }
    let mut checked = 0;
    let mut plans = 0;
    let mut seed = 71u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed
    };
    for mode in 0..8 {
        for width in [0usize, 1, 3, 63, 64] {
            let rows: Vec<Row> = (0..width)
                .map(|lane| {
                    Some((
                        mode == 6 && lane % 3 == 0,
                        match mode {
                            0 => vec![lane],
                            1 => vec![63 - lane],
                            2 => vec![(lane + 17) % 64],
                            3 => vec![65],
                            4 => vec![lane, lane],
                            5 => vec![lane, 64 + lane, 128 + lane],
                            6 => vec![],
                            _ => (0..17).map(|_| next() as usize % 512).collect(),
                        },
                    ))
                })
                .collect();
            let plan = compile(&rows);
            plans += 1;
            for count in [0usize, 1, 2, 8] {
                for _ in 0..32 {
                    let words: Vec<_> = (0..count).map(|_| next()).collect();
                    let actual = plan.evaluate(|word| words.get(word).copied().unwrap_or(0));
                    assert_eq!(
                        actual,
                        scalar(&rows, &words),
                        "native affine mode {mode}, width {width}, input words {count}"
                    );
                    checked += 1;
                }
            }
            let columns: Vec<Vec<u64>> = [0usize, 1, 63, 64, 65, 4095, 4096, 4101]
                .into_iter()
                .map(|count| (0..count).map(|_| next()).collect())
                .collect();
            for first in [0usize, 1, 63, 64, 65, 4095, 4096, 4101, usize::MAX] {
                for count in [0usize, 1, 2, 63, 64, 65, 257] {
                    checked += check_column(&rows, &plan, &columns, first, count);
                }
            }
        }
    }
    let selector: Vec<Row> = (0..64).map(|_| Some((false, vec![65]))).collect();
    let selector = compile(&selector);
    assert_eq!(selector.statistics().broadcasts, 1);
    assert_eq!(selector.statistics().shift_masks, 0);
    for variable in [false, true] {
        let fixture = if variable {
            synthetic::Fixture::new_variable("word-plan", vec![129; 2], 4)
        } else {
            synthetic::Fixture::new("word-plan", vec![129; 2], 4)
        }
        .unwrap();
        let frames = fixture.frames(3);
        fixture.validate_frames(&frames).unwrap();
        for (component, visits) in fixture.source.components.iter().zip(&frames) {
            let Some(layer) = component.local_r1cs() else {
                continue;
            };
            for channel in [&layer.left, &layer.right, &layer.add] {
                for rows in channel.chunks(64) {
                    let rows: Vec<Row> = rows
                        .iter()
                        .map(|row| {
                            Some((
                                row.constant,
                                row.terms.iter().map(|&column| column as usize).collect(),
                            ))
                        })
                        .collect();
                    let plan = compile(&rows);
                    plans += 1;
                    for frame in visits {
                        assert_eq!(
                            plan.evaluate(|word| frame.get(word).copied().unwrap_or(0)),
                            scalar(&rows, frame),
                            "actual synthetic native affine"
                        );
                        checked += 1;
                    }
                    let columns: Vec<Vec<u64>> = (0..component.witness_words as usize)
                        .map(|word| visits.iter().map(|frame| frame[word]).collect())
                        .collect();
                    for first in [0usize, 1, 63, 64, 65, 128, 129] {
                        checked += check_column(&rows, &plan, &columns, first, 65);
                    }
                }
            }
        }
    }
    (checked, plans)
}

fn check_native_word_projections() -> usize {
    use primitives::field::{F64, F128};
    let mut checked = 0;
    let mut seed = 97u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed
    };
    for n in [0usize, 1, 3, 63, 64, 65, 129, 4095, 4096, 4101] {
        for (boolean_end, bit_columns, source_columns) in [
            (0usize, 0usize, 3usize),
            (256, 193, 193),
            (128, 128, 131),
            (128, 128, 128),
            (64, 0, 0),
        ] {
            let physical = bit_columns.div_ceil(64) + source_columns.saturating_sub(boolean_end);
            let words: Vec<Vec<u64>> = (0..physical)
                .map(|column| {
                    let mut words: Vec<_> = (0..n).map(|_| next()).collect();
                    if column % 3 == 0 {
                        words.pop();
                    }
                    words
                })
                .collect();
            let input = word_input::WordInput {
                boolean_end,
                bit_columns,
                source_columns,
                words,
            };
            for column in 0..physical + 2 {
                assert_eq!(
                    input.column(column),
                    input.words.get(column).map_or(&[] as &[u64], Vec::as_slice)
                );
            }
            let weights: Vec<_> = (0..n + 17).map(|_| F128::new(next(), next())).collect();
            for limit in [
                0usize,
                1.min(source_columns),
                63.min(source_columns),
                64.min(source_columns),
                65.min(source_columns),
                source_columns,
            ] {
                let expected: Vec<_> = (0..limit)
                    .map(|column| {
                        weights.iter().enumerate().take(n).fold(
                            F128::ZERO,
                            |sum, (instance, &weight)| {
                                if column < boolean_end {
                                    if input.word(column / 64, instance) >> (column % 64) & 1 != 0 {
                                        sum + weight
                                    } else {
                                        sum
                                    }
                                } else {
                                    let word = input.word(
                                        bit_columns.div_ceil(64) + column - boolean_end,
                                        instance,
                                    );
                                    sum + weight * F128::from(F64(word))
                                }
                            },
                        )
                    })
                    .collect();
                assert_eq!(
                    input.projections(&weights, limit),
                    expected,
                    "native source projection n {n}, bit columns {bit_columns}, source columns {source_columns}, limit {limit}"
                );
                checked += expected.len();
            }
        }
    }
    checked
}

mod cubic_kernel {
    use primitives::field::{F128, F128Unreduced};
    type Abc = [F128; 3];
    const EMPTY: Abc = [F128::ZERO; 3];
    // Production methods inspect only these fields; bodies are unchanged.
    struct Cubic {
        widths: [usize; 4],
        axis: usize,
        rows: Vec<Row>,
        weights: Vec<Weight>,
        kappa: F128,
    }
    include!(env!("COMPONENT_PACK_CUBIC_SOURCE"));

    fn field(seed: &mut u64) -> F128 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        F128::new(*seed, seed.rotate_left(19) ^ 0x7317512efdae)
    }

    // Direct convolution independent of production scratch tables/job bounds.
    fn scalar_message(c: &Cubic) -> [F128; 4] {
        let mut result = [F128::ZERO; 4];
        for row in &c.rows {
            for pair in 0..row.values.len().div_ceil(2) {
                let mut endpoints = [F128::ZERO; 2];
                for weight in &c.weights {
                    let mut remaining = row.index;
                    let mut scale = weight.scale;
                    for axis in c.axis + 1..4 {
                        scale *= weight.axes[axis][remaining % (1 << c.widths[axis])];
                        remaining /= 1 << c.widths[axis];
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

    pub fn check() -> usize {
        let widths = [14, 3, 4, 0];
        let mut seed = 71;
        let rows = [0usize, 1, 2, 3, 2047, 2048, 2049, 4097, 8193]
            .into_iter()
            .enumerate()
            .map(|(index, length)| Row {
                index: index * 11,
                values: (0..length)
                    .map(|_| std::array::from_fn(|_| field(&mut seed)))
                    .collect(),
            })
            .collect();
        let weights = [F128::new(7, 3), F128::new(51, 47), F128::ZERO]
            .into_iter()
            .map(|scale| Weight {
                scale,
                axes: widths.map(|width| (0..1 << width).map(|_| field(&mut seed)).collect()),
            })
            .collect();
        let mut c = Cubic {
            widths,
            axis: 0,
            rows,
            weights,
            kappa: F128::new(79, 83),
        };
        for round in 0..14 {
            assert_eq!(
                c.dense_message_blocked(),
                scalar_message(&c),
                "bounded cubic round {round}"
            );
            let r = field(&mut seed);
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
                weight.axes[0] = weight.axes[0]
                    .chunks_exact(2)
                    .map(|pair| pair[0] * (F128::ONE + r) + pair[1] * r)
                    .collect();
            }
        }
        14 * 4
    }

    pub fn check_factored() -> usize {
        let mut checked = 0;
        for case in 0..4 {
            let widths = [14, 3, 4, 0];
            let mut seed = 107 + case;
            let leaves: Vec<[F128; 2]> = (0..14)
                .map(|round| {
                    if case == 3 && round == 0 {
                        [F128::ZERO; 2]
                    } else if case == 1 && round % 3 == 0 {
                        [F128::ONE, F128::ZERO]
                    } else if case == 2 && round % 3 == 0 {
                        [F128::ZERO, F128::ONE]
                    } else {
                        [field(&mut seed), F128::ONE]
                    }
                })
                .collect();
            let rows = [0usize, 1, 2, 3, 2047, 2048, 2049, 4097, 8193]
                .into_iter()
                .enumerate()
                .map(|(index, length)| Row {
                    index: index * 11,
                    values: (0..length)
                        .map(|_| std::array::from_fn(|_| field(&mut seed)))
                        .collect(),
                })
                .collect();
            let axes = std::array::from_fn(|axis| {
                (0..1 << widths[axis])
                    .map(|index| {
                        if axis == 0 {
                            leaves
                                .iter()
                                .enumerate()
                                .fold(F128::ONE, |value, (bit, pair)| {
                                    value * pair[index >> bit & 1]
                                })
                        } else {
                            field(&mut seed)
                        }
                    })
                    .collect()
            });
            let mut c = Cubic {
                widths,
                axis: 0,
                rows,
                weights: vec![Weight {
                    scale: F128::new(97, 101),
                    axes,
                }],
                kappa: F128::new(79, 83),
            };
            for (round, &pair) in leaves.iter().enumerate() {
                let expected = scalar_message(&c);
                let claim = expected[1] + expected[2] + expected[3];
                if case == 0 && round == 0 {
                    assert_ne!(claim, F128::ZERO, "arbitrary unsatisfied first claim");
                }
                assert_eq!(
                    c.factored_message(pair, None),
                    expected,
                    "factored unknown claim case {case}, round {round}"
                );
                assert_eq!(
                    c.factored_message(pair, Some(claim)),
                    expected,
                    "factored known claim case {case}, round {round}"
                );
                checked += 8;
                let r = field(&mut seed);
                for row in &mut c.rows {
                    row.values = row
                        .values
                        .chunks(2)
                        .map(|values| {
                            let right = values.get(1).copied().unwrap_or(EMPTY);
                            std::array::from_fn(|i| values[0][i] * (F128::ONE + r) + right[i] * r)
                        })
                        .collect();
                }
                let axis = &mut c.weights[0].axes[0];
                *axis = axis
                    .chunks_exact(2)
                    .map(|values| values[0] * (F128::ONE + r) + values[1] * r)
                    .collect();
            }
        }
        checked
    }
}

mod kernels {
    use crate::word_affine;
    // The legacy transpose oracle does not inspect its optional native view.
    type WordInput = ();
    use donor::__generic as basis;
    use primitives::field::{F64, F128};
    const LOW: usize = 6;
    include!(env!("COMPONENT_PACK_UNIT_SOURCE"));

    fn next(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *seed
    }

    pub fn check_transpose_and_normalize() -> (usize, usize) {
        let mut transpose_checks = 0;
        let mut normalization_checks = 0;
        for width in [0usize, 1, 63, 64, 65, 127, 128, 129] {
            let parts: Vec<_> = [0usize, 1, 3, 63, 64, 65, 129]
                .into_iter()
                .enumerate()
                .map(|(component, n)| Part {
                    n,
                    input: vec![],
                    word_input: None,
                    component_packs: None,
                    channels: std::array::from_fn(|channel| {
                        if channel < 3 {
                            return vec![];
                        }
                        let rows = width.saturating_sub(channel - 3);
                        (0..rows)
                            .map(|row| {
                                let mut words = vec![u64::MAX; n.div_ceil(64)];
                                for invocation in 0..n {
                                    let value =
                                        (component * 7 + channel * 11 + row * 3 + invocation) % 5
                                            < 2;
                                    let mask = 1u64 << (invocation % 64);
                                    words[invocation / 64] = (words[invocation / 64] & !mask)
                                        | (u64::from(value) << (invocation % 64));
                                }
                                Values::Bits(words)
                            })
                            .collect()
                    }),
                })
                .collect();
            let packed = component_packs(&parts);
            let mut expected = Vec::new();
            for (component, part) in parts.iter().enumerate().filter(|(_, part)| part.n != 0) {
                for group in 0..width.div_ceil(64) {
                    let words: [Vec<u64>; 3] = std::array::from_fn(|operand| {
                        (0..part.n)
                            .map(|invocation| {
                                (0..64).fold(0u64, |word, lane| {
                                    let value = part.channels[3 + operand]
                                        .get(group * 64 + lane)
                                        .map_or(0, |row| {
                                            (row.bits()[invocation / 64] >> (invocation % 64)) & 1
                                        });
                                    word | (value << lane)
                                })
                            })
                            .collect()
                    });
                    if words
                        .iter()
                        .any(|operand| operand.iter().any(|&word| word != 0))
                    {
                        expected.push((component, group, words));
                    }
                }
            }
            assert_eq!(packed.len(), expected.len());
            for (actual, (component, row, words)) in packed.iter().zip(&expected) {
                assert_eq!((actual.component, actual.row), (*component, *row));
                assert_eq!(&actual.words, words);
                transpose_checks += actual.words.iter().map(Vec::len).sum::<usize>();
            }
            let weights: Vec<_> = (0..256).map(|i| F128::new(i + 3, i * 13 + 5)).collect();
            let scales = [F128::new(19, 23), F128::new(29, 31), F128::new(37, 41)];
            let rows: Vec<_> = packed
                .iter()
                .flat_map(|row| {
                    let scales = &scales;
                    (0..3).map(move |operand| {
                        (
                            F128::new(row.component as u64 + 1, row.row as u64 + 7)
                                * scales[operand],
                            row.words[operand].as_slice(),
                        )
                    })
                })
                .collect();
            let actual = normalize(&rows, &weights);
            for lane in 0..64 {
                let mut reference = F128::ZERO;
                for (component, part) in parts.iter().enumerate() {
                    for (operand, &scale) in scales.iter().enumerate() {
                        for (row, values) in part.channels[3 + operand]
                            .iter()
                            .enumerate()
                            .filter(|(row, _)| row % 64 == lane)
                        {
                            for (invocation, &weight) in weights.iter().enumerate().take(part.n) {
                                if values.bits()[invocation / 64] >> (invocation % 64) & 1 != 0 {
                                    reference +=
                                        F128::new(component as u64 + 1, (row / 64) as u64 + 7)
                                            * scale
                                            * weight;
                                }
                            }
                        }
                    }
                }
                assert_eq!(
                    actual[lane], reference,
                    "normalization at width {width}, lane {lane}"
                );
                normalization_checks += 1;
            }
        }
        let part = Part {
            n: 1,
            input: vec![],
            word_input: None,
            component_packs: None,
            channels: std::array::from_fn(|channel| {
                if channel < 3 {
                    vec![]
                } else {
                    vec![Values::Bits(vec![u64::MAX - 1]); 65]
                }
            }),
        };
        assert!(component_packs(&[part]).is_empty());
        (transpose_checks, normalization_checks)
    }

    // Evaluate the original affine map one bit at a time. No packed affine
    // evaluation, transpose or production Map::apply participates in this oracle.
    fn scalar_map(
        maps: &ComponentMaps,
        input: &[Column],
        operand: usize,
        row: usize,
        instance: usize,
    ) -> u64 {
        let Some(Map::Boolean { constant, columns }) = maps.channels[3 + operand].get(row) else {
            return 0;
        };
        columns.iter().fold(u64::from(*constant), |value, &column| {
            let bit = match input.get(column) {
                Some(Column::Bits(words)) => words
                    .get(instance / 64)
                    .map_or(0, |word| (word >> (instance % 64)) & 1),
                None => 0,
                _ => unreachable!(),
            };
            value ^ bit
        })
    }

    pub fn check_direct_and_normalize() -> (usize, usize) {
        let mut checked_words = 0;
        let mut checked_lanes = 0;
        let mut scratch = Vec::new();
        for width in [0usize, 1, 63, 64, 65, 127, 128, 129] {
            let mut sources = Vec::new();
            let mut packed = Vec::new();
            for (component, n) in [0usize, 1, 3, 63, 64, 65, 129, 4095, 4096, 4097, 4101, 4161]
                .into_iter()
                .enumerate()
            {
                let input: Vec<_> = (0..12)
                    .map(|column| {
                        let mut words = vec![u64::MAX; n.div_ceil(64)];
                        for instance in 0..n {
                            let value = (component * 7 + column * 11 + instance * 3) % 5 < 2;
                            let mask = 1 << (instance % 64);
                            words[instance / 64] = (words[instance / 64] & !mask)
                                | (u64::from(value) << (instance % 64));
                        }
                        if column % 5 == 0 {
                            words.pop();
                        }
                        Column::Bits(words)
                    })
                    .collect();
                let maps = ComponentMaps::from_channels(
                    std::array::from_fn(|channel| {
                        if !(3..6).contains(&channel) {
                            return vec![];
                        }
                        (0..width.saturating_sub(channel - 3))
                            .map(|row| Map::Boolean {
                                constant: (row + channel) % 7 == 0,
                                columns: match row % 6 {
                                    0 => vec![],
                                    1 => vec![0],
                                    2 => vec![1, 3, 5],
                                    3 => vec![2, 2],
                                    4 => vec![0, 2, 7, 19],
                                    _ => (0..12).collect(),
                                },
                            })
                            .collect()
                    }),
                    true,
                );
                for group in 0..if n == 0 { 0 } else { width.div_ceil(64) } {
                    let mut words: [Vec<u64>; 3] = std::array::from_fn(|_| vec![0; n]);
                    let [a, b, c] = &mut words;
                    for first in (0..n).step_by(64) {
                        let end = (first + 64).min(n);
                        maps.boolean_pack(
                            &input,
                            group * 64,
                            first,
                            &mut [&mut a[first..end], &mut b[first..end], &mut c[first..end]],
                        );
                    }
                    let mut batched: [Vec<u64>; 3] = std::array::from_fn(|_| vec![0; n]);
                    let [a, b, c] = &mut batched;
                    for first in (0..n).step_by(4096) {
                        let end = (first + 4096).min(n);
                        maps.boolean_pack_batched(
                            &input,
                            group * 64,
                            first,
                            &mut [&mut a[first..end], &mut b[first..end], &mut c[first..end]],
                            &mut scratch,
                        );
                    }
                    assert_eq!(
                        batched, words,
                        "batched versus original local pack, width {width}, count {n}, group {group}"
                    );
                    assert!(scratch.len() <= 4096, "scratch stays at most 32 KiB");
                    let native_words: Vec<u64> = (0..n)
                        .map(|instance| {
                            (0..input.len()).fold(0, |word, bit| {
                                let Column::Bits(values) = &input[bit] else {
                                    unreachable!()
                                };
                                word | (values
                                    .get(instance / 64)
                                    .map_or(0, |value| (value >> (instance % 64)) & 1)
                                    << bit)
                            })
                        })
                        .collect();
                    let mut word_packed: [Vec<u64>; 3] = std::array::from_fn(|_| vec![0; n]);
                    let [a, b, c] = &mut word_packed;
                    maps.word_boolean_pack(group * 64, 0, &mut [a, b, c], |word, instance| {
                        if word == 0 { native_words[instance] } else { 0 }
                    });
                    assert_eq!(
                        word_packed, words,
                        "whole-word plans versus original affine rows, width {width}, count {n}, group {group}"
                    );
                    let mut column_packed: [Vec<u64>; 3] =
                        std::array::from_fn(|_| vec![u64::MAX; n]);
                    let [a, b, c] = &mut column_packed;
                    maps.word_boolean_pack_columns(group * 64, 0, &mut [a, b, c], |word| {
                        if word == 0 {
                            native_words.as_slice()
                        } else {
                            &[]
                        }
                    });
                    assert_eq!(
                        column_packed, words,
                        "whole-column plan versus scalar native and original bit affine"
                    );
                    for operand in 0..3 {
                        for instance in 0..n {
                            let expected = (0..64).fold(0, |word, lane| {
                                word | (scalar_map(
                                    &maps,
                                    &input,
                                    operand,
                                    group * 64 + lane,
                                    instance,
                                ) << lane)
                            });
                            assert_eq!(
                                words[operand][instance], expected,
                                "direct map component {component}, group {group}, operand {operand}, instance {instance}"
                            );
                            checked_words += 1;
                        }
                    }
                    packed.push((component, group, words));
                }
                sources.push((maps, input, n));
            }
            let weights: Vec<_> = (0..8192).map(|i| F128::new(i + 3, i * 13 + 5)).collect();
            let scales = [F128::new(19, 23), F128::new(29, 31), F128::new(37, 41)];
            let rows: Vec<_> = packed
                .iter()
                .flat_map(|(component, group, words)| {
                    let scales = &scales;
                    (0..3).map(move |operand| {
                        (
                            F128::new(*component as u64 + 1, *group as u64 + 7) * scales[operand],
                            words[operand].as_slice(),
                        )
                    })
                })
                .collect();
            let actual = normalize(&rows, &weights);
            for lane in 0..64 {
                let mut reference = F128::ZERO;
                for (component, (maps, input, n)) in sources.iter().enumerate() {
                    for (operand, &scale) in scales.iter().enumerate() {
                        for row in (lane..maps.channels[3 + operand].len()).step_by(64) {
                            for (instance, &weight) in weights.iter().enumerate().take(*n) {
                                if scalar_map(maps, input, operand, row, instance) != 0 {
                                    reference +=
                                        F128::new(component as u64 + 1, (row / 64) as u64 + 7)
                                            * scale
                                            * weight;
                                }
                            }
                        }
                    }
                }
                assert_eq!(
                    actual[lane], reference,
                    "direct normalization width {width}, lane {lane}"
                );
                checked_lanes += 1;
            }
        }
        let maps = ComponentMaps::from_channels(
            std::array::from_fn(|channel| {
                if (3..6).contains(&channel) {
                    (0..64)
                        .map(|_| Map::Boolean {
                            constant: false,
                            columns: vec![0, 0],
                        })
                        .collect()
                } else {
                    vec![]
                }
            }),
            true,
        );
        let mut words = [[0u64; 3]; 3];
        let [a, b, c] = &mut words;
        maps.boolean_pack(&[Column::Bits(vec![u64::MAX])], 0, 0, &mut [a, b, c]);
        assert_eq!(words, [[0; 3]; 3], "zero residual skips writes");
        (checked_words, checked_lanes)
    }
    pub fn check_blocked_fold() -> usize {
        let mut seed = 11;
        let mut heavy_and_short = vec![1usize; 32];
        heavy_and_short.push(8193);
        let cases = [
            vec![],
            vec![0],
            vec![0usize, 1, 2, 63, 64, 65, 4095, 4096, 4101],
            vec![4101],
            vec![4096, 1],
            heavy_and_short,
        ];
        let mut checked = 0;
        for pattern in 0..3 {
            for lengths in &cases {
                let storage: Vec<[Vec<u64>; 3]> = lengths
                    .iter()
                    .copied()
                    .enumerate()
                    .map(|(row, length)| {
                        std::array::from_fn(|operand| {
                            (0..length.saturating_sub((operand + row) % 3))
                                .map(|position| match pattern {
                                    0 => next(&mut seed),
                                    1 => match operand {
                                        0 => u64::MAX,
                                        1 => 0,
                                        _ => {
                                            if position % 2 == 0 {
                                                0
                                            } else {
                                                u64::MAX
                                            }
                                        }
                                    },
                                    _ => {
                                        if operand == 1 {
                                            next(&mut seed)
                                        } else if (position + row + operand) % 2 == 0 {
                                            u64::MAX
                                        } else {
                                            0
                                        }
                                    }
                                })
                                .collect()
                        })
                    })
                    .collect();
                let rows: Vec<_> = storage
                    .iter()
                    .enumerate()
                    .map(|(row, words)| Operands {
                        component: row % 3,
                        row,
                        words: words.each_ref().map(Vec::as_slice),
                    })
                    .collect();
                let mu: Vec<_> = (0..64)
                    .map(|_| F128::new(next(&mut seed), next(&mut seed)))
                    .collect();
                let sum = mu.iter().copied().sum::<F128>();
                assert_ne!(sum, F128::ONE, "fold weights do not sum to one");
                assert_ne!(sum.to_limbs()[1], 0, "fold weights have nonbase sum");
                let expected: Vec<Vec<[F128; 3]>> = storage
                    .iter()
                    .map(|words| {
                        (0..words.iter().map(Vec::len).max().unwrap())
                            .map(|pack| {
                                std::array::from_fn(|operand| {
                                    let word = words[operand].get(pack).copied().unwrap_or(0);
                                    (0..64)
                                        .filter(|&bit| word >> bit & 1 != 0)
                                        .fold(F128::ZERO, |sum, bit| sum + mu[bit])
                                })
                            })
                            .collect()
                    })
                    .collect();
                assert_eq!(fold(&rows, &mu), expected, "direct fold pattern {pattern}");
                checked += expected.iter().map(Vec::len).sum::<usize>() * 3;
                for block in [1, 2, 3, 7, 64, 127, 4096, 8192] {
                    assert_eq!(fold_blocked(&rows, &mu, block), expected, "block {block}");
                    checked += expected.iter().map(Vec::len).sum::<usize>() * 3;
                }
            }
        }
        checked
    }
}

fn main() {
    parallel::set_num_threads(4);
    parallel::init();
    let (transpose_words, normalization_lanes) = kernels::check_transpose_and_normalize();
    let (direct_words, direct_normalization_lanes) = kernels::check_direct_and_normalize();
    let folded_values = kernels::check_blocked_fold();
    let cubic_coefficients = cubic_kernel::check();
    let factored_coefficients = cubic_kernel::check_factored();
    let (native_words, native_plans) = check_native_word_affine();
    let native_projections = check_native_word_projections();
    println!(
        "{}",
        json!({"scope":"exact source-extracted production kernels against independent scalar oracles; not timing", "legacy_transpose_operand_words_checked":transpose_words,"legacy_normalization_lanes_checked":normalization_lanes,"direct_affine_operand_words_checked":direct_words,"direct_normalization_lanes_checked":direct_normalization_lanes,"blocked_fold_field_values_checked":folded_values,"bounded_cubic_coefficients_checked":cubic_coefficients,"factored_cubic_coefficients_checked":factored_coefficients,"native_word_affine_words_checked":native_words,"native_word_affine_plans_checked":native_plans,"native_word_projection_values_checked":native_projections,"workers":parallel::num_threads()})
    );
}
