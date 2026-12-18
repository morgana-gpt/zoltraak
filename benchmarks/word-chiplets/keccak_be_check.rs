//! Complete BE Keccak word-interface controls. No timing or SHA3 claim.
use primitives::field::F64;
use rcs::dsl::word::{
    self, AuxiliaryKind, Signature,
    link::{self, Boundary, PublicCall},
};
use rcs::word_chiplets::{
    keccak_be,
    keccak_state::{half_states, half_states_be, relation_holds_be},
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    permutation::{ComponentPorts, PermutationPlan, SchemaId, Side, TuplePort, TupleSchema},
    protocol::{KECCAK_F, KECCAK_F_BE, WordProgram},
    tiling::{ChipletId, ComponentImages, Invocation},
};
use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;

#[derive(Clone, Copy)]
enum Order {
    Le,
    Be,
}
impl Order {
    fn id(self) -> ChipletId {
        match self {
            Self::Le => KECCAK_F,
            Self::Be => KECCAK_F_BE,
        }
    }
    fn half(self, input: [u64; 25]) -> ([u64; 25], [u64; 25]) {
        match self {
            Self::Le => half_states(input),
            Self::Be => half_states_be(input),
        }
    }
}
fn independent_output(input: [u64; 25]) -> [u64; 25] {
    let mut native = input.map(u64::swap_bytes);
    keccak256::keccak_f(&mut native);
    native.map(u64::swap_bytes)
}
fn first() -> AffineWord {
    AffineWord::new(
        7,
        [WordTerm {
            column: 0,
            coefficient: 1 << 63,
        }],
    )
}
fn component(order: Order) -> ComponentImages {
    ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 75,
            rows: (0..75)
                .map(|column| {
                    if column == 0 {
                        first()
                    } else {
                        AffineWord::column(column)
                    }
                })
                .collect(),
        },
        invocations: vec![Invocation {
            chiplet: order.id(),
            image_rows: (0..75).collect(),
        }],
    }
}
fn component_frames(order: Order, count: u32) -> Vec<Vec<u64>> {
    (0..count)
        .map(|instance| {
            let raw: [u64; 25] = std::array::from_fn(|lane| {
                0xfedcba9876543211u64
                    .wrapping_mul(u64::from(instance) + lane as u64 + 1)
                    .rotate_left((lane * 7 % 64) as u32)
            });
            let mut input = raw;
            input[0] = (F64(1 << 63) * F64(raw[0])).0 ^ 7;
            let (midpoint, output) = order.half(input);
            if matches!(order, Order::Be) {
                assert_eq!(output, independent_output(input));
            }
            [raw.as_slice(), midpoint.as_slice(), output.as_slice()].concat()
        })
        .collect()
}
fn mode(program: WordProgram, mode: &str) -> WordProgram {
    match mode {
        "dense" => program,
        "factored" => program.with_factored_opening(),
        "staged" => program.with_staged_opening(),
        "bypass" => program.with_staged_native_bypass(),
        "fused" => program.with_fused_frontier_secondary(),
        _ => panic!("unknown control mode"),
    }
}
fn fixture(order: Order, count: u32, kind: &str) -> Outcome<(WordProgram, Frames)> {
    Ok((
        mode(WordProgram::new(vec![component(order)], vec![count])?, kind),
        vec![component_frames(order, count)],
    ))
}
fn native_oracle_controls() -> usize {
    assert_eq!(KECCAK_F_BE, ChipletId(18));
    assert_ne!(KECCAK_F, KECCAK_F_BE);
    let mut cases = 0;
    for lane in 0..25 {
        for bit in 0..64 {
            let mut input = [0; 25];
            input[lane] = 1 << bit;
            let (midpoint, output) = half_states_be(input);
            assert_eq!(output, independent_output(input));
            let row = [input.as_slice(), midpoint.as_slice(), output.as_slice()].concat();
            assert!(relation_holds_be(&row));
            cases += 1;
        }
    }
    let input = std::array::from_fn(|lane| 0x0102030405060708u64.rotate_left(lane as u32));
    let (midpoint, output) = half_states_be(input);
    let row = [input.as_slice(), midpoint.as_slice(), output.as_slice()].concat();
    assert!(relation_holds_be(&row));
    for port in 0..75 {
        let mut altered = row.clone();
        altered[port] ^= 1 << ((port * 11) % 64);
        assert!(!relation_holds_be(&altered), "native port {port}");
    }
    assert!(!relation_holds_be(&row[..74]));
    cases + 1
}
fn count_guard() -> Outcome<()> {
    let (midpoint, output) = half_states_be([0; 25]);
    let constant = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 0,
            rows: [vec![0; 25], midpoint.to_vec(), output.to_vec()]
                .concat()
                .into_iter()
                .map(|word| AffineWord::new(word, std::iter::empty()))
                .collect(),
        },
        invocations: vec![Invocation {
            chiplet: KECCAK_F_BE,
            image_rows: (0..75).collect(),
        }],
    };
    let count = (keccak_be::MAX_INSTANCES + 1) as u32;
    assert!(WordProgram::new(vec![constant], vec![count]).is_err());
    // Arithmetic family 18 must not turn unrelated permutation side 18 into
    // a Keccak family when the program contains no BE Keccak invocation.
    let plan = PermutationPlan::new(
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
        [ChipletId(18), ChipletId(19)],
    )?;
    assert!(
        WordProgram::new_with_permutation(
            vec![ComponentImages {
                matrix: ComponentMatrix {
                    witness_words: 0,
                    rows: vec![],
                },
                invocations: vec![],
            }],
            vec![count],
            plan,
        )
        .is_ok()
    );
    Ok(())
}
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("BE_SOURCE_JSON FRESH_OUTPUT_DIRECTORY".into());
    }
    let out = PathBuf::from(&args[1]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    let native_cases = native_oracle_controls();
    count_guard()?;
    let (mut complete_false, mut malformed, mut wrong_key) = (0, 0, 0);
    let mut records = vec![];
    for (count, kind) in [
        (0, "staged"),
        (1, "dense"),
        (1, "factored"),
        (1, "staged"),
        (1, "bypass"),
        (1, "fused"),
        (3, "bypass"),
        (511, "staged"),
        (512, "staged"),
        (513, "staged"),
        (513, "bypass"),
        (513, "fused"),
    ] {
        let (program, frames) = fixture(Order::Be, count, kind)?;
        let proof = program.prove(&frames)?;
        assert!(program.verify(&proof), "honest BE {count}/{kind}");
        let file = format!("be-{count}-{kind}.proof");
        std::fs::write(out.join(&file), &proof)?;
        let mut trailing = proof.clone();
        trailing.push(0);
        assert!(!program.verify(&trailing));
        malformed += 1;
        if count == 1 && kind == "bypass" {
            for byte in [0, proof.len() / 2, proof.len() - 1] {
                let mut altered = proof.clone();
                altered[byte] ^= 1;
                assert!(!program.verify(&altered), "changed proof byte {byte}");
                malformed += 1;
            }
            for column in [0, 25, 50] {
                let mut altered = frames.clone();
                altered[0][0][column] ^= 1 << 17;
                let false_proof = program.prove(&altered)?;
                assert!(!program.verify(&false_proof), "raw port {column}");
                std::fs::write(out.join(format!("false-port-{column}.proof")), false_proof)?;
                complete_false += 1;
            }
            let mut wrong_order = frames.clone();
            let mut input: [u64; 25] = wrong_order[0][0][..25].try_into()?;
            input[0] = (F64(1 << 63) * F64(input[0])).0 ^ 7;
            let (midpoint, output) = half_states(input);
            wrong_order[0][0][25..50].copy_from_slice(&midpoint);
            wrong_order[0][0][50..75].copy_from_slice(&output);
            let false_proof = program.prove(&wrong_order)?;
            assert!(
                !program.verify(&false_proof),
                "unconverted LE endpoint words"
            );
            complete_false += 1;
            let (le_program, _) = fixture(Order::Le, count, kind)?;
            assert!(!le_program.verify(&proof), "BE proof under LE key");
            let (le_frames_program, le_frames) = fixture(Order::Le, count, kind)?;
            let le_proof = le_frames_program.prove(&le_frames)?;
            assert!(le_frames_program.verify(&le_proof));
            assert!(!program.verify(&le_proof), "LE proof under BE key");
            wrong_key += 2;
        }
        if count == 511 || count == 513 && kind == "staged" {
            let mut altered = frames.clone();
            altered[0][count as usize - 1][25 + 24] ^= 1 << 63;
            assert!(!program.verify(&program.prove(&altered)?));
            complete_false += 1;
        }
        if count == 1 && kind == "fused" {
            let mut altered = frames.clone();
            altered[0][0][25 + 7] ^= 1 << 17;
            assert!(!program.verify(&program.prove(&altered)?));
            complete_false += 1;
        }
        records.push(json!({"kind":"raw_BE", "count":count,"mode":kind,
            "proof_file":file,"proof_bytes":proof.len(),"verified":true}));
        eprintln!("BE {count}/{kind} accepted");
    }
    // Distinct LE/BE dense batches share one authenticated word session.
    let mixed = mode(
        WordProgram::new(vec![component(Order::Le), component(Order::Be)], vec![3, 1])?,
        "staged",
    );
    let mixed_frames = vec![
        component_frames(Order::Le, 3),
        component_frames(Order::Be, 1),
    ];
    let mixed_proof = mixed.prove(&mixed_frames)?;
    assert!(mixed.verify(&mixed_proof));
    std::fs::write(out.join("mixed-le3-be1.proof"), &mixed_proof)?;
    for (component, column) in [(0, 25), (1, 50)] {
        let mut altered = mixed_frames.clone();
        altered[component][0][column] ^= 1;
        assert!(!mixed.verify(&mixed.prove(&altered)?));
        complete_false += 1;
    }
    records.push(json!({"kind":"mixed_LE_BE","counts":[3,1],
        "mode":"staged","proof_bytes":mixed_proof.len(),"verified":true}));

    // Exercise the actual Lean JSON tag, compiler auxiliaries, inline
    // specialization and exact callable receipts from the control-only source.
    let sources = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    assert_eq!(sources.len(), 1);
    let source = &sources[0];
    assert_eq!(source.witness_words(), 75);
    assert_eq!(source.images()?.matrix.rows.len(), 75);
    assert_eq!(source.chiplets().len(), 1);
    assert_eq!(source.chiplets()[0].signature, Signature::KeccakFBE);
    let midpoint_columns: Vec<_> = source
        .layout()
        .iter()
        .filter_map(|word| match word.auxiliary_kind {
            Some(AuxiliaryKind::KeccakMidpointBE { lane }) => {
                assert!(word.name.is_none());
                Some((lane, word.column as usize))
            }
            _ => None,
        })
        .collect();
    assert_eq!(midpoint_columns.len(), 25);
    let (mut frames, mut calls) = (vec![], vec![]);
    for instance in 0..3 {
        let input = std::array::from_fn(|lane| {
            ((instance * 25 + lane) as u64).wrapping_mul(0x9e3779b97f4a7c15)
        });
        let execution = source.generate(&input)?;
        let output = independent_output(input);
        assert_eq!(execution.outputs, output);
        assert_eq!(execution.returns, output);
        assert_eq!(execution.source_trace.len(), 50);
        assert!(source.check_native_relations(&execution.frame)?);
        frames.push(execution.frame);
        calls.push(PublicCall {
            callee: "keccak_f1600_be_control".into(),
            arguments: input.to_vec(),
            results: output.to_vec(),
        });
    }
    let program = link::program(
        &sources,
        &[3],
        &Boundary {
            calls,
            ..Default::default()
        },
    )?
    .with_staged_native_bypass();
    let frames = vec![frames];
    let proof = program.prove(&frames)?;
    assert!(program.verify(&proof));
    std::fs::write(out.join("be-dsl-receipts.proof"), &proof)?;
    let mut altered = frames.clone();
    altered[0][0][midpoint_columns[7].1] ^= 1 << 17;
    assert!(!source.check_native_relations(&altered[0][0])?);
    assert!(!program.verify(&program.prove(&altered)?));
    complete_false += 1;
    // A different, fully valid BE permutation must still fail the retained
    // caller's exact input/output receipt; local relation validity is not
    // authority to replace the call's arguments.
    let mut replaced = frames.clone();
    let mut other_input: [u64; 25] = replaced[0][0][..25].try_into()?;
    other_input[2] ^= 1 << 39;
    replaced[0][0] = source.generate(&other_input)?.frame;
    assert!(source.check_native_relations(&replaced[0][0])?);
    let false_receipt = program.prove(&replaced)?;
    assert!(!program.verify(&false_receipt));
    std::fs::write(out.join("false-call-receipt.proof"), false_receipt)?;
    complete_false += 1;
    records.push(
        json!({"kind":"exported_BE_DSL_with_call_receipts","count":3,
        "primary_words_per_call":75,"images_per_call":75,
        "hidden_midpoint_words":25,"source_trace_words":50,
        "proof_bytes":proof.len(),"verified":true}),
    );
    let report = json!({
        "scope":"explicit BE Keccak GKR specialization and actual global commitment/transport; no EVM SHA3 or sponge claim",
        "native_basis_cases":native_cases,"native_changed_port_rejections":75,
        "valid_complete_proofs":records.len()+1,
        "generated_complete_false_proof_rejections":complete_false,
        "malformed_or_trailing_rejections":malformed,"wrong_public_key_rejections":wrong_key,
        "BE_count_ceiling_rejections":1,"unrelated_side18_capacity_preserved":true,
        "native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
        "allocator":"system","records":records
    });
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
