//! Independent small dense oracle for the compact repeated-map description.
//! No protocol, succinct-verifier or timing claim is made by this executable.
#[cfg(feature = "prover")]
use primitives::field::F128;
use rcs::{
    description::FieldAffine,
    word_chiplets::repeated_map::{RepeatedBlock, RepeatedMap},
    E,
};
use serde_json::json;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

#[cfg(feature = "prover")]
fn scalar(x: E) -> F128 {
    F128::new(x.c0, x.c1)
}
#[cfg(feature = "prover")]
fn portable(x: F128) -> E {
    E::new(x.c0, x.c1)
}
fn coeff(x: [u64; 2]) -> E {
    E::new(x[0], x[1])
}
fn eq(point: &[E], index: u64) -> E {
    point
        .iter()
        .enumerate()
        .map(|(bit, &x)| if index >> bit & 1 == 0 { E::ONE + x } else { x })
        .product()
}
fn row(c: [u64; 2], terms: &[(u32, [u64; 2])]) -> FieldAffine {
    FieldAffine {
        constant: c,
        terms: terms.to_vec(),
    }
}
fn example() -> RepeatedMap {
    RepeatedMap {
        source_len: 29,
        target_len: 31,
        blocks: vec![
            RepeatedBlock {
                source_offset: 2,
                source_visit_stride: 5,
                source_width: 4,
                target_offset: 1,
                target_visit_stride: 1,
                target_row_stride: 6,
                visits: 4,
                rows: vec![
                    row([7, 11], &[(0, [5, 3]), (3, [0x100, 0])]),
                    row([0, 0], &[(1, [19, 23]), (2, [0, 29])]),
                    row([31, 37], &[(0, [41, 43])]),
                ],
            },
            RepeatedBlock {
                source_offset: 0,
                source_visit_stride: 3,
                source_width: 3,
                target_offset: 3,
                target_visit_stride: 2,
                target_row_stride: 1,
                visits: 5,
                rows: vec![
                    row([47, 53], &[(0, [59, 61]), (2, [67, 0])]),
                    row([71, 0], &[(1, [73, 79])]),
                ],
            },
            RepeatedBlock {
                source_offset: 0,
                source_visit_stride: 0,
                source_width: 0,
                target_offset: 10,
                target_visit_stride: 0,
                target_row_stride: 0,
                visits: 3,
                rows: vec![row([83, 89], &[]), row([97, 101], &[])],
            },
            RepeatedBlock {
                source_offset: 29,
                source_visit_stride: u64::MAX,
                source_width: 19,
                target_offset: 31,
                target_visit_stride: u64::MAX,
                target_row_stride: u64::MAX,
                visits: 0,
                rows: vec![row([103, 107], &[(18, [109, 113])])],
            },
        ],
    }
}

