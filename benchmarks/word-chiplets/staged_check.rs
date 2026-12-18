//! Bounded complete staged transport controls, not performance medians.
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
    protocol::{ADD_CARRY, BIT_AND, FIELD_MUL, WordProgram},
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
        WordProgram::new_with_permutation(components, counts, plan)?.with_staged_opening(),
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
    let frames = vec![
        (0..n)
            .map(|i| {
                let x = (u64::from(i) + 7).wrapping_mul(0x9e3779b97f4a7c15);
                let b = x.rotate_left(31);
                let a = (F64(x) * F64(1 << 63)).0 ^ 7;
                vec![x, b, (F64(a) * F64(b)).0, x ^ 33, b ^ 31]
            })
            .collect(),
    ];
    Ok((
        WordProgram::new(components, vec![n])?.with_staged_opening(),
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
    let frames = vec![
        (0..n)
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
            .collect(),
    ];
    Ok((
        WordProgram::new(vec![component], vec![n])?.with_staged_opening(),
        frames,
    ))
}
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !(2..=3).contains(&args.len()) {
        return Err("FRESH_OUTPUT RETAINED_COMPARISON_DIR".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let mut records = vec![];
    let (mut valid, mut rejected, mut complete_false) = (0usize, 0usize, 0usize);
    let mut fixtures = vec![];
    for n in [0, 1, 3, 63, 64, 65, 129] {
        let f = canonical::Fixture::with_layout(n, "equal", "few_big")?;
        let frames = f.frames(1);
        fixtures.push((
            format!("mock_few_{n}"),
            WordProgram::new(f.components, f.counts)?.with_staged_opening(),
            frames,
        ));
    }
    for n in [3, 65] {
        let f = canonical::Fixture::with_layout(n, "equal", "many_tiny")?;
        let frames = f.frames(1);
        fixtures.push((
            format!("mock_many_{n}"),
            WordProgram::new(f.components, f.counts)?.with_staged_opening(),
            frames,
        ));
    }
    for n in [3, 65] {
        let (key, frames) = wide(n)?;
        fixtures.push((format!("width5_{n}"), key, frames));
    }
    for n in [3, 65] {
        let (key, frames) = reused_sources(n)?;
        fixtures.push((format!("reused_sources_{n}"), key, frames));
    }
    for (n, m) in [(0, 0), (1, 1), (3, 2), (65, 64)] {
        let (key, frames) = bus(n, m)?;
        fixtures.push((format!("paired_bus_{n}_{m}"), key, frames));
    }
    for n in [0, 3, 65] {
        let (key, _) = addition::word_key(n)?;
        let (frames, _, _) = addition::witness(n, 1);
        fixtures.push((
            format!("addition_receipt_{n}"),
            key.with_staged_opening(),
            frames,
        ));
    }
    for (name, key, frames) in fixtures {
        let start = Instant::now();
        let (proof, profile) = key.prove_profiled(&frames)?;
        let outer_ms = start.elapsed().as_secs_f64() * 1000.;
        assert!(key.verify(&proof), "valid {name}");
        std::fs::write(out.join(format!("{name}.proof")), &proof)?;
        valid += 1;
        rejected += controls(&key, &proof);
        if name == "width5_3" || name == "addition_receipt_3" || name == "reused_sources_3" {
            let mut bad = frames.clone();
            bad[0][0][2] ^= 1;
            let badproof = key.prove(&bad)?;
            assert!(!key.verify(&badproof));
            complete_false += 1;
        }
        if name == "paired_bus_3_2" {
            let mut bad = frames.clone();
            bad[0][0][1] ^= 1;
            let badproof = key.prove(&bad)?;
            assert!(!key.verify(&badproof));
            complete_false += 1;
        }
        records.push(json!({"fixture":name,"accepted":true,"proof_bytes":proof.len(),"outer_diagnostic_ms":outer_ms,"profile":profile}));
        eprintln!("{}", json!({"fixture":name,"accepted":true}));
    }
    for mode in ["word", "factored"] {
        let (key, _) = addition::word_key(65536)?;
        let key = if mode == "factored" {
            key.with_factored_opening()
        } else {
            key
        };
        let (frames, _, _) = addition::witness(65536, 1);
        let proof = key.prove(&frames)?;
        assert!(key.verify(&proof));
        assert_eq!(
            proof,
            std::fs::read(PathBuf::from(&args[1]).join(format!("{mode}_65536.proof")))?,
            "baseline stream {mode}"
        );
    }
    let mut large_identical = 0;
    if args.len() == 3 {
        for name in ["addition", "equal_few", "equal_many", "field_many"] {
            let (key, frames) = if name == "addition" {
                let (key, _) = addition::word_key(1 << 20)?;
                (key.with_staged_opening(), addition::witness(1 << 20, 1).0)
            } else {
                let (composition, layout) = match name {
                    "equal_few" => ("equal", "few_big"),
                    "equal_many" => ("equal", "many_tiny"),
                    _ => ("field_dominant", "many_tiny"),
                };
                let f = canonical::Fixture::with_layout(65536, composition, layout)?;
                let frames = f.frames(1);
                (
                    WordProgram::new(f.components, f.counts)?.with_staged_opening(),
                    frames,
                )
            };
            let proof = key.prove(&frames)?;
            assert!(key.verify(&proof));
            assert_eq!(
                proof,
                std::fs::read(PathBuf::from(&args[2]).join(format!("{name}-staged/salt1.proof")))?,
                "large retained {name}"
            );
            large_identical += 1;
        }
    }
    let report = json!({"scope":"complete staged T2/M/T1 controls, no warmed performance claim","valid_full_proofs":valid,"malformed_or_trailing_rejections":rejected,"generated_complete_false_proof_rejections":complete_false,"unchanged_baseline_streams":2,"large_staged_byte_identical":large_identical,"native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"allocator":"system","records":records});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"valid_full_proofs":valid,"malformed_controls":rejected,"generated_false":complete_false,"baseline_byte_identical":2})
    );
    Ok(())
}
