//! Independent interval equality/Phi oracle. No proof or performance claim.
#[path = "../../src/word_chiplets/weight_table.rs"]
mod equality;
use rcs::{
    E,
    word_chiplets::{
        bit_bridge::{MAP_CHALLENGES, RingMap},
        functional::Rank1Term,
        tiling::ChipletId,
    },
};
use serde_json::json;
use std::collections::BTreeSet;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}
fn random(seed: &mut u64) -> E {
    E::new(next(seed), next(seed))
}
fn eq(point: &[E], address: usize) -> E {
    point
        .iter()
        .enumerate()
        .map(|(bit, &r)| {
            if address >> bit & 1 == 0 {
                E::ONE + r
            } else {
                r
            }
        })
        .product()
}
fn ranges(size: usize, seed: &mut u64) -> BTreeSet<(usize, usize)> {
    let mut out = BTreeSet::from([
        (0, 0),
        (size, 0),
        (0, size),
        (0, 1),
        (size - 1, 1),
        (size / 2, size - size / 2),
    ]);
    if size > 1 {
        out.extend([(1, size - 1), (size / 2 - 1, 2)]);
    }
    if size > 8 {
        out.extend([(3, 5), (size - 7, 5)]);
    }
    for _ in 0..6 {
        let start = next(seed) as usize % (size + 1);
        let length = next(seed) as usize % (size - start + 1);
        out.insert((start, length));
    }
    out
}
fn main() -> Outcome<()> {
    let mut seed = 0x66756e6374696f6eu64;
    let maps = [
        RingMap::from_challenges([E::ZERO; MAP_CHALLENGES]),
        RingMap::from_challenges([E::ONE; MAP_CHALLENGES]),
        RingMap::from_challenges(std::array::from_fn(|i| {
            if i % 2 == 0 { E::ZERO } else { E::ONE }
        })),
        RingMap::from_challenges(std::array::from_fn(|_| random(&mut seed))),
    ];
    let scales = [E::ZERO, E::ONE, E::new(0, 1), random(&mut seed)];
    let (mut equality_cases, mut point_cases, mut additive_cases, mut chunk_cases) = (0, 0, 0, 0);
    for bits in 0..=9 {
        let size = 1usize << bits;
        for pattern in 0..4 {
            let point = (0..bits)
                .map(|i| match pattern {
                    0 => E::ZERO,
                    1 => E::ONE,
                    2 => {
                        if i % 2 == 0 {
                            E::ZERO
                        } else {
                            E::ONE
                        }
                    }
                    _ => random(&mut seed),
                })
                .collect::<Vec<_>>();
            let ranges = ranges(size, &mut seed);
            for scale in scales {
                let term = Rank1Term {
                    chiplet: ChipletId(0),
                    port: 0,
                    scale,
                    point: point.clone(),
                };
                for &(start, length) in &ranges {
                    let expected = (start..start + length)
                        .map(|i| scale * eq(&point, i))
                        .collect::<Vec<_>>();
                    assert_eq!(
                        equality::scaled_eq_range(&point, start, length, scale),
                        Some(expected.clone())
                    );
                    assert_eq!(
                        equality::scaled_eq_range_sum(&point, start, length, scale),
                        Some(expected.iter().copied().sum())
                    );
                    let mut scratch = vec![E::new(71, 73); length + 2];
                    equality::scaled_eq_range_into(
                        &point,
                        start,
                        &mut scratch[1..length + 1],
                        scale,
                    )
                    .unwrap();
                    assert_eq!(&scratch[1..length + 1], &expected);
                    assert_eq!(scratch[0], E::new(71, 73));
                    assert_eq!(scratch[length + 1], E::new(71, 73));
                    assert_eq!(term.weights_range(start, length)?, expected);
                    assert_eq!(
                        term.sum_range(start, length)?,
                        expected.iter().copied().sum()
                    );
                    term.weights_range_into(start, &mut scratch[1..length + 1])?;
                    assert_eq!(&scratch[1..length + 1], &expected);
                    assert_eq!(&term.weights_prefix(start + length)?[start..], &expected);
                    equality_cases += 1;
                    point_cases += 1;
                    for map in &maps {
                        let functional = map.word_functional(point.clone(), scale).unwrap();
                        let expected = (start..start + length)
                            .map(|i| map.apply(scale * eq(&point, i)))
                            .collect::<Vec<_>>();
                        assert_eq!(functional.weights_range(start, length).unwrap(), expected);
                        assert_eq!(
                            functional.sum_range(start, length).unwrap(),
                            expected.iter().copied().sum()
                        );
                        let mut scratch = vec![E::new(79, 83); length + 2];
                        functional
                            .weights_range_into(start, &mut scratch[1..length + 1])
                            .unwrap();
                        assert_eq!(&scratch[1..length + 1], &expected);
                        assert_eq!(scratch[0], E::new(79, 83));
                        assert_eq!(scratch[length + 1], E::new(79, 83));
                        assert_eq!(
                            &functional.weights_prefix(start + length).unwrap()[start..],
                            &expected
                        );
                        let beta = E::new(89, 97);
                        let constant = rcs::K(0x123456789abcdef);
                        assert_eq!(
                            expected
                                .iter()
                                .map(|&weight| beta * weight * constant)
                                .sum::<E>(),
                            beta * functional.sum_range(start, length).unwrap() * constant
                        );
                        additive_cases += 1;
                    }
                }
                let functional = maps[3].word_functional(point.clone(), scale).unwrap();
                let mut combined = vec![];
                let mut sum = E::ZERO;
                let mut start = 0;
                while start < size {
                    let length = (1 + start % 7).min(size - start);
                    combined.extend(functional.weights_range(start, length).unwrap());
                    sum += functional.sum_range(start, length).unwrap();
                    start += length;
                }
                assert_eq!(combined, functional.weights_prefix(size).unwrap());
                assert_eq!(sum, maps[3].apply(scale));
                assert_eq!(term.sum_range(0, size)?, scale);
                chunk_cases += 1;
            }
        }
    }
    // Short intervals at huge addresses must not allocate their prefixes.
    let bits = usize::BITS as usize - 1;
    let point = (0..bits).map(|_| random(&mut seed)).collect::<Vec<_>>();
    let scale = E::new(101, 103);
    let start = (1usize << (bits - 1)) + 17;
    let term = Rank1Term {
        chiplet: ChipletId(0),
        port: 0,
        scale,
        point: point.clone(),
    };
    let functional = maps[3].word_functional(point.clone(), scale).unwrap();
    let expected = (start..start + 7)
        .map(|i| scale * eq(&point, i))
        .collect::<Vec<_>>();
    assert_eq!(term.weights_range(start, 7)?, expected);
    assert_eq!(term.sum_range(start, 7)?, expected.iter().copied().sum());
    let expected = expected
        .into_iter()
        .map(|value| maps[3].apply(value))
        .collect::<Vec<_>>();
    assert_eq!(functional.weights_range(start, 7).unwrap(), expected);
    assert_eq!(
        functional.sum_range(start, 7).unwrap(),
        expected.iter().copied().sum()
    );
    assert_eq!(
        functional.sum_range(0, 1usize << bits).unwrap(),
        maps[3].apply(scale)
    );
    let full_point = (0..usize::BITS)
        .map(|_| random(&mut seed))
        .collect::<Vec<_>>();
    let start = usize::MAX - 8;
    let expected = (start..start + 8)
        .map(|i| scale * eq(&full_point, i))
        .collect::<Vec<_>>();
    assert_eq!(
        equality::scaled_eq_range(&full_point, start, 8, scale),
        Some(expected.clone())
    );
    assert_eq!(
        equality::scaled_eq_range_sum(&full_point, start, 8, scale),
        Some(expected.iter().copied().sum())
    );
    let mut invalid_cases = 0;
    for (point, start, length) in [
        (vec![], 2, 0),
        (vec![], 1, 1),
        (vec![E::ONE; 3], 8, 1),
        (vec![E::ONE; 3], 9, 0),
        (vec![E::ONE; 3], usize::MAX, 1),
        (vec![E::ONE; 3], usize::MAX - 3, 4),
        (vec![E::ONE; usize::BITS as usize + 1], 0, 0),
    ] {
        assert!(equality::scaled_eq_range(&point, start, length, scale).is_none());
        assert!(equality::scaled_eq_range_sum(&point, start, length, scale).is_none());
        let mut scratch = vec![E::new(107, 109); length.min(8)];
        let saved = scratch.clone();
        // For length0/1/4 these exactly match the rejected interval.
        assert!(equality::scaled_eq_range_into(&point, start, &mut scratch, scale).is_none());
        assert_eq!(scratch, saved);
        let term = Rank1Term {
            chiplet: ChipletId(0),
            port: 0,
            scale,
            point: point.clone(),
        };
        assert!(term.weights_range(start, length).is_err());
        assert!(term.sum_range(start, length).is_err());
        assert!(term.weights_range_into(start, &mut scratch).is_err());
        assert_eq!(scratch, saved);
        if let Ok(functional) = maps[3].word_functional(point, scale) {
            assert!(functional.weights_range(start, length).is_err());
            assert!(functional.sum_range(start, length).is_err());
            assert!(functional.weights_range_into(start, &mut scratch).is_err());
            assert_eq!(scratch, saved);
        }
        invalid_cases += 1;
    }
    let mut witnessed_non_E_linearity = false;
    for _ in 0..8 {
        let beta = random(&mut seed);
        let value = random(&mut seed);
        witnessed_non_E_linearity |= beta * maps[3].apply(value) != maps[3].apply(beta * value);
    }
    assert!(witnessed_non_E_linearity);
    println!(
        "{}",
        json!({"scope":"Exact bounded range-weight APIs only; no protocol or performance claim",
        "equality_range_cases":equality_cases,"Rank1_range_cases":point_cases,"WordFunctional_range_cases":additive_cases,
        "chunk_partition_checks":chunk_cases,"invalid_range_controls":invalid_cases,"huge_address_short_intervals":2,
        "huge_cube_mass_without_allocation":true,"Phi_full_E_noncommutation_control":true,"native_helper_enabled":cfg!(feature="prover")})
    );
    Ok(())
}
