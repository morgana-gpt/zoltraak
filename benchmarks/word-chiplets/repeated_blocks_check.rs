//! Complete repeated-block proof controls; no performance or verifier-succinctness claim.
#[path = "old_new_add.rs"]
pub(crate) mod addition;
#[path = "opening_profile.rs"]
pub(crate) mod canonical;
use primitives::field::F64;
use rcs::word_chiplets::{
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    permutation::{
        ComponentPorts, PermutationPlan, PublicTuple, SchemaId, Side, TuplePort, TupleSchema,
    },
    protocol::{WordProgram, ADD_CARRY, BIT_AND, FIELD_MUL},
    tiling::{ChipletId, ComponentImages, Invocation},
};
use serde_json::json;
use std::{path::PathBuf, time::Instant};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
pub(crate) fn controls(key: &WordProgram, proof: &[u8]) -> usize {
    let mut n = 0;
    for index in [0, proof.len() / 2, proof.len() - 1] {
        let mut bad = proof.to_vec();
        bad[index] ^= 1;
        assert!(!key.verify(&bad));
        n += 1;
    }
    let mut trailing = proof.to_vec();
    trailing.push(0);
    assert!(!key.verify(&trailing));
    n + 1
}
pub(crate) fn bus(n: u32, m: u32) -> Outcome<(WordProgram, Frames)> {
    assert!(n == m || n == m + 1);
    let components = vec![
        ComponentImages {
            matrix: ComponentMatrix {
                witness_words: 2,
                rows: vec![]
            },
            invocations: vec![]
        };
        2
    ];
    let field = || {
        AffineWord::new(
            7,
            [WordTerm {
                column: 0,
                coefficient: 1 << 63,
            }],
        )
    };
    let ports = Side::ALL
        .into_iter()
        .map(|side| ComponentPorts {
            witness_words: 2,
            tuples: vec![TuplePort {
                side,
                schema: SchemaId(0),
                fields: vec![field(), AffineWord::column(1)],
            }],
        })
        .collect();
    let record = |i: u32| {
        vec![
            0xfedcba9876543210u64.wrapping_mul(u64::from(i) + 1),
            0x8000000000000000u64 ^ (u64::from(i) * 33),
        ]
    };
    let frames = vec![
        (0..n).map(record).collect(),
        (0..m).rev().map(record).collect(),
    ];
    let boundary = if n == m {
        [vec![], vec![]]
    } else {
        let row = record(m);
        let a = (F64(1 << 63) * F64(row[0])).0 ^ 7;
        [
            vec![],
            vec![PublicTuple {
                schema: SchemaId(0),
                fields: vec![a, row[1]],
            }],
        ]
    };
    let counts = vec![n, m];
    let plan = PermutationPlan::new(
        vec![TupleSchema {
            id: SchemaId(0),
            words: 2,
        }],
        ports,
        counts.clone(),
        boundary,
        [ChipletId(54), ChipletId(55)],
    )?;
    Ok((
        WordProgram::new_with_permutation(components, counts, plan)?.with_repeated_blocks()?,
        frames,
    ))
}
pub(crate) fn wide(n: u32) -> Outcome<(WordProgram, Frames)> {
    let first = AffineWord::new(
        7,
        [WordTerm {
            column: 0,
            coefficient: 1 << 63,
        }],
    );
    let components = vec![ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 5,
            rows: vec![first, AffineWord::column(1), AffineWord::column(2)],
        },
        invocations: vec![Invocation {
            chiplet: FIELD_MUL,
            image_rows: vec![0, 1, 2],
        }],
    }];
    let frames = vec![(0..n)
        .map(|i| {
            let x = (u64::from(i) + 7).wrapping_mul(0x9e3779b97f4a7c15);
            let b = x.rotate_left(31);
            let a = (F64(x) * F64(1 << 63)).0 ^ 7;
            vec![x, b, (F64(a) * F64(b)).0, x ^ 33, b ^ 31]
        })
        .collect()];
    Ok((
        WordProgram::new(components, vec![n])?.with_repeated_blocks()?,
        frames,
    ))
}
pub(crate) fn reused_sources(n: u32) -> Outcome<(WordProgram, Frames)> {
    let mut component = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 5,
            rows: vec![],
        },
        invocations: vec![],
    };
    for (chiplet, expressions) in [
        (
            BIT_AND,
            vec![
                AffineWord::column(0),
                AffineWord::column(1),
                AffineWord::column(2),
            ],
        ),
        (
            BIT_AND,
            vec![
                AffineWord::column(0),
                AffineWord::column(1),
                AffineWord::column(2),
            ],
        ),
        (
            BIT_AND,
            vec![
                AffineWord::column(0),
                AffineWord::column(0),
                AffineWord::column(0),
            ],
        ),
        (
            ADD_CARRY,
            vec![
                AffineWord::column(0),
                AffineWord::column(1),
                AffineWord::column(3),
                AffineWord::column(4),
                AffineWord::new(
                    0,
                    [0, 1, 3].map(|column| WordTerm {
                        column,
                        coefficient: 1,
                    }),
                ),
            ],
        ),
    ] {
        let rows = expressions
            .into_iter()
            .map(|expression| {
                let row = component.matrix.rows.len() as u32;
                component.matrix.rows.push(expression);
                row
            })
            .collect();
        component.invocations.push(Invocation {
            chiplet,
            image_rows: rows,
        });
    }
    // Fanout is in M: T2 must keep its existing bijective row directory.
    let mut duplicate = component.clone();
    duplicate.invocations[1].image_rows[0] = duplicate.invocations[0].image_rows[0];
    assert!(WordProgram::new(vec![duplicate], vec![n]).is_err());
    let frames = vec![(0..n)
        .map(|i| {
            let a = (u64::from(i) + 9).wrapping_mul(0x9e3779b97f4a7c15);
            let b = a.rotate_left(17);
            vec![
                a,
                b,
                a & b,
                a.wrapping_add(b),
                ((a as u128 + b as u128) >> 64) as u64,
            ]
        })
        .collect()];
    Ok((
        WordProgram::new(vec![component], vec![n])?.with_repeated_blocks()?,
        frames,
    ))
}

