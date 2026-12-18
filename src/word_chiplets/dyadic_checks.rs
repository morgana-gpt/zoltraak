//! Algebraic checks of both public permutations and the closed-form adjoint.
use super::{
    dyadic::WordLayout,
    functional::Rank1Term,
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    tiling::*,
};
use crate::{E, K};

fn matrix(width: u32) -> ComponentImages {
    ComponentImages {
        matrix: ComponentMatrix {
            witness_words: width,
            rows: vec![
                AffineWord::new(
                    17,
                    [
                        WordTerm {
                            column: 0,
                            coefficient: 1 << 63,
                        },
                        WordTerm {
                            column: width - 1,
                            coefficient: 3,
                        },
                    ],
                ),
                AffineWord::new(
                    19,
                    [WordTerm {
                        column: width - 2,
                        coefficient: 0xabcdef0123456789,
                    }],
                ),
                AffineWord::new(
                    23,
                    [WordTerm {
                        column: 0,
                        coefficient: 7,
                    }],
                ),
                AffineWord::column(width - 1),
            ],
        },
        invocations: vec![
            Invocation {
                chiplet: ChipletId(7),
                image_rows: vec![2, 0],
            },
            Invocation {
                chiplet: ChipletId(11),
                image_rows: vec![3, 1],
            },
        ],
    }
}

fn value(seed: usize) -> E {
    E::new(
        (seed as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15),
        (seed as u64 + 3).wrapping_mul(0xd1b54a32d192ed03),
    )
}

fn dot(words: &[u64], weights: &[E]) -> E {
    words
        .iter()
        .zip(weights)
        .map(|(&word, &weight)| weight * K(word))
        .sum()
}

