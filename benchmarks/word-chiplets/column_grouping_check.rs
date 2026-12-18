//! Independent dense row-by-row reference for exact ADD column grouping.
//! The runner includes actual candidate modules; no proof or timing claim.
use crate::description::FieldAffine;
use crate::word_chiplets::{
    bit_bridge::{RingMap, WordFunctional},
    dyadic::DyadicChipletShape,
    factored::ImageTerm,
    functional::Rank1Term,
    repeated_map::{RepeatedBlock, RepeatedMap},
    tiling::{ChipletId, Signature},
};
use crate::{E, K};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
const ADD: ChipletId = ChipletId(2);
fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}
fn scalar(seed: &mut u64) -> E {
    E::new(next(seed), next(seed))
}
fn row(c: u64, columns: &[u32]) -> FieldAffine {
    FieldAffine {
        constant: [c, 0],
        terms: columns.iter().map(|&j| (j, [1, 0])).collect(),
    }
}
fn add_rows(c: u64) -> Vec<FieldAffine> {
    vec![
        row(7, &[0]),
        row(0, &[1]),
        row(9, &[2]),
        row(17, &[]),
        row(c, &[0, 1, 2]),
    ]
}
fn point(bits: usize, seed: &mut u64) -> Vec<E> {
    (0..bits).map(|_| scalar(seed)).collect()
}
fn terms(map: &RingMap, p: &[E], alpha: [E; 5], beta: E) -> Vec<ImageTerm> {
    alpha
        .into_iter()
        .enumerate()
        .map(|(port, a)| ImageTerm::Additive {
            chiplet: ADD,
            port: port as u16,
            scale: beta,
            functional: map.word_functional(p.to_vec(), a).unwrap(),
        })
        .collect()
}
fn fixture(
    rows: Vec<FieldAffine>,
    n: usize,
    first: usize,
    terms: Vec<ImageTerm>,
) -> (
    RepeatedMap,
    Vec<(ChipletId, usize)>,
    Vec<DyadicChipletShape>,
    Vec<ImageTerm>,
) {
    let width = rows
        .iter()
        .flat_map(|row| &row.terms)
        .map(|(j, _)| j + 1)
        .max()
        .unwrap_or(0);
    let source_offset = if width == 0 { 0 } else { 2 };
    let stride = if width == 0 { 0 } else { u64::from(width) + 1 };
    let source_len = if n == 0 {
        source_offset
    } else {
        source_offset + (n - 1) as u64 * stride + u64::from(width)
    };
    let live = first + n;
    let padded = live.max(1).next_power_of_two();
    (
        RepeatedMap {
            source_len,
            target_len: (5 * padded) as u64,
            blocks: vec![RepeatedBlock {
                source_offset,
                source_visit_stride: stride,
                source_width: width,
                target_offset: first as u64,
                target_visit_stride: 1,
                target_row_stride: padded as u64,
                visits: n as u32,
                rows,
            }],
        },
        vec![(ADD, first)],
        vec![DyadicChipletShape {
            signature: Signature { id: ADD, ports: 5 },
            live_instances: live,
            padded_instances: padded,
            tiles: vec![],
        }],
        terms,
    )
}
fn eq(point: &[E], address: usize) -> E {
    point
        .iter()
        .enumerate()
        .map(|(i, &r)| if address >> i & 1 == 0 { E::ONE + r } else { r })
        .product()
}
fn weight(term: &ImageTerm, address: usize) -> E {
    match term {
        ImageTerm::Point(term) => term.scale * eq(&term.point, address),
        ImageTerm::Additive {
            scale, functional, ..
        } => *scale * functional.weight(address).unwrap(),
    }
}
fn fields(term: &ImageTerm) -> (ChipletId, u16) {
    match term {
        ImageTerm::Point(term) => (term.chiplet, term.port),
        ImageTerm::Additive { chiplet, port, .. } => (*chiplet, *port),
    }
}
fn reference(
    map: &RepeatedMap,
    routing: &[(ChipletId, usize)],
    terms: &[ImageTerm],
) -> (Vec<E>, E) {
    let mut words = vec![E::ZERO; map.source_len as usize];
    let mut constant = E::ZERO;
    for (block, &(chiplet, first)) in map.blocks.iter().zip(routing) {
        for t in 0..block.visits as usize {
            for (port, row) in block.rows.iter().enumerate() {
                for term in terms
                    .iter()
                    .filter(|term| fields(term) == (chiplet, port as u16))
                {
                    let value = weight(term, first + t);
                    constant += value * K(row.constant[0]);
                    for &(column, k) in &row.terms {
                        let address = block.source_offset
                            + t as u64 * block.source_visit_stride
                            + u64::from(column);
                        words[address as usize] += value * K(k[0]);
                    }
                }
            }
        }
    }
    (words, constant)
}
fn check(
    data: &(
        RepeatedMap,
        Vec<(ChipletId, usize)>,
        Vec<DyadicChipletShape>,
        Vec<ImageTerm>,
    ),
    selected: usize,
) -> Outcome<crate::word_chiplets::repeated_adjoint::RepeatedAdjointProfile> {
    let (map, routing, shapes, terms) = data;
    let expected = reference(map, routing, terms);
    let (actual, profile) = crate::word_chiplets::run_adjoint(map, routing, shapes, terms)?;
    assert_eq!((actual.words, actual.constant), expected);
    assert_eq!(profile.grouping_selected_blocks, selected);
    assert!(profile.scratch_capacity_bytes <= 65536);
    assert!(profile.grouping_plan_peak_nonzeros <= 4096);
    assert_eq!(profile.grouping_terms_budget, 4096);
    Ok(profile)
}
pub fn run() -> Outcome<()> {
    let mut seed = 0x67726f7570737631;
    let mut nonlinear_seed = seed;
    let random_map = RingMap::from_challenges(std::array::from_fn(|_| scalar(&mut nonlinear_seed)));
    let mut identity = [E::ZERO; 16];
    identity[0] = E::ONE;
    identity[8] = E::ONE;
    let maps = [
        RingMap::from_challenges([E::ZERO; 16]),
        RingMap::from_challenges(identity),
        random_map,
    ];
    let mut cases = 0;
    let mut helper_checks = 0;
    for map in &maps {
        for &(n, first) in &[(0, 0), (1, 0), (3, 1), (7, 5), (65, 3)] {
            let padded = (n + first).max(1usize).next_power_of_two();
            let bits = padded.ilog2() as usize + 2;
            let p = point(bits, &mut seed);
            let beta = scalar(&mut seed);
            for pattern in 0..3 {
                let mut alpha = std::array::from_fn(|_| scalar(&mut seed));
                if pattern == 1 {
                    alpha[4] = alpha[0];
                }
                if pattern == 2 {
                    alpha = [alpha[0]; 5];
                }
                let data = fixture(add_rows(0xdeadbeef), n, first, terms(map, &p, alpha, beta));
                let profile = check(&data, usize::from(n != 0))?;
                cases += 1;
                if n != 0 {
                    assert_eq!(profile.grouping_original_functions, 4);
                    assert_eq!(profile.grouping_generated_functions, 3);
                    assert_eq!(profile.generated_weight_values, 3 * n as u64);
                    assert_eq!(profile.grouping_original_scatter_values, 6 * n as u64);
                    assert_eq!(profile.grouping_scatter_values, 3 * n as u64);
                }
                let left = map.word_functional(p.clone(), alpha[0]).unwrap();
                let right = map.word_functional(p.clone(), alpha[4]).unwrap();
                let combined = left.try_add_inputs(&right).unwrap();
                assert_eq!(combined.input_scale(), alpha[0] + alpha[4]);
                assert_eq!(
                    *combined.coefficients(),
                    std::array::from_fn(|i| left.coefficients()[i] + right.coefficients()[i])
                );
                for address in 0..(1usize << bits).min(9) {
                    assert_eq!(
                        combined.weight(address).unwrap(),
                        left.weight(address).unwrap() + right.weight(address).unwrap()
                    );
                }
                let z = point(bits, &mut seed);
                assert_eq!(
                    combined.mle_at(&z).unwrap(),
                    left.mle_at(&z).unwrap() + right.mle_at(&z).unwrap()
                );
                helper_checks += 1;
            }
        }
    }
    let map = &maps[2];
    let p = point(9, &mut seed);
    let alpha = std::array::from_fn(|_| scalar(&mut seed));
    let beta = scalar(&mut seed);
    let base = fixture(add_rows(11), 3, 5, terms(map, &p, alpha, beta));
    let mut fallback = Vec::new();
    let mut data = base.clone();
    data.0.blocks[0].rows[4].terms[0].1 = [1 << 63, 0];
    fallback.push(data);
    let mut data = base.clone();
    if let ImageTerm::Additive { scale, .. } = &mut data.3[1] {
        *scale += E::ONE;
    }
    fallback.push(data);
    let mut data = base.clone();
    if let ImageTerm::Additive { functional, .. } = &mut data.3[1] {
        let mut changed = p.clone();
        changed[0] += E::ONE;
        *functional = map.word_functional(changed, alpha[1]).unwrap();
    }
    fallback.push(data);
    let mut data = base.clone();
    if let ImageTerm::Additive { functional, .. } = &mut data.3[1] {
        let mut longer = p.clone();
        longer.push(E::ZERO);
        *functional = map.word_functional(longer, alpha[1]).unwrap();
    }
    fallback.push(data);
    let other = RingMap::from_challenges(std::array::from_fn(|_| scalar(&mut seed)));
    let mut data = base.clone();
    if let ImageTerm::Additive { functional, .. } = &mut data.3[1] {
        *functional = other.word_functional(p.clone(), alpha[1]).unwrap();
    }
    fallback.push(data);
    let mut data = base.clone();
    data.3[1] = ImageTerm::Point(Rank1Term {
        chiplet: ADD,
        port: 1,
        scale: beta,
        point: p.clone(),
    });
    fallback.push(data);
    let mut data = base.clone();
    data.3.push(data.3[1].clone());
    fallback.push(data);
    let mut data = base.clone();
    data.0.blocks[0].rows = vec![
        row(1, &[0, 2]),
        row(2, &[1, 2]),
        row(0, &[]),
        row(0, &[]),
        row(0, &[]),
    ];
    fallback.push(data);
    // The budget is an optimization refusal, never a validity restriction.
    let mut rows = vec![row(0, &[]); 5];
    rows[0] = row(7, &(0..2049).collect::<Vec<_>>());
    rows[4] = row(11, &(0..2049).collect::<Vec<_>>());
    fallback.push(fixture(rows, 1, 0, terms(map, &p, alpha, beta)));
    for data in &fallback {
        check(data, 0)?;
        cases += 1;
    }
    assert!(map
        .word_functional(p.clone(), alpha[0])
        .unwrap()
        .try_add_inputs(&other.word_functional(p.clone(), alpha[1]).unwrap())
        .is_none());
    let mut changed = p.clone();
    changed[0] += E::ONE;
    assert!(map
        .word_functional(p.clone(), alpha[0])
        .unwrap()
        .try_add_inputs(&map.word_functional(changed, alpha[1]).unwrap())
        .is_none());
    // One signature reused by two destinations, not one generation per column.
    let rows = vec![
        row(3, &[0, 1]),
        row(0, &[]),
        row(0, &[]),
        row(0, &[]),
        row(5, &[0, 1]),
    ];
    let reused = fixture(rows, 7, 3, terms(map, &p, alpha, beta));
    let profile = check(&reused, 1)?;
    cases += 1;
    assert_eq!(profile.grouping_generated_functions, 1);
    assert_eq!(profile.generated_weight_values, 7);
    assert_eq!(profile.transposed_values, 14);
    // Two different image intervals contribute to the SAME source sequence.
    let mut repeated = base.clone();
    let n = 3usize;
    let first = 5usize;
    let padded = (first + 2 * n).next_power_of_two();
    repeated.0.target_len = (5 * padded) as u64;
    repeated.2[0].live_instances = first + 2 * n;
    repeated.2[0].padded_instances = padded;
    repeated.0.blocks[0].target_row_stride = padded as u64;
    let mut block = repeated.0.blocks[0].clone();
    block.target_offset = (first + n) as u64;
    repeated.0.blocks.push(block);
    repeated.1.push((ADD, first + n));
    check(&repeated, 2)?;
    cases += 1;
    // Larger range crosses the fixed 4096-cell scratch boundary.
    let q = point(15, &mut seed);
    check(
        &fixture(add_rows(13), 4097, 1, terms(map, &q, alpha, beta)),
        1,
    )?;
    cases += 1;
    // Constant-only source of width zero retains mass with no weight scratch.
    let constants = fixture(
        vec![
            row(1, &[]),
            row(2, &[]),
            row(3, &[]),
            row(5, &[]),
            row(7, &[]),
        ],
        3,
        1,
        terms(map, &p, alpha, beta),
    );
    let profile = check(&constants, 0)?;
    assert_eq!(profile.scratch_capacity_bytes, 0);
    assert_eq!(profile.source_words, 0);
    cases += 1;
    // Malformed term admission must run even when every row is zero.
    let mut invalid = fixture(vec![row(0, &[]); 5], 3, 0, terms(map, &p, alpha, beta));
    let mut errors = 0;
    for bad in [
        ImageTerm::Point(Rank1Term {
            chiplet: ADD,
            port: 5,
            scale: E::ONE,
            point: p.clone(),
        }),
        ImageTerm::Point(Rank1Term {
            chiplet: ChipletId(77),
            port: 0,
            scale: E::ONE,
            point: p.clone(),
        }),
        ImageTerm::Point(Rank1Term {
            chiplet: ADD,
            port: 0,
            scale: E::ONE,
            point: vec![],
        }),
    ] {
        invalid.3.push(bad);
        assert!(
            crate::word_chiplets::run_adjoint(&invalid.0, &invalid.1, &invalid.2, &invalid.3)
                .is_err()
        );
        invalid.3.pop();
        errors += 1;
    }
    println!(
        "{}",
        serde_json::json!({"scope":"independent coefficient/constant and helper-state oracle; no protocol/performance claim","dense_adjoint_cases":cases,"helper_state_and_off_cube_checks":helper_checks,"fallback_cases":fallback.len(),"malformed_zero_row_terms_rejected":errors,"scratch_limit_bytes":65536,"planning_terms_budget":4096})
    );
    Ok(())
}