fn direct_component(chiplet: ChipletId, width: u32) -> ComponentImages {
    ComponentImages {
        matrix: ComponentMatrix {
            witness_words: width,
            rows: (0..width).map(AffineWord::column).collect(),
        },
        invocations: vec![Invocation {
            chiplet,
            image_rows: (0..width).collect(),
        }],
    }
}
fn all_small(n: u32) -> Outcome<(WordProgram, Frames)> {
    use rcs::word_chiplets::protocol::{
        CODE_BYTE, MASK_LEFT_RETAINED, MASK_LOW_PREFIX, NARROW_MUL21,
    };
    let ids = [
        (NARROW_MUL21, 3),
        (MASK_LOW_PREFIX, 2),
        (MASK_LEFT_RETAINED, 2),
        (CODE_BYTE, 6),
    ];
    let components = ids
        .into_iter()
        .map(|(id, w)| direct_component(id, w))
        .collect();
    let frames = (0..4)
        .map(|family| {
            (0..n)
                .map(|i| {
                    let i = u64::from(i);
                    match family {
                        0 => {
                            let a = (i * 12345 + 7) & ((1 << 21) - 1);
                            let b = (i * 6789 + 19) & ((1 << 21) - 1);
                            vec![a, b, a * b]
                        }
                        1 => {
                            let a = i % 64;
                            vec![a, if a == 0 { 0 } else { (1u64 << a) - 1 }]
                        }
                        2 => {
                            let a = i % 64;
                            vec![a, u64::MAX >> a]
                        }
                        _ => {
                            let code = [
                                0xfedcba9876543210u64 ^ i,
                                0x123456789abcdef0,
                                0x1122334455667788,
                                0x8877665544332211,
                            ];
                            let index = i % 32;
                            [
                                code.to_vec(),
                                vec![index, (code[index as usize / 8] >> (8 * (index % 8))) & 255],
                            ]
                            .concat()
                        }
                    }
                })
                .collect()
        })
        .collect();
    Ok((
        WordProgram::new(components, vec![n; 4])?.with_repeated_blocks()?,
        frames,
    ))
}
fn keccak_case(le: u32, be: u32) -> Outcome<(WordProgram, Frames)> {
    use rcs::word_chiplets::{
        keccak_state::{half_states, half_states_be},
        protocol::{KECCAK_F, KECCAK_F_BE},
    };
    let components = vec![
        direct_component(KECCAK_F, 75),
        direct_component(KECCAK_F_BE, 75),
    ];
    let frames = [le, be]
        .into_iter()
        .enumerate()
        .map(|(order, n)| {
            (0..n)
                .map(|i| {
                    let input = std::array::from_fn(|lane| {
                        0x9e3779b97f4a7c15u64.wrapping_mul(u64::from(i) + lane as u64 + 1)
                    });
                    let (mid, end) = if order == 0 {
                        half_states(input)
                    } else {
                        half_states_be(input)
                    };
                    [input.as_slice(), mid.as_slice(), end.as_slice()].concat()
                })
                .collect()
        })
        .collect();
    Ok((
        WordProgram::new(components, vec![le, be])?.with_repeated_blocks()?,
        frames,
    ))
}
fn main() -> Outcome<()> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("FRESH_OUTPUT")?);
    if out.exists() {
        return Err("fresh directory required".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let mut fixtures = vec![];
    for n in [0, 1, 3, 65] {
        for layout in ["few_big", "many_tiny"] {
            let f = canonical::Fixture::with_layout(n, "equal", layout)?;
            let frames = f.frames(1);
            fixtures.push((
                format!("mixed-{layout}-{n}"),
                WordProgram::new(f.components, f.counts)?.with_repeated_blocks()?,
                frames,
            ));
        }
        let (key, frames) = wide(n)?;
        fixtures.push((format!("affine-width5-{n}"), key, frames));
    }
    for n in [3, 65] {
        let (key, frames) = reused_sources(n)?;
        fixtures.push((format!("reused-{n}"), key, frames));
    }
    for (n, m) in [(0, 0), (1, 1), (3, 2), (65, 64)] {
        let (key, frames) = bus(n, m)?;
        fixtures.push((format!("bus-{n}-{m}"), key, frames));
    }
    for n in [0, 3, 65] {
        let (key, frames) = all_small(n)?;
        fixtures.push((format!("small-families-{n}"), key, frames));
    }
    for (le, be) in [(0, 0), (1, 0), (3, 1), (0, 513)] {
        let (key, frames) = keccak_case(le, be)?;
        fixtures.push((format!("keccak-{le}-{be}"), key, frames));
    }
    let mut records = vec![];
    let mut false_proofs = 0;
    let mut malformed = 0;
    for (name, key, frames) in fixtures {
        let (proof, profile) = key.prove_profiled(&frames)?;
        assert!(key.verify(&proof), "valid {name}");
        std::fs::write(out.join(format!("{name}.proof")), &proof)?;
        malformed += controls(&key, &proof);
        let mut mutations = vec![];
        if name == "affine-width5-3" {
            mutations.push((0, 2));
        }
        if name == "reused-3" {
            mutations.extend([(0, 2), (0, 3), (0, 4)]);
        }
        if name == "bus-3-2" {
            mutations.push((0, 1));
        }
        if name == "small-families-3" {
            mutations.extend([(0, 2), (1, 1), (2, 1), (3, 5)]);
        }
        if name == "keccak-3-1" {
            mutations.extend([(0, 0), (0, 25), (0, 50), (1, 25), (1, 50)]);
        }
        for (component, column) in mutations {
            let mut bad = frames.clone();
            bad[component][0][column] ^= 1;
            let badproof = key.prove(&bad)?;
            assert!(!key.verify(&badproof), "false {name}/{component}/{column}");
            std::fs::write(
                out.join(format!("{name}-false-{component}-{column}.proof")),
                &badproof,
            )?;
            false_proofs += 1;
        }
        records.push(json!({"fixture":name,"proof_bytes":proof.len(),"profile":profile}));
        eprintln!("passed {name}");
    }
    let f = canonical::Fixture::with_layout(3, "equal", "few_big")?;
    let frames = f.frames(1);
    let repeated =
        WordProgram::new(f.components.clone(), f.counts.clone())?.with_repeated_blocks()?;
    let plain = WordProgram::new(f.components.clone(), f.counts.clone())?;
    let proof = repeated.prove(&frames)?;
    let oldproof = plain.prove(&frames)?;
    assert!(!plain.verify(&proof));
    assert!(!repeated.verify(&oldproof));
    assert!(WordProgram::new(f.components.clone(), f.counts.clone())?
        .with_factored_opening()
        .with_repeated_blocks()
        .is_err());
    let invalid = WordProgram::new(f.components.clone(), f.counts.clone())?
        .with_repeated_blocks()?
        .with_factored_opening();
    assert!(invalid.prove(&frames).is_err());
    assert!(!invalid.verify(&proof));
    let invalid = WordProgram::new(f.components, f.counts)?
        .with_repeated_blocks()?
        .with_staged_opening();
    assert!(invalid.prove(&frames).is_err());
    assert!(!invalid.verify(&proof));
    // Idempotence changes no key or proof.
    let f = canonical::Fixture::with_layout(3, "equal", "few_big")?;
    assert_eq!(
        proof,
        WordProgram::new(f.components, f.counts)?
            .with_repeated_blocks()?
            .with_repeated_blocks()?
            .prove(&frames)?
    );
    // Constants are live-only even when no physical source word is needed.
    let a = 0x8000000000000000u64;
    let b = 0xfedcba9876543210u64;
    let component = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 0,
            rows: [a, b, (F64(a) * F64(b)).0]
                .into_iter()
                .map(|v| AffineWord::new(v, []))
                .collect(),
        },
        invocations: vec![Invocation {
            chiplet: FIELD_MUL,
            image_rows: vec![0, 1, 2],
        }],
    };
    let constants = WordProgram::new(vec![component], vec![3])?.with_repeated_blocks()?;
    let constant_proof = constants.prove(&[vec![vec![]; 3]])?;
    assert!(constants.verify(&constant_proof));
    std::fs::write(out.join("constant-only.proof"), constant_proof)?;
    let f = canonical::Fixture::with_layout(3, "equal", "few_big")?;
    let mut changed = f.components.clone();
    changed[0].matrix.rows[0].constant ^= 1;
    assert!(!WordProgram::new(changed, f.counts.clone())?
        .with_repeated_blocks()?
        .verify(&proof));
    let mut changed_counts = f.counts.clone();
    changed_counts[0] -= 1;
    assert!(!WordProgram::new(f.components, changed_counts)?
        .with_repeated_blocks()?
        .verify(&proof));
    // Different exact schema arities cannot alias through a trailing zero.
    let tuple_key =
        |arity: u16| -> Outcome<WordProgram> {
            let component = ComponentImages {
                matrix: ComponentMatrix {
                    witness_words: 1,
                    rows: vec![],
                },
                invocations: vec![],
            };
            let fields = (0..arity)
                .map(|i| {
                    if i == 0 {
                        AffineWord::column(0)
                    } else {
                        AffineWord::new(0, [])
                    }
                })
                .collect::<Vec<_>>();
            let ports = Side::ALL
                .into_iter()
                .map(|side| ComponentPorts {
                    witness_words: 1,
                    tuples: vec![TuplePort {
                        side,
                        schema: SchemaId(0),
                        fields: fields.clone(),
                    }],
                })
                .collect();
            let plan = PermutationPlan::new(
                vec![TupleSchema {
                    id: SchemaId(0),
                    words: arity,
                }],
                ports,
                vec![1, 1],
                [vec![], vec![]],
                [ChipletId(54), ChipletId(55)],
            )?;
            Ok(WordProgram::new_with_permutation(
                vec![component.clone(), component],
                vec![1, 1],
                plan,
            )?
            .with_repeated_blocks()?)
        };
    let short = tuple_key(1)?;
    let long = tuple_key(2)?;
    let tuple_frames = vec![vec![vec![7]], vec![vec![7]]];
    let short_proof = short.prove(&tuple_frames)?;
    assert!(short.verify(&short_proof));
    assert!(!long.verify(&short_proof));
    let long_proof = long.prove(&tuple_frames)?;
    assert!(long.verify(&long_proof));
    assert!(!short.verify(&long_proof));
    std::fs::write(out.join("arity-one.proof"), short_proof)?;
    std::fs::write(out.join("arity-two.proof"), long_proof)?;
    let report = json!({"scope":"complete repeated-block transport, exact compact description with enumerating verifier; no timing claim",
        "valid_full_proofs":records.len()+3,"public_map_count_or_arity_key_rejections":4,"generated_false_proof_rejections":false_proofs,"malformed_controls":malformed,
        "cross_mode_rejections":2,"incompatible_selector_rejections":5,"idempotent_selector_stream_equal":true,
        "native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"records":records});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
