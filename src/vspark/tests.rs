use super::*;
use crate::{E, K};

fn term(matrix: MatrixId, source: usize, target: usize) -> Term {
    Term {
        matrix,
        source,
        target,
    }
}

fn sum(rows: usize, cols: usize, terms: Vec<Term>) -> Matrix {
    Matrix::Sum { rows, cols, terms }
}

fn binary(rows: usize, cols: usize, entries: &[u16]) -> Matrix {
    Matrix::Binary {
        rows,
        cols,
        entries: entries.into(),
    }
}

#[test]
fn nested_rectangles_use_relative_offsets_and_xor_overlaps() {
    let mut d = Dictionary::default();
    let leaf = d.intern(binary(3, 2, &[0, 2, 64, 65]));
    assert_eq!(leaf, d.intern(binary(3, 2, &[0, 2, 64, 65])));
    let block = d.intern(sum(6, 4, vec![term(leaf, 1, 2)]));
    let root = d.intern(sum(70, 67, vec![term(block, 62, 61), term(leaf, 64, 64)]));
    let mut columns = vec![vec![0, 0]; 67];
    columns[63] = vec![1 << 63, 2];
    columns[64] = vec![1 << 63, 1 ^ 5];
    columns[65] = vec![0, 3];
    assert_eq!(d.expand(root), columns);
    for bits in 0..8 {
        let mut expected = [0, 0];
        for i in 0..3 {
            if bits & (1 << i) != 0 {
                expected[0] ^= columns[63 + i][0];
                expected[1] ^= columns[63 + i][1];
            }
        }
        assert_eq!(d.evaluate(root, &[bits << 63, bits >> 1]), expected);
    }
    let map = d.affine(root, vec![19, 39]);
    assert_eq!(d.evaluate_affine(&map, &[0, 1]), [19 ^ (1 << 63), 39 ^ 4]);
}

#[test]
fn empty_and_cancelled_maps() {
    let mut d = Dictionary::default();
    let empty = d.intern(sum(0, 0, vec![]));
    assert!(d.evaluate(empty, &[]).is_empty());
    let zero = d.intern(sum(65, 0, vec![]));
    assert_eq!(
        d.evaluate_affine(&d.affine(zero, vec![42, 1]), &[]),
        [42, 1]
    );
    let identity = d.intern(Matrix::MulPower(0));
    let t = term(identity, 0, 0);
    let cancelled = d.intern(sum(64, 64, vec![t, t]));
    assert_eq!(d.evaluate(cancelled, &[u64::MAX]), [0]);
    assert_eq!(d.expand(cancelled), vec![vec![0]; 64]);
}

#[test]
fn unaligned_full_words_match_the_base_field() {
    let mut d = Dictionary::default();
    let x = 0x8040_193a_258e_78a3;
    for k in 0..64 {
        let power = d.intern(Matrix::MulPower(k));
        let shifted = d.intern(sum(127, 65, vec![term(power, 1, 63)]));
        let y = (K(x) * K(1 << k)).0;
        assert_eq!(d.evaluate(shifted, &[x << 1, x >> 63]), [y << 63, y >> 1]);
        let cols = d.expand(shifted);
        let mut result = [0, 0];
        for j in 0..64 {
            if x & (1 << j) != 0 {
                result[0] ^= cols[1 + j][0];
                result[1] ^= cols[1 + j][1];
            }
        }
        assert_eq!(result, [y << 63, y >> 1]);
    }
}

#[test]
fn four_base_field_blocks_match_extension_multiplication() {
    let mut d = Dictionary::default();
    let a = E::new(0x8017, 0xf100_0000_ea32_6419);
    // In E, Y² = 1 + X Y. The lower right block scales by a0 + X a1.
    let mut scale = |c: u64| {
        let terms = (0..64)
            .filter(|k| c & (1 << k) != 0)
            .map(|k| term(d.intern(Matrix::MulPower(k)), 0, 0))
            .collect();
        d.intern(sum(64, 64, terms))
    };
    let p = scale(a.c0);
    let q = scale(a.c1);
    let r = scale(a.c0 ^ (K(2) * K(a.c1)).0);
    let m = d.intern(sum(
        128,
        128,
        vec![
            term(p, 0, 0),
            term(q, 64, 0),
            term(q, 0, 64),
            term(r, 64, 64),
        ],
    ));
    for (j, col) in d.expand(m).iter().enumerate() {
        let basis = 1u128 << j;
        let y = a * E::new(basis as u64, (basis >> 64) as u64);
        assert_eq!(col, &[y.c0, y.c1]);
    }
    let x = E::new(0xab81, u64::MAX);
    let y = a * x;
    assert_eq!(d.evaluate(m, &[x.c0, x.c1]), [y.c0, y.c1]);
}

