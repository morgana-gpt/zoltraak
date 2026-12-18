//! Local row equivalence and genuine existing opcode execution, no timing claim.
#[path = "evm_loop_trace.rs"]
mod trace;
use rcs::{
    E, K,
    description::{AffineBit, FieldAffine, Relation},
    dsl::word::{
        self, Compiled,
        single_local::{self, LoweredLocal},
        single_tiling::StockMixedProgram,
    },
    word_chiplets::matrix::AffineWord,
};
use serde_json::json;
use std::{collections::BTreeMap, path::Path};
fn bit(form: &AffineBit, frame: &[u64]) -> bool {
    form.terms.iter().fold(form.constant, |value, &wire| {
        value ^ (frame[wire as usize / 64] >> (wire % 64) & 1 != 0)
    })
}
fn field(form: &FieldAffine, frame: &[u64], prefix: Option<u32>) -> E {
    form.terms.iter().fold(
        E::new(form.constant[0], form.constant[1]),
        |value, &(column, coefficient)| {
            let input = if let Some(prefix) = prefix {
                if column < 64 * prefix {
                    frame[column as usize / 64] >> (column % 64) & 1
                } else {
                    frame[(prefix + column - 64 * prefix) as usize]
                }
            } else {
                frame[column as usize]
            };
            value + E::new(coefficient[0], coefficient[1]) * K(input)
        },
    )
}
pub(crate) fn admitted(local: &LoweredLocal, frame: &[u64]) -> bool {
    let boolean = match &local.component.relation {
        Relation::R1cs { constraints } | Relation::MixedR1cs { constraints, .. } => constraints
            .left
            .iter()
            .zip(&constraints.right)
            .zip(&constraints.add)
            .all(|((a, b), c)| !(bit(a, frame) & bit(b, frame)) ^ bit(c, frame)),
        _ => true,
    };
    let native = local.native_word_rows.iter().all(|[a, b, c]| {
        field(a, frame, None) * field(b, frame, None) + field(c, frame, None) == E::ZERO
    });
    let legacy = match &local.component.relation {
        Relation::MixedR1cs {
            rows,
            boolean_words,
            ..
        } => rows.iter().all(|[a, b, c]| {
            field(a, frame, Some(*boolean_words)) * field(b, frame, Some(*boolean_words))
                + field(c, frame, Some(*boolean_words))
                == E::ZERO
        }),
        Relation::FieldR1cs { rows } => rows.iter().all(|[a, b, c]| {
            field(a, frame, None) * field(b, frame, None) + field(c, frame, None) == E::ZERO
        }),
        _ => true,
    };
    assert_eq!(
        native, legacy,
        "word-native and reconstructed legacy field rows"
    );
    boolean && native
}
fn affine(value: &AffineWord, frame: &[u64]) -> u64 {
    value.terms.iter().fold(value.constant, |sum, term| {
        sum ^ (K(term.coefficient) * K(frame[term.column as usize])).0
    })
}
pub(crate) fn compare(
    source: &Compiled,
    local: &LoweredLocal,
    original: &[u64],
) -> trace::Outcome<bool> {
    let projected = local.project_frame(original)?;
    assert_eq!(local.restore_frame(&projected)?, original);
    let expected = source.check_native_relations(original)?;
    assert_eq!(
        admitted(local, &projected),
        expected,
        "{}",
        source.source().name
    );
    for view in source.sends().iter().chain(source.receives()).flatten() {
        assert_eq!(
            local.tuple_word(view)?.evaluate(&projected),
            affine(view, original)
        );
        assert_eq!(
            field(&local.native_word_affine(view)?, &projected, None),
            E::new(affine(view, original), 0)
        );
    }
    Ok(expected)
}
fn expr(name: &str, coefficient: u64, constant: u64) -> serde_json::Value {
    json!({"constant":constant,"terms":[{"register":name,"coefficient":coefficient}]})
}
fn probe(mask: Option<word::MaskKind>, nonunit: bool) -> trace::Outcome<Compiled> {
    let coefficient = if nonunit { 0xfedcba9876543211 } else { 1 };
    let names = if mask.is_some() {
        vec!["amount"]
    } else {
        vec!["code0", "code1", "code2", "code3", "index"]
    };
    let operation = if let Some(kind) = mask {
        json!({"mask64":{"amount":expr("amount",coefficient,7*u64::from(nonunit)),"kind":kind}})
    } else {
        json!({"codeByte":{"code":(0..4).map(|i|expr(&format!("code{i}"),if i==0 {coefficient} else {1},0)).collect::<Vec<_>>(),"index":expr("index",1,0)}})
    };
    let source = json!([{"schemaVersion":2,"name":"single_local_control","inputs":names.iter().map(|name|json!({"name":name,"role":"Actual source operand"})).collect::<Vec<_>>(),
        "instructions":[{"results":[{"name":"result","role":"Actual source result"}],"operation":operation}],
        "assertions":[],"outputs":[],"sends":[],"receives":[],"calls":[],"returns":[]}]);
    Ok(word::compile_library(&source.to_string(), &BTreeMap::new())?.remove(0))
}
fn main() -> trace::Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("CATALOGUE FRESH_OUTPUT".into());
    }
    let out = Path::new(&args[1]);
    std::fs::create_dir(out)?;
    let all = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    let (mut supported, mut unsupported, mut decisions) = (vec![], vec![], 0);
    for source in &all {
        let local = match single_local::lower(source) {
            Ok(local) => local,
            Err(error) => {
                unsupported.push(json!({"name":source.source().name,"reason":error.to_string()}));
                continue;
            }
        };
        for variant in 0..3u64 {
            let inputs = (0..source.source().inputs.len())
                .map(|i| match variant {
                    0 => 0,
                    1 => u64::MAX,
                    _ => (i as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15),
                })
                .collect::<Vec<_>>();
            let execution = source.evaluate(&inputs)?;
            compare(source, &local, &execution.frame)?;
            decisions += 1;
        }
        supported.push(json!({"name":source.source().name,"original_words":source.witness_words(),"backend_words":local.component.witness_words,
            "added_words":local.backend_to_original().iter().filter(|x|x.is_none()).count(),"boolean_words":local.boolean_words(),"native_rows":local.native_word_rows.len()}));
    }
    let (mut mask_cases, mut byte_cases, mut free_padding_controls) = (0, 0, 0);
    for nonunit in [false, true] {
        for kind in [word::MaskKind::LowPrefix, word::MaskKind::LeftRetained] {
            let source = probe(Some(kind), nonunit)?;
            let local = single_local::lower(&source)?;
            assert_eq!(local.component.witness_words, source.witness_words() as u32);
            for amount in 0..64u64 {
                let input = if nonunit {
                    (K(0xfedcba9876543211).inv() * K(amount ^ 7)).0
                } else {
                    amount
                };
                let execution = source.generate(&[input])?;
                assert!(compare(&source, &local, &execution.frame)?);
                let mut bad = execution.frame.clone();
                *bad.last_mut().unwrap() ^= 1;
                assert!(!compare(&source, &local, &bad)?);
                mask_cases += 1;
            }
            let invalid_input = if nonunit {
                (K(0xfedcba9876543211).inv() * K(64 ^ 7)).0
            } else {
                64
            };
            let invalid = source.evaluate(&[invalid_input])?;
            assert!(!compare(&source, &local, &invalid.frame)?);
        }
        let source = probe(None, nonunit)?;
        let local = single_local::lower(&source)?;
        assert_eq!(
            local.component.witness_words,
            source.witness_words() as u32 + 4
        );
        for pattern in 0..3u64 {
            for index in 0..32 {
                let mut input = (0..4)
                    .map(|lane| match pattern {
                        0 => 0,
                        1 => u64::MAX,
                        _ => 0x0706050403020100u64.wrapping_add(0x0808080808080808u64 * lane),
                    })
                    .collect::<Vec<_>>();
                input.push(index);
                let execution = source.generate(&input)?;
                assert!(compare(&source, &local, &execution.frame)?);
                let mut bad = execution.frame.clone();
                *bad.last_mut().unwrap() ^= 1;
                assert!(!compare(&source, &local, &bad)?);
                let mut backend = local.project_frame(&execution.frame)?;
                let first = local.backend_auxiliary_projections[0].backend_column as usize;
                backend[first] ^= 1;
                assert!(!admitted(&local, &backend));
                backend[first] ^= 1;
                let last = local.backend_auxiliary_projections[3].backend_column as usize;
                backend[last] ^= 1 << 63;
                assert!(admitted(&local, &backend));
                assert_eq!(local.restore_frame(&backend)?, execution.frame);
                byte_cases += 1;
                free_padding_controls += 1;
            }
        }
        for index in [32, u64::MAX] {
            let execution = source.evaluate(&[1, 2, 3, 4, index])?;
            assert!(!compare(&source, &local, &execution.frame)?);
        }
    }
    let mut proofs = vec![];
    for iterations in [1, 3] {
        let witness = trace::generate(&all, iterations, 19)?;
        let selected = all
            .iter()
            .zip(&witness.frames)
            .enumerate()
            .filter_map(|(index, (_, frames))| (!frames.is_empty()).then_some(index))
            .collect::<Vec<_>>();
        let sources = selected
            .iter()
            .map(|&index| all[index].clone())
            .collect::<Vec<_>>();
        let frames = selected
            .iter()
            .map(|&index| witness.frames[index].clone())
            .collect::<Vec<_>>();
        let counts = frames
            .iter()
            .map(|frames| frames.len() as u32)
            .collect::<Vec<_>>();
        for (source, visits) in sources.iter().zip(&frames) {
            let local = single_local::lower(source)?;
            for frame in visits {
                assert!(compare(source, &local, frame)?);
            }
        }
        let program = StockMixedProgram::new(&sources, &counts, &witness.boundary, 1)?;
        let proof = program.prove(&frames)?;
        assert!(program.verify(&proof));
        std::fs::write(
            out.join(format!("actual-evm-{iterations}.json")),
            serde_json::to_vec(&proof)?,
        )?;
        let mut controls = vec![];
        if iterations == 1 {
            let add = sources
                .iter()
                .position(|source| source.source().name == "opcode_ADD_0x01_variant_1")
                .unwrap();
            let local = &program.lowered_locals()[add];
            let mut backend = program.project_frames(&frames)?;
            let first = local.backend_auxiliary_projections[0].backend_column as usize;
            backend[add][0][first] ^= 1;
            let (header, words) =
                rcs::verifier::pack_frames(program.verifier().program(), &backend, vec![])?;
            let bytes = program
                .verifier()
                .prove_owned(program.statement(), &header, words)?;
            assert!(
                !program.verify(&rcs::dsl::word::single_tiling::StockMixedProof { header, bytes })
            );
            controls.push("changed actual fetch mux wire");
            let mut bad = frames.clone();
            let column = sources[add]
                .layout()
                .iter()
                .find(|word| word.name.as_deref() == Some("arithmetic_result_0"))
                .unwrap()
                .column as usize;
            bad[add][0][column] ^= 1;
            assert!(!program.verify(&program.prove(&bad)?));
            controls.push("changed actual ADD result");
        }
        let original_words: usize = frames.iter().flatten().map(Vec::len).sum();
        let backend_words: usize = program
            .project_frames(&frames)?
            .iter()
            .flatten()
            .map(Vec::len)
            .sum();
        proofs.push(json!({"iterations":iterations,"opcode_visits":witness.opcode_visits,"gas_used":witness.gas_used,
            "active_source_components":sources.len(),"original_primary_words":original_words,"backend_primary_words_with_public_wrapper":backend_words,
            "proof_bytes":proof.bytes.len(),"accepted":true,"false_controls":controls}));
    }
    let report = json!({"scope":"Canonical compiler row equivalence and actual existing EVM arithmetic/stack/PUSH/JUMPI/STOP source via explicit STOCK intermediate mixed proof; native-word/Boolean-only-ring endpoint remains pending",
        "supported":supported,"unsupported":unsupported,"differential_admission_decisions":decisions,"mask_positive_cases":mask_cases,
        "CodeByte_positive_cases":byte_cases,"unused_upper_mux_bits_preserved":free_padding_controls,"actual_EVM_proofs":proofs});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