// Deliberately expand only this tiny reference into an ordinary dense matrix.
// Its construction uses direct triples rather than any implementation helper.
fn dense(map: &RepeatedMap) -> (Vec<Vec<E>>, Vec<E>) {
    let mut matrix = vec![vec![E::ZERO; map.source_len as usize]; map.target_len as usize];
    let mut constants = vec![E::ZERO; map.target_len as usize];
    for block in &map.blocks {
        for t in 0..block.visits {
            for (a, base) in block.rows.iter().enumerate() {
                let target = block.target_offset
                    + t as u64 * block.target_visit_stride
                    + a as u64 * block.target_row_stride;
                constants[target as usize] += coeff(base.constant);
                for &(b, value) in &base.terms {
                    let source =
                        block.source_offset + t as u64 * block.source_visit_stride + b as u64;
                    matrix[target as usize][source as usize] += coeff(value);
                }
            }
        }
    }
    (matrix, constants)
}
fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}
fn random(seed: &mut u64) -> E {
    E::new(next(seed), next(seed))
}
fn paired_k(map: &RepeatedMap) -> RepeatedMap {
    // Explicit two-K-row representation of each full-E output. This is valid
    // for K-valued inputs; it is not a low-limb cast of the E result.
    let blocks = map
        .blocks
        .iter()
        .filter(|block| block.visits != 0)
        .flat_map(|block| {
            block
                .rows
                .iter()
                .enumerate()
                .map(move |(a, base)| RepeatedBlock {
                    source_offset: block.source_offset,
                    source_visit_stride: block.source_visit_stride,
                    source_width: block.source_width,
                    target_offset: 2 * (block.target_offset + a as u64 * block.target_row_stride),
                    target_visit_stride: 2 * block.target_visit_stride,
                    target_row_stride: 1,
                    visits: block.visits,
                    rows: (0..2)
                        .map(|limb| {
                            row(
                                [base.constant[limb], 0],
                                &base
                                    .terms
                                    .iter()
                                    .filter_map(|&(column, c)| {
                                        (c[limb] != 0).then_some((column, [c[limb], 0]))
                                    })
                                    .collect::<Vec<_>>(),
                            )
                        })
                        .collect(),
                })
        })
        .collect();
    RepeatedMap {
        source_len: map.source_len,
        target_len: 2 * map.target_len,
        blocks,
    }
}
fn segment_boundary_controls() -> Outcome<usize> {
    let map = RepeatedMap {
        source_len: 12,
        target_len: 15,
        blocks: vec![
            RepeatedBlock {
                source_offset: 0,
                source_visit_stride: 3,
                source_width: 3,
                target_offset: 1,
                target_visit_stride: 1,
                target_row_stride: 5,
                visits: 4,
                rows: vec![
                    row([0, 0], &[(0, [1, 0])]),
                    row([1, 0], &[(1, [1 << 63, 0]), (2, [1, 0])]),
                    row([0, 0], &[]),
                ],
            },
            // Two equal writes cancel at the same address; no de-duplication.
            RepeatedBlock {
                source_offset: 2,
                source_visit_stride: 0,
                source_width: 1,
                target_offset: 0,
                target_visit_stride: 0,
                target_row_stride: 0,
                visits: 2,
                rows: vec![row([7, 0], &[(0, [1, 0])])],
            },
            // Dead rows still validate but never look up a one-past-end segment.
            RepeatedBlock {
                source_offset: 12,
                source_visit_stride: 0,
                source_width: 0,
                target_offset: 15,
                target_visit_stride: 0,
                target_row_stride: 0,
                visits: 0,
                rows: vec![row([1, 0], &[])],
            },
        ],
    };
    let prepared = map.prepare()?;
    let k = prepared.as_k()?;
    let (matrix, constants) = dense(&map);
    let words = (0..12)
        .map(|i| 0xfedcba9876543211u64.wrapping_mul(i + 1))
        .collect::<Vec<_>>();
    let expected = matrix
        .iter()
        .zip(&constants)
        .map(|(row, &c)| {
            c + row
                .iter()
                .zip(&words)
                .map(|(&m, &w)| m * rcs::K(w))
                .sum::<E>()
        })
        .collect::<Vec<_>>();
    let cuts = vec![
        vec![0, 15, 0],
        vec![1, 4, 0, 5, 5],
        vec![0, 2, 0, 1, 4, 0, 8],
        vec![1; 15],
        vec![15, 0, 0],
    ];
    for lengths in &cuts {
        let mut segments = lengths
            .iter()
            .map(|&n| vec![u64::MAX; n])
            .collect::<Vec<_>>();
        k.apply_words_into_segments(
            &words,
            &mut segments
                .iter_mut()
                .map(Vec::as_mut_slice)
                .collect::<Vec<_>>(),
        )?;
        assert_eq!(
            segments
                .concat()
                .into_iter()
                .map(|w| E::new(w, 0))
                .collect::<Vec<_>>(),
            expected
        );
    }
    // Full-E data with K coefficients exercise unit/base scaling, including
    // nonzero high limbs. Its transpose is checked against the dense oracle.
    let source = words
        .iter()
        .map(|&w| E::new(w, w.rotate_left(17)))
        .collect::<Vec<_>>();
    assert_eq!(
        prepared.apply(&source)?,
        matrix
            .iter()
            .zip(&constants)
            .map(|(row, &c)| c + row.iter().zip(&source).map(|(&m, &w)| m * w).sum::<E>())
            .collect::<Vec<_>>()
    );
    let weights = (0..15)
        .map(|i| E::new(13 * i + 7, 17 * i + 9))
        .collect::<Vec<_>>();
    let pulled = prepared.adjoint(&weights)?;
    assert_eq!(
        pulled.words,
        (0..12)
            .map(|b| matrix
                .iter()
                .zip(&weights)
                .map(|(row, &w)| row[b] * w)
                .sum::<E>())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        pulled.constant,
        constants
            .iter()
            .zip(&weights)
            .map(|(&c, &w)| c * w)
            .sum::<E>()
    );
    #[cfg(feature = "prover")]
    {
        let native =
            prepared.adjoint_native(&weights.iter().copied().map(scalar).collect::<Vec<_>>())?;
        assert_eq!(
            native.words.into_iter().map(portable).collect::<Vec<_>>(),
            pulled.words
        );
        assert_eq!(portable(native.constant), pulled.constant);
        assert_eq!(
            prepared
                .apply_native(&source.iter().copied().map(scalar).collect::<Vec<_>>())?
                .into_iter()
                .map(portable)
                .collect::<Vec<_>>(),
            prepared.apply(&source)?
        );
    }
    Ok(cuts.len())
}
fn main() -> Outcome<()> {
    let segment_boundaries = segment_boundary_controls()?;
    let mut seed = 0x7265706561746564u64;
    let map = example();
    let prepared = map.prepare()?;
    assert!(prepared.as_k().is_err());
    let (matrix, constants) = dense(&map);
    let mut counts = [0usize; 5];
    for _ in 0..12 {
        let source = (0..map.source_len)
            .map(|_| random(&mut seed))
            .collect::<Vec<_>>();
        let expected = matrix
            .iter()
            .zip(&constants)
            .map(|(row, &c)| c + row.iter().zip(&source).map(|(&m, &w)| m * w).sum::<E>())
            .collect::<Vec<_>>();
        assert_eq!(prepared.apply(&source)?, expected);
        #[cfg(feature = "prover")]
        assert_eq!(
            prepared
                .apply_native(&source.iter().copied().map(scalar).collect::<Vec<_>>())?
                .into_iter()
                .map(portable)
                .collect::<Vec<_>>(),
            expected
        );
        counts[0] += 1;
        let weights = (0..map.target_len)
            .map(|_| random(&mut seed))
            .collect::<Vec<_>>();
        let adjoint = prepared.adjoint(&weights)?;
        #[cfg(feature = "prover")]
        {
            let native = prepared
                .adjoint_native(&weights.iter().copied().map(scalar).collect::<Vec<_>>())?;
            assert_eq!(
                native.words.into_iter().map(portable).collect::<Vec<_>>(),
                adjoint.words
            );
            assert_eq!(portable(native.constant), adjoint.constant);
        }
        for b in 0..map.source_len as usize {
            assert_eq!(
                adjoint.words[b],
                matrix
                    .iter()
                    .zip(&weights)
                    .map(|(row, &weight)| row[b] * weight)
                    .sum::<E>()
            );
        }
        let left = expected
            .iter()
            .zip(&weights)
            .map(|(&x, &y)| x * y)
            .sum::<E>();
        let right = adjoint.constant
            + adjoint
                .words
                .iter()
                .zip(&source)
                .map(|(&x, &y)| x * y)
                .sum::<E>();
        assert_eq!(left, right);
        counts[1] += 1;
        let r = (0..5).map(|_| random(&mut seed)).collect::<Vec<_>>();
        let c = (0..5).map(|_| random(&mut seed)).collect::<Vec<_>>();
        let expected = matrix
            .iter()
            .enumerate()
            .map(|(a, row)| {
                eq(&r, a as u64)
                    * row
                        .iter()
                        .enumerate()
                        .map(|(b, &value)| value * eq(&c, b as u64))
                        .sum::<E>()
            })
            .sum::<E>();
        let affine = constants
            .iter()
            .enumerate()
            .map(|(a, &value)| value * eq(&r, a as u64))
            .sum::<E>();
        let actual = prepared.evaluate_mle(&r, &c)?;
        assert_eq!((actual.matrix, actual.affine), (expected, affine));
        #[cfg(feature = "prover")]
        {
            let native = prepared.evaluate_mle_native(
                &r.iter().copied().map(scalar).collect::<Vec<_>>(),
                &c.iter().copied().map(scalar).collect::<Vec<_>>(),
            )?;
            assert_eq!(
                (portable(native.matrix), portable(native.affine)),
                (expected, affine)
            );
        }
        counts[2] += 1;
        let words = (0..map.source_len)
            .map(|_| next(&mut seed))
            .collect::<Vec<_>>();
        let exact = prepared.apply(&words.iter().map(|&x| E::new(x, 0)).collect::<Vec<_>>())?;
        let split = paired_k(&map);
        let split_prepared = split.prepare()?;
        let k = split_prepared.as_k()?;
        let result = k.apply_words(&words)?;
        let mut segmented = [
            vec![],
            vec![u64::MAX; 3],
            vec![u64::MAX; 5],
            vec![],
            vec![u64::MAX; 54],
        ];
        k.apply_words_into_segments(
            &words,
            &mut segmented
                .iter_mut()
                .map(Vec::as_mut_slice)
                .collect::<Vec<_>>(),
        )?;
        assert_eq!(segmented.concat(), result);
        assert_eq!(
            result
                .chunks_exact(2)
                .map(|pair| E::new(pair[0], pair[1]))
                .collect::<Vec<_>>(),
            exact
        );
        counts[3] += 1;
    }
    for (a, b) in [(0, 0), (1, 2), (3, 7), (10, 4), (30, 28), (9, 6)] {
        let r = (0..5)
            .map(|i| if a >> i & 1 == 0 { E::ZERO } else { E::ONE })
            .collect::<Vec<_>>();
        let c = (0..5)
            .map(|i| if b >> i & 1 == 0 { E::ZERO } else { E::ONE })
            .collect::<Vec<_>>();
        let value = prepared.evaluate_mle(&r, &c)?;
        assert_eq!(value.matrix, matrix[a][b]);
        assert_eq!(value.affine, constants[a]);
        counts[4] += 1;
    }
    let huge = RepeatedMap {
        source_len: (1 << 63) + 11,
        target_len: (1 << 62) + 17,
        blocks: vec![RepeatedBlock {
            source_offset: (1 << 63) + 3,
            source_visit_stride: 2,
            source_width: 1,
            target_offset: (1 << 62) + 5,
            target_visit_stride: 3,
            target_row_stride: 0,
            visits: 3,
            rows: vec![row([13, 17], &[(0, [5, 9])])],
        }],
    };
    let r = (0..63).map(|_| random(&mut seed)).collect::<Vec<_>>();
    let c = (0..64).map(|_| random(&mut seed)).collect::<Vec<_>>();
    let value = huge.evaluate_mle(&r, &c)?;
    assert_eq!(
        value.matrix,
        (0..3)
            .map(|t| eq(&r, (1 << 62) + 5 + 3 * t) * eq(&c, (1 << 63) + 3 + 2 * t) * E::new(5, 9))
            .sum::<E>()
    );
    assert_eq!(
        value.affine,
        (0..3)
            .map(|t| eq(&r, (1 << 62) + 5 + 3 * t) * E::new(13, 17))
            .sum::<E>()
    );
    assert!(huge.evaluate_mle(&r, &c[..63]).is_err());
    let empty = RepeatedMap::default();
    assert!(empty.apply_words(&[])?.is_empty());
    assert!(empty.adjoint(&[])?.words.is_empty());
    assert_eq!(empty.evaluate_mle(&[], &[])?.matrix, E::ZERO);
    let mut invalid = vec![];
    let mut bad = map.clone();
    bad.blocks[0].rows[0].terms[0].0 = 4;
    invalid.push(bad);
    let mut bad = map.clone();
    bad.blocks[3].rows[0].terms[0].0 = 19;
    invalid.push(bad); // dead rows still checked
    let mut bad = map.clone();
    bad.blocks[0].rows[0].terms[0].1 = [0, 0];
    invalid.push(bad);
    let mut bad = map.clone();
    bad.blocks[0].rows[0].terms.reverse();
    invalid.push(bad);
    let mut bad = map.clone();
    bad.blocks[0].source_offset = u64::MAX;
    invalid.push(bad);
    let mut bad = map.clone();
    bad.blocks[0].source_visit_stride = u64::MAX;
    invalid.push(bad);
    let mut bad = map.clone();
    bad.blocks[0].target_row_stride = u64::MAX;
    invalid.push(bad);
    let mut bad = map.clone();
    bad.blocks[0].target_visit_stride = u64::MAX;
    invalid.push(bad);
    let mut bad = map.clone();
    bad.target_len = 16;
    invalid.push(bad);
    let mut bad = map.clone();
    bad.source_len = 20;
    invalid.push(bad);
    let mut bad = map.clone();
    bad.blocks[2].source_visit_stride = u64::MAX;
    invalid.push(bad); // zero-width base arithmetic
    for bad in &invalid {
        assert!(bad.prepare().is_err());
    }
    assert!(prepared.apply(&[]).is_err());
    assert!(prepared.adjoint(&[]).is_err());
    assert!(prepared.evaluate_mle(&[], &[]).is_err());
    println!(
        "{}",
        json!({"scope":"Exact compact repeated-map algebra, not a protocol or performance result",
        "dense_apply_and_native_parity":counts[0],"dense_adjoint_and_native_parity":counts[1],"off_cube_MLE_and_native_parity":counts[2],
        "full_E_to_exact_two_K_row_checks":counts[3],"Boolean_coordinate_MLE_checks":counts[4],"sparse_high_address_MLE_checks":1,
        "segment_boundary_unit_zero_nonunit_cases":segment_boundaries,"invalid_description_rejections":invalid.len(),"full_E_K_cast_rejected":true,"empty_map_checked":true})
    );
    Ok(())
}
