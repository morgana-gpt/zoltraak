//! Complete specialized Keccak-f + word transport controls, no timing claim.
use primitives::field::F64;
use rcs::word_chiplets::{
    keccak,
    keccak_state::half_states,
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    permutation::{
        ComponentPorts, PermutationPlan, PublicTuple, SchemaId, Side, TuplePort, TupleSchema,
    },
    protocol::{KECCAK_F, WordProgram},
    tiling::{ChipletId, ComponentImages, Invocation},
};
use serde_json::json;
use std::path::PathBuf;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
fn first() -> AffineWord {
    AffineWord::new(
        7,
        [WordTerm {
            column: 0,
            coefficient: 1 << 63,
        }],
    )
}
pub(crate) fn fixture(count: u32, mode: &str, bus: bool) -> Outcome<(WordProgram, Frames)> {
    let rows = (0..75)
        .map(|i| {
            if i == 0 {
                first()
            } else {
                AffineWord::column(i)
            }
        })
        .collect();
    let components = vec![ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 75,
            rows,
        },
        invocations: vec![Invocation {
            chiplet: KECCAK_F,
            image_rows: (0..75).collect(),
        }],
    }];
    let frames: Frames = vec![
        (0..count)
            .map(|i| {
                let raw: [u64; 25] = std::array::from_fn(|lane| {
                    0xfedcba9876543211u64
                        .wrapping_mul(u64::from(i) + lane as u64 + 1)
                        .rotate_left((lane * 7 % 64) as u32)
                });
                let mut input = raw;
                input[0] = (F64(1 << 63) * F64(raw[0])).0 ^ 7;
                let (mid, output) = half_states(input);
                [raw.as_slice(), mid.as_slice(), output.as_slice()].concat()
            })
            .collect(),
    ];
    let key = if bus {
        let input_fields = (0..25)
            .map(|i| {
                if i == 0 {
                    first()
                } else {
                    AffineWord::column(i)
                }
            })
            .collect();
        let output_fields = (50..75).map(AffineWord::column).collect();
        let tuples = vec![
            TuplePort {
                side: Side::Send,
                schema: SchemaId(0),
                fields: input_fields,
            },
            TuplePort {
                side: Side::Receive,
                schema: SchemaId(1),
                fields: output_fields,
            },
        ];
        let mut boundary = [vec![], vec![]];
        for row in &frames[0] {
            let mut input = row[..25].to_vec();
            input[0] = (F64(1 << 63) * F64(row[0])).0 ^ 7;
            boundary[0].push(PublicTuple {
                schema: SchemaId(1),
                fields: row[50..75].to_vec(),
            });
            boundary[1].push(PublicTuple {
                schema: SchemaId(0),
                fields: input,
            });
        }
        let plan = PermutationPlan::new(
            vec![
                TupleSchema {
                    id: SchemaId(0),
                    words: 25,
                },
                TupleSchema {
                    id: SchemaId(1),
                    words: 25,
                },
            ],
            vec![ComponentPorts {
                witness_words: 75,
                tuples,
            }],
            vec![count],
            boundary,
            [ChipletId(54), ChipletId(55)],
        )?;
        WordProgram::new_with_permutation(components, vec![count], plan)?
    } else {
        WordProgram::new(components, vec![count])?
    };
    let key = match mode {
        "dense" => key,
        "factored" => key.with_factored_opening(),
        "staged" => key.with_staged_opening(),
        "bypass" => key.with_staged_native_bypass(),
        _ => return Err("unknown mode".into()),
    };
    Ok((key, frames))
}
fn main() -> Outcome<()> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("FRESH_OUTPUT")?);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let mut cases = vec![];
    for n in [0, 1, 3, 511, 512, 513] {
        for mode in ["staged", "bypass"] {
            cases.push((n, mode, false));
        }
    }
    for n in [1, 513] {
        for mode in ["dense", "factored"] {
            cases.push((n, mode, false));
        }
    }
    for n in [1, 3] {
        cases.push((n, "bypass", true));
    }
    let (mut false_proofs, mut malformed) = (0, 0);
    let mut records = vec![];
    for (n, mode, bus) in cases {
        let (key, frames) = fixture(n, mode, bus)?;
        let (proof, profile) = key.prove_profiled(&frames)?;
        assert!(key.verify(&proof), "honest {n}/{mode}/{bus}");
        let mut trailing = proof.clone();
        trailing.push(0);
        assert!(!key.verify(&trailing));
        malformed += 1;
        if n != 0 {
            for index in [0, proof.len() / 2, proof.len() - 1] {
                let mut bad = proof.clone();
                bad[index] ^= 1;
                assert!(!key.verify(&bad));
                malformed += 1;
            }
        }
        if !bus && ((n == 1 && mode == "bypass") || (n == 513 && mode == "staged")) {
            for column in [0, 25, 50] {
                let mut bad = frames.clone();
                bad[0][0][column] ^= 1;
                let invalid = key.prove(&bad)?;
                assert!(!key.verify(&invalid), "wrong input/mid/output {n}/{column}");
                false_proofs += 1;
            }
        }
        if bus && n == 1 {
            let mut bad = frames.clone();
            bad[0][0][25] ^= 1;
            assert!(!key.verify(&key.prove(&bad)?));
            false_proofs += 1;
        }
        if mode == "bypass" && n != 0 {
            assert_eq!(
                profile.staged.as_ref().unwrap().native_direct_terms,
                if bus { 4 } else { 0 },
                "only separate permutation families may bypass the whole mixed Keccak claim"
            );
        }
        let file = format!("n{n}-{mode}-bus{bus}.proof");
        std::fs::write(out.join(&file), &proof)?;
        records.push(json!({"count":n,"mode":mode,"paired_bus":bus,"proof_bytes":proof.len(),"profile":profile}));
        eprintln!(
            "{}",
            json!({"count":n,"mode":mode,"paired_bus":bus,"accepted":true})
        );
    }
    let (key, _) = fixture(0, "staged", false)?;
    drop(key);
    // Public count guard rejects before allocating a donor cache or frames.
    let component = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 0,
            rows: {
                let (mid, output) = half_states([0; 25]);
                [vec![0; 25], mid.to_vec(), output.to_vec()]
                    .concat()
                    .into_iter()
                    .map(|word| AffineWord::new(word, std::iter::empty()))
                    .collect()
            },
        },
        invocations: vec![Invocation {
            chiplet: KECCAK_F,
            image_rows: (0..75).collect(),
        }],
    };
    assert!(WordProgram::new(vec![component], vec![(keccak::MAX_INSTANCES + 1) as u32]).is_err());
    let count = (keccak::MAX_INSTANCES + 1) as u32;
    let side17 = PermutationPlan::new(
        vec![TupleSchema {
            id: SchemaId(0),
            words: 1,
        }],
        vec![ComponentPorts {
            witness_words: 0,
            tuples: Side::ALL
                .into_iter()
                .map(|side| TuplePort {
                    side,
                    schema: SchemaId(0),
                    fields: vec![AffineWord::new(7, std::iter::empty())],
                })
                .collect(),
        }],
        vec![count],
        [vec![], vec![]],
        [ChipletId(17), ChipletId(18)],
    )?;
    let old_component = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 0,
            rows: vec![],
        },
        invocations: vec![],
    };
    assert!(
        WordProgram::new_with_permutation(vec![old_component], vec![count], side17).is_ok(),
        "no-Keccak programs retain the generic side-id-17 capacity"
    );
    let report = json!({"scope":"specialized depth-12 Keccak GKR, actual global word commitment and all transport modes; paired finite-multiset receipts in two cases; no sponge/EVM claim","valid_full_proofs":records.len(),"generated_complete_false_proof_rejections":false_proofs,"malformed_or_trailing_rejections":malformed,"public_count_ceiling_rejections":1,"non_keccak_side17_capacity_preserved":true,"native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"allocator":"system","records":records});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
