//! A complete word-functional PCS proof, with public-map and padding checks.
use rcs::word_chiplets::{matrix::*, tiling::*, word_opening};
use rcs::{Digest, E, K};
use serde_json::json;
mod arithmetic;
mod bus;
mod canonical;
mod dsl_link;
mod transforms;

fn chiplet_protocol_cases() -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    use rcs::word_chiplets::protocol::{BIT_AND, FIELD_MUL, WordProgram};
    let mut cases = Vec::new();
    let constant_only = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 0,
            rows: vec![AffineWord::default(); 3],
        },
        invocations: vec![Invocation {
            chiplet: FIELD_MUL,
            image_rows: vec![0, 1, 2],
        }],
    };
    assert!(WordProgram::new(vec![constant_only], vec![u32::MAX]).is_err());
    let mut negatives = 1;
    for operation in [FIELD_MUL, BIT_AND] {
        for count in [0u32, 1, 3, 16, 63, 64, 65, 127, 128, 129, 257, 1025, 8193] {
            let component = |coefficient, constant| ComponentImages {
                matrix: ComponentMatrix {
                    witness_words: 3,
                    rows: vec![
                        AffineWord::new(
                            constant,
                            [WordTerm {
                                column: 0,
                                coefficient,
                            }],
                        ),
                        AffineWord::column(1),
                        AffineWord::column(2),
                    ],
                },
                invocations: vec![Invocation {
                    chiplet: operation,
                    image_rows: vec![0, 1, 2],
                }],
            };
            let sources = vec![component(1 << 63, 7), component(31, 11)];
            let second = if count == 65 { 3 } else { 0 };
            let counts = vec![count, second];
            let frames: Vec<Vec<Vec<u64>>> = counts
                .iter()
                .enumerate()
                .map(|(ci, &n)| {
                    (0..n as usize)
                        .map(|i| {
                            let raw = (i as u64 + 17).wrapping_mul(0x9e3779b97f4a7c15);
                            let b = (i as u64 + 43).wrapping_mul(0xd1b54a32d192ed03);
                            let a = sources[ci].matrix.apply(&[raw, b, 0]).unwrap()[0];
                            vec![
                                raw,
                                b,
                                if operation == FIELD_MUL {
                                    (K(a) * K(b)).0
                                } else {
                                    a & b
                                },
                            ]
                        })
                        .collect()
                })
                .collect();
            let program = WordProgram::new(sources.clone(), counts.clone())?;
            let proof = program.prove(&frames)?;
            assert!(
                program.verify(&proof),
                "word chiplet proof operation={operation:?} count={count}"
            );
            if count > 0 {
                let mut wrong = frames.clone();
                wrong[0][0][2] ^= 1;
                let bad = program.prove(&wrong)?;
                assert!(
                    !program.verify(&bad),
                    "invalid product accepted operation={operation:?} count={count}"
                );
                negatives += 1;
            }
            let mut changed = counts.clone();
            changed[0] += 1;
            assert!(!WordProgram::new(sources.clone(), changed)?.verify(&proof));
            negatives += 1;
            let mut altered = sources.clone();
            altered[0].matrix.rows[0].constant ^= 1;
            assert!(!WordProgram::new(altered, counts)?.verify(&proof));
            negatives += 1;
            let mut appended = proof.clone();
            appended.push(0);
            assert!(!program.verify(&appended));
            negatives += 1;
            let mut invalid = sources.clone();
            invalid[1].invocations[0].image_rows = vec![0, 0, 2];
            assert!(WordProgram::new(invalid, vec![count, 0]).is_err());
            negatives += 1;
            cases.push(
            json!({"chiplet":if operation==FIELD_MUL {"field_mul64"} else {"and64"},"primary_visits":count,"second_component_visits":second,
            "committed_words":program.committed_words(),"proof_bytes":proof.len(),"accepted":true}),
        );
        }
    }
    let a = AffineWord::new(
        7,
        [WordTerm {
            column: 0,
            coefficient: 1 << 63,
        }],
    );
    let component = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 4,
            rows: vec![
                a.clone(),
                AffineWord::column(1),
                AffineWord::column(2),
                a,
                AffineWord::column(1),
                AffineWord::column(3),
            ],
        },
        invocations: vec![
            Invocation {
                chiplet: FIELD_MUL,
                image_rows: vec![0, 1, 2],
            },
            Invocation {
                chiplet: BIT_AND,
                image_rows: vec![3, 4, 5],
            },
        ],
    };
    let frames: Vec<_> = (0..129u64)
        .map(|i| {
            let raw = i.wrapping_mul(0x9e3779b97f4a7c15);
            let a = (K(1 << 63) * K(raw)).0 ^ 7;
            let b = i.wrapping_mul(0xd1b54a32d192ed03) ^ u64::MAX;
            vec![raw, b, (K(a) * K(b)).0, a & b]
        })
        .collect();
    let program = WordProgram::new(vec![component], vec![129])?;
    let proof = program.prove(&[frames.clone()])?;
    assert!(program.verify(&proof));
    let mut wrong = frames;
    wrong[0][2] ^= 1;
    wrong[0][3] ^= 1;
    let invalid = program.prove(&[wrong])?;
    assert!(!program.verify(&invalid));
    negatives += 1;
    cases.push(json!({"chiplet":"field_mul64+and64","primary_visits":129,"committed_words":program.committed_words(),"proof_bytes":proof.len(),"accepted":true}));
    Ok(
        json!({"scope":"same-transcript complete field/AND chiplet proofs with F64 affine map, public secondary tiling, fresh family batching and WHIR",
        "verified_cases":cases,"negative_controls_rejected":negatives}),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let id = ChipletId(1);
    let unused = ChipletId(2);
    let registry = Registry::new(vec![
        Signature { id, ports: 2 },
        Signature {
            id: unused,
            ports: 1,
        },
    ])?;
    let c = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 2,
            rows: vec![
                AffineWord::new(
                    7,
                    [WordTerm {
                        column: 0,
                        coefficient: 1 << 63,
                    }],
                ),
                AffineWord::column(1),
                AffineWord::new(
                    11,
                    [WordTerm {
                        column: 1,
                        coefficient: 31,
                    }],
                ),
                AffineWord::column(0),
            ],
        },
        invocations: vec![
            Invocation {
                chiplet: id,
                image_rows: vec![0, 1],
            },
            Invocation {
                chiplet: id,
                image_rows: vec![2, 3],
            },
        ],
    };
    let components = [c.clone(), c];
    let counts = [3, 0];
    let layout = SecondaryLayout::compile(&registry, &components, &counts)?;
    let frames = vec![vec![vec![u64::MAX, 17], vec![19, 23], vec![29, 31]], vec![]];
    let dense = layout.materialize(&frames)?;
    let weights: Vec<DenseWeights> = dense
        .iter()
        .map(|d| DenseWeights {
            id: d.id,
            ports: d
                .ports
                .iter()
                .enumerate()
                .map(|(p, port)| {
                    port.iter()
                        .enumerate()
                        .map(|(i, _)| E::new((i + 3 * p + 1) as u64, (5 * i + p + 7) as u64))
                        .collect()
                })
                .collect(),
        })
        .collect();
    let image_weights = layout.pullback(&weights)?;
    let target: E = dense
        .iter()
        .zip(&weights)
        .flat_map(|(d, w)| d.ports.iter().zip(&w.ports))
        .flat_map(|(d, w)| d.iter().zip(w))
        .map(|(&d, &w)| w * K(d))
        .sum();
    let mut compact_words = Vec::new();
    let mut compact_weights = Vec::new();
    let mut constant = E::ZERO;
    for (i, component) in components.iter().enumerate() {
        for (instance, frame) in frames[i].iter().enumerate() {
            let row_weights: Vec<_> = image_weights[i].iter().map(|row| row[instance]).collect();
            let pull = component.matrix.pullback(&row_weights)?;
            constant += pull.constant;
            compact_words.extend_from_slice(frame);
            compact_weights.extend(pull.words);
        }
    }
    let linear_target = target + constant;
    assert_eq!(
        linear_target,
        compact_words
            .iter()
            .zip(&compact_weights)
            .map(|(&w, &a)| a * K(w))
            .sum()
    );
    let domain = Digest([0x73; 32]);
    let started = std::time::Instant::now();
    let proof = word_opening::prove(domain, &compact_weights, linear_target, &compact_words)?;
    let prove_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = std::time::Instant::now();
    assert!(word_opening::verify(
        domain,
        &compact_weights,
        linear_target,
        &proof
    ));
    let verify_ms = started.elapsed().as_secs_f64() * 1000.;
    assert!(!word_opening::verify(
        domain,
        &compact_weights,
        linear_target + E::ONE,
        &proof
    ));
    assert!(!word_opening::verify(
        Digest([0x74; 32]),
        &compact_weights,
        linear_target,
        &proof
    ));
    let mut wrong_weights = compact_weights.clone();
    wrong_weights[0] += E::ONE;
    assert!(!word_opening::verify(
        domain,
        &wrong_weights,
        linear_target,
        &proof
    ));
    let mut wrong_words = compact_words.clone();
    wrong_words[0] ^= 1;
    let wrong_proof = word_opening::prove(domain, &compact_weights, linear_target, &wrong_words)?;
    assert!(!word_opening::verify(
        domain,
        &compact_weights,
        linear_target,
        &wrong_proof
    ));
    let mut extra = proof.clone();
    extra.push(0);
    assert!(!word_opening::verify(
        domain,
        &compact_weights,
        linear_target,
        &extra
    ));
    // Public padding is zero. A claim altered only on a padding cell has no
    // primary preimage and must fail the same opening target.
    let padding_weight = weights[0].ports[0][6];
    assert_ne!(padding_weight, E::ZERO);
    assert!(!word_opening::verify(
        domain,
        &compact_weights,
        linear_target + padding_weight,
        &proof
    ));
    println!(
        "{}",
        json!({"scope":"complete proof of word-linear transport only; chiplet relations not yet proved",
        "committed_words":compact_words.len(),"dense_live_invocations":layout.shapes()[0].live_instances,
        "dense_padded_invocations":layout.shapes()[0].padded_instances,"unvisited_chiplet_zero":dense[1].ports==vec![vec![0]],
        "proof_bytes":proof.len(),"prove_ms":prove_ms,"verify_ms":verify_ms,"accepted":true,
        "wrong_target_domain_weight_witness_padding_and_trailing_bytes_rejected":true})
    );
    println!("{}", chiplet_protocol_cases()?);
    println!("{}", arithmetic::run()?);
    println!("{}", transforms::run()?);
    println!("{}", bus::run()?);
    if let Some(source_path) = std::env::args().nth(1) {
        println!(
            "{}",
            dsl_link::run(&std::fs::read_to_string(&source_path)?)?
        );
        println!(
            "{}",
            canonical::run(&std::fs::read_to_string(source_path)?)?
        );
    }
    Ok(())
}