#[test]
fn invalid_shapes_bounds_and_padding_are_rejected() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let mut d = Dictionary::default();
    let m = d.intern(binary(3, 2, &[0, 65]));
    let foreign = Dictionary::default().intern(binary(3, 2, &[0, 65]));
    for invalid in [
        binary(65, 1, &[]),
        binary(1, 65, &[]),
        binary(3, 2, &[3]),
        binary(3, 2, &[128]),
        binary(64, 64, &[4096]),
        binary(3, 2, &[0, 0]),
        binary(3, 2, &[65, 0]),
        Matrix::MulPower(64),
        sum(3, 2, vec![term(m, 1, 0)]),
        sum(3, 2, vec![term(m, 0, 1)]),
        sum(3, 2, vec![term(m, usize::MAX, 0)]),
        sum(3, 2, vec![term(m, 0, usize::MAX)]),
        sum(3, 2, vec![term(foreign, 0, 0)]),
    ] {
        assert!(catch_unwind(AssertUnwindSafe(|| d.intern(invalid))).is_err());
    }
    for words in [vec![], vec![8], vec![0, 0]] {
        assert!(catch_unwind(|| d.evaluate(m, &words)).is_err());
        assert!(catch_unwind(|| d.affine(m, words)).is_err());
    }
    assert_eq!(d.evaluate(m, &[3]), [3]);
}

#[test]
fn sparse_coordinates_preserve_shape_and_extreme_bits() {
    let mut d = Dictionary::default();
    let corner = d.intern(binary(64, 64, &[0, 63, 4095]));
    assert_eq!(d.evaluate(corner, &[1]), [1 | (1 << 63)]);
    assert_eq!(d.evaluate(corner, &[1 | (1 << 63)]), [1]);
    let columns = d.expand(corner);
    assert_eq!(columns[63], [1 << 63]);
    assert!(columns[1..63].iter().all(|c| c == &[0]));
    let row = d.intern(binary(1, 64, &[0]));
    assert_ne!(row, d.intern(binary(1, 1, &[0])));
    assert_eq!(d.expand(row).len(), 64);
    let empty = d.intern(binary(3, 17, &[]));
    assert_eq!(d.evaluate(empty, &[0x1ffff]), [0]);
    assert_eq!(d.expand(empty), vec![vec![0]; 17]);
}

#[test]
fn openings_match_expansion_with_carries_and_overlaps() {
    use crate::transcript::eq_kernel;
    let mut d = Dictionary::default();
    let leaf = d.intern(binary(3, 2, &[0, 2, 64, 65]));
    let block = d.intern(sum(6, 4, vec![term(leaf, 1, 2)]));
    let root = d.intern(sum(
        70,
        67,
        vec![
            term(block, 62, 61),
            term(leaf, 64, 64),
            term(leaf, 3, 1),
            term(leaf, 3, 1),
            term(block, 5, 7),
        ],
    ));
    let mut cases = vec![
        root,
        d.intern(binary(1, 1, &[0])),
        d.intern(sum(0, 5, vec![])),
    ];
    for k in [0, 1, 17, 63] {
        let power = d.intern(Matrix::MulPower(k));
        cases.push(d.intern(sum(130, 133, vec![term(power, 0, 0), term(power, 69, 66)])));
    }
    for id in cases {
        let (rows, cols) = d.get(id).dimensions();
        let bits = |n: usize| n.next_power_of_two().ilog2() as usize;
        let dim = bits(rows) + bits(cols);
        let expanded = d.expand(id);
        for point in [
            vec![E::ZERO; dim],
            vec![E::ONE; dim],
            (0..dim as u64).map(|i| E::new(i & 1, 0)).collect(),
            (0..dim as u64)
                .map(|i| E::new(13 * i + 4, 77 * i + 2))
                .collect(),
        ] {
            let (row, col) = point.split_at(bits(rows));
            let (a, x) = (eq_kernel(row), eq_kernel(col));
            let mut expected = E::ZERO;
            for (j, column) in expanded.iter().enumerate() {
                for i in 0..rows {
                    if column[i / 64] >> (i % 64) & 1 != 0 {
                        expected += a[i] * x[j];
                    }
                }
            }
            for chunk in [1, 3, 8, 16] {
                let v = d.opening(id, chunk).unwrap();
                assert_eq!(v.evaluate(&point).unwrap(), expected);
                assert!(v.evaluate(&vec![E::ZERO; dim + 1]).is_err());
            }
        }
    }
    assert!(d.opening(root, 0).is_err());
    assert!(d.opening(root, 17).is_err());
}

#[test]
fn openings_share_repeated_aligned_children() {
    let mut d = Dictionary::default();
    let mut id = d.intern(binary(1, 1, &[0]));
    for i in 0..24 {
        let n = 1usize << i;
        id = d.intern(sum(2 * n, 2 * n, vec![term(id, 0, 0), term(id, n, n)]));
    }
    let v = d.opening(id, 4).unwrap();
    // A diagonal of 2^24 nonzeros only needs two placements per level.
    assert!(v.stats().arena_elements < 500);
    let point: Vec<_> = (0..48).map(|i| E::new(i * 3, i * i + 4)).collect();
    assert_eq!(
        v.evaluate(&point).unwrap(),
        crate::transcript::eq_eval(&point[..24], &point[24..])
    );
}

#[test]
fn deeply_nested_openings_use_an_explicit_stack() {
    let mut d = Dictionary::default();
    let mut id = d.intern(binary(1, 1, &[0]));
    for _ in 0..10000 {
        id = d.intern(sum(1, 1, vec![term(id, 0, 0)]));
    }
    let v = d.opening(id, 3).unwrap();
    assert_eq!(v.evaluate(&[]).unwrap(), E::ONE);
}