#[test]
fn both_dyadic_permutations_and_closed_form_match_the_actual_field_adjoint() {
    let registry = Registry::new(vec![
        Signature {
            id: ChipletId(7),
            ports: 2,
        },
        Signature {
            id: ChipletId(11),
            ports: 2,
        },
        Signature {
            id: ChipletId(19),
            ports: 1,
        },
    ])
    .unwrap();
    for counts in [[3u32, 65u32], [65, 3], [0, 3], [0, 0]] {
        let components = [matrix(3), matrix(5)];
        let layout = WordLayout::compile(&registry, &components, &counts).unwrap();
        let frames: Vec<Vec<Vec<u64>>> = [3usize, 5]
            .into_iter()
            .zip(counts)
            .enumerate()
            .map(|(component, (width, count))| {
                (0..count as usize)
                    .map(|visit| {
                        (0..width)
                            .map(|word| {
                                (component as u64 + 7 * visit as u64 + 11 * word as u64 + 1)
                                    .wrapping_mul(0x9e3779b97f4a7c15)
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect();
        let packed = layout.pack_primary(&frames).unwrap();
        assert_eq!(
            packed.len(),
            3 * counts[0] as usize + 5 * counts[1] as usize
        );
        let mut covered = vec![false; packed.len()];
        for tile in layout.primary().tiles() {
            assert_eq!(tile.source_offset % tile.words(), 0);
            for word in 0..1usize << tile.word_log {
                let base = layout
                    .primary()
                    .source_base(
                        tile.component,
                        tile.word_start + word as u32,
                        tile.visit_start,
                        tile.visit_log,
                    )
                    .unwrap();
                for visit in 0..1usize << tile.visit_log {
                    assert!(!std::mem::replace(&mut covered[base + visit], true));
                    assert_eq!(
                        packed[base + visit],
                        frames[tile.component as usize][tile.visit_start as usize + visit]
                            [tile.word_start as usize + word]
                    );
                }
            }
        }
        assert!(covered.iter().all(|&v| v));
        let dense = layout.materialize(&frames).unwrap();
        for (shape, chiplet) in layout.shapes().iter().zip(&dense) {
            for tile in &shape.tiles {
                let size = 1usize << tile.visit_log;
                assert_eq!(tile.dense_offset % size, 0);
                let source = &components[tile.component as usize];
                let invocation = &source.invocations[tile.invocation as usize];
                for visit in 0..size {
                    let images = source
                        .matrix
                        .apply(&frames[tile.component as usize][tile.visit_start as usize + visit])
                        .unwrap();
                    for (port, &row) in invocation.image_rows.iter().enumerate() {
                        assert_eq!(
                            chiplet.ports[port][tile.dense_offset + visit],
                            images[row as usize]
                        );
                    }
                }
            }
            assert!(
                chiplet
                    .ports
                    .iter()
                    .all(|port| port[shape.live_instances..].iter().all(|&v| v == 0))
            );
        }
        let terms: Vec<_> = layout
            .shapes()
            .iter()
            .flat_map(|shape| {
                (0..shape.signature.ports).map(move |port| Rank1Term {
                    chiplet: shape.signature.id,
                    port,
                    scale: value(3 + usize::from(port)),
                    // Extra high coordinates exercise small-secondary zero selectors.
                    point: (0..(shape.padded_instances.ilog2() as usize).max(6))
                        .map(|i| value(i + 17))
                        .collect(),
                })
            })
            .collect();
        let weights = layout.materialize_functional(&terms).unwrap();
        let claim: E = dense
            .iter()
            .zip(&weights)
            .flat_map(|(dense, weights)| dense.ports.iter().zip(&weights.ports))
            .map(|(port, weights)| dot(port, weights))
            .sum();
        let pullback = layout.pullback_to_primary(&weights).unwrap();
        assert_eq!(pullback.evaluate(&packed).unwrap(), claim);
        assert_eq!(layout.affine_constant(&terms).unwrap(), pullback.constant);
        for extra in [0usize, 3] {
            let width = packed.len().max(1).next_power_of_two().ilog2() as usize + extra;
            let point: Vec<_> = (0..width).map(|i| value(i + 41)).collect();
            let (actual, constant) = layout.evaluate_pullback(&terms, &point).unwrap();
            let expected: E = pullback
                .words
                .iter()
                .enumerate()
                .map(|(index, &weight)| {
                    let eq = point.iter().enumerate().fold(E::ONE, |out, (bit, &r)| {
                        out * if index >> bit & 1 == 1 { r } else { E::ONE + r }
                    });
                    weight * eq
                })
                .sum();
            assert_eq!(constant, pullback.constant);
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn constant_only_active_components_need_no_primary_tiles() {
    let id = ChipletId(3);
    let registry = Registry::new(vec![Signature { id, ports: 1 }]).unwrap();
    let components = [ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 0,
            rows: vec![AffineWord::new(37, [])],
        },
        invocations: vec![Invocation {
            chiplet: id,
            image_rows: vec![0],
        }],
    }];
    let layout = WordLayout::compile(&registry, &components, &[65]).unwrap();
    let frames = vec![vec![vec![]; 65]];
    assert!(layout.pack_primary(&frames).unwrap().is_empty());
    let term = Rank1Term {
        chiplet: id,
        port: 0,
        scale: value(11),
        point: (0..7).map(value).collect(),
    };
    let weights = layout.materialize_functional(&[term.clone()]).unwrap();
    let claim = layout.pullback_to_primary(&weights).unwrap();
    assert_eq!(
        layout.affine_constant(&[term.clone()]).unwrap(),
        claim.constant
    );
    let (actual, constant) = layout.evaluate_pullback(&[term], &[]).unwrap();
    assert_eq!(actual, E::ZERO);
    assert_eq!(constant, claim.constant);
    assert!(claim.words.is_empty());
}

#[test]
fn affine_constant_rejects_malformed_claims_even_with_no_source_words() {
    let id = ChipletId(3);
    let registry = Registry::new(vec![Signature { id, ports: 1 }]).unwrap();
    let components = [ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 0,
            rows: vec![AffineWord::new(37, [])],
        },
        invocations: vec![Invocation {
            chiplet: id,
            image_rows: vec![0],
        }],
    }];
    let counts = [3];
    let layout = WordLayout::compile(&registry, &components, &counts).unwrap();
    let valid = Rank1Term {
        chiplet: id,
        port: 0,
        scale: E::ONE,
        point: vec![value(1), value(2)],
    };
    assert_eq!(layout.affine_constant(&[]).unwrap(), E::ZERO);
    let mut bad = valid.clone();
    bad.chiplet = ChipletId(7);
    assert!(layout.affine_constant(&[bad]).is_err());
    let mut bad = valid.clone();
    bad.port = 1;
    assert!(layout.affine_constant(&[bad]).is_err());
    let mut bad = valid.clone();
    bad.point.pop();
    assert!(layout.affine_constant(&[bad]).is_err());
    let mut bad = valid;
    bad.scale = E::ZERO;
    bad.point = vec![E::ZERO; usize::BITS as usize];
    assert!(layout.affine_constant(&[bad]).is_err());
}
