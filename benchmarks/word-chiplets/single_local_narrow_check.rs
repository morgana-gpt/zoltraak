//! Finite integer-product lowering and the original tiny MSTORE segment.
//! StockMixedProgram remains an intermediate correctness endpoint, not a bench.
#[path = "single_local_evm_check.rs"]
mod gate;
use rcs::{
    K,
    description::Relation,
    dsl::word::{
        self, Compiled, Execution,
        link::{Boundary, PublicCall},
        single_local::{self, LoweredLocal},
        single_tiling::{StockMixedProgram, StockMixedProof},
    },
};
use serde_json::json;
use std::{collections::BTreeMap, path::Path};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

fn expr(name: &str, coefficient: u64, constant: u64) -> serde_json::Value {
    json!({"constant":constant,"terms":[{"register":name,"coefficient":coefficient}]})
}
fn probe(nonunit: bool) -> Outcome<Compiled> {
    let left = expr(
        "left",
        if nonunit { 0xfedcba9876543211 } else { 1 },
        u64::from(nonunit) * 7,
    );
    let right = expr(
        "right",
        if nonunit { 0x8765432101234567 } else { 1 },
        u64::from(nonunit) * 3,
    );
    let source = json!([{"schemaVersion":2,"name":"single_local_narrow_reference",
        "inputs":[{"name":"left","role":"Actual source operand"},{"name":"right","role":"Actual source operand"}],
        "instructions":[{"results":[{"name":"product","role":"Complete integer product"}],"operation":{"narrowMul21":{"left":left,"right":right}}}],
        "assertions":[],"outputs":[],"sends":[],"receives":[],"calls":[],
        "callable":{"name":"narrow_reference","arguments":[expr("left",1,0),expr("right",1,0)]},
        "returns":[expr("product",1,0)]}]);
    Ok(word::compile_library(&source.to_string(), &BTreeMap::new())?.remove(0))
}
fn raw(value: u64, nonunit: bool, right: bool) -> u64 {
    if nonunit {
        (K(if right {
            0x8765432101234567
        } else {
            0xfedcba9876543211
        })
        .inv()
            * K(value ^ if right { 3 } else { 7 }))
        .0
    } else {
        value
    }
}
fn shape(local: &LoweredLocal) -> serde_json::Value {
    let rows = match &local.component.relation {
        Relation::R1cs { constraints } | Relation::MixedR1cs { constraints, .. } => constraints,
        _ => panic!("narrow needs Boolean rows"),
    };
    let forms = rows.left.iter().chain(&rows.right).chain(&rows.add);
    let term_count: usize = forms.clone().map(|form| form.terms.len()).sum();
    let largest_form = forms.map(|form| form.terms.len()).max().unwrap_or(0);
    json!({"backend_words":local.component.witness_words,"Boolean_rows":rows.left.len(),
        "nonlinear_rows":rows.left.iter().zip(&rows.right).filter(|(a,b)|!a.terms.is_empty()&&!b.terms.is_empty()).count(),
        "affine_wire_terms":term_count,"largest_affine_form_terms":largest_form,
        "backend_auxiliary_words":local.backend_auxiliary_projections.len()})
}
fn false_backend(
    program: &StockMixedProgram,
    frames: Vec<Vec<Vec<u64>>>,
) -> Outcome<StockMixedProof> {
    let (header, words) =
        rcs::verifier::pack_frames(program.verifier().program(), &frames, vec![])?;
    let bytes = program
        .verifier()
        .prove_owned(program.statement(), &header, words)?;
    let proof = StockMixedProof { header, bytes };
    assert!(!program.verify(&proof));
    Ok(proof)
}
fn assign(inputs: &mut BTreeMap<String, u64>, prefix: &str, limbs: [u64; 4]) {
    for (index, value) in limbs.into_iter().enumerate() {
        inputs.insert(format!("{prefix}_{index}"), value);
    }
}
fn execute(source: &Compiled, inputs: &BTreeMap<String, u64>) -> Outcome<Execution> {
    let values = source
        .source()
        .inputs
        .iter()
        .map(|input| {
            inputs
                .get(&input.name)
                .copied()
                .unwrap_or_else(|| panic!("{} missing {}", source.source().name, input.name))
        })
        .collect::<Vec<_>>();
    Ok(source.generate(&values)?)
}
fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 3 {
        return Err("CATALOGUE TINY_VECTOR FRESH_OUTPUT".into());
    }
    let out = Path::new(&args[2]);
    std::fs::create_dir(out)?;
    let all = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    let mut summary = vec![];
    let mut seed = 0x6e6172726f772d32u64;
    let mut pairs = vec![
        (0, 0),
        (0, (1 << 21) - 1),
        (1, 1),
        ((1 << 21) - 1, (1 << 21) - 1),
        (1 << 20, (1 << 21) - 1),
    ];
    for bit in 0..21 {
        pairs.push((1 << bit, 1 << (20 - bit)));
    }
    for _ in 0..16 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let a = seed & ((1 << 21) - 1);
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        pairs.push((a, seed & ((1 << 21) - 1)));
    }
    let (mut output_bit_controls, mut auxiliary_bit_controls, mut range_controls, mut false_proofs) =
        (0, 0, 0, 0);
    for nonunit in [false, true] {
        let source = probe(nonunit)?;
        let local = single_local::lower(&source)?;
        assert_eq!(
            local.component.witness_words,
            source.witness_words() as u32 + 14
        );
        let mut frames = vec![];
        let mut boundary = Boundary::default();
        for &(a, b) in &pairs {
            let input = [raw(a, nonunit, false), raw(b, nonunit, true)];
            let execution = source.generate(&input)?;
            assert_eq!(
                execution.returns,
                vec![a * b],
                "literal u64 reference product"
            );
            assert!(gate::compare(&source, &local, &execution.frame)?);
            for bit in 0..42 {
                let mut changed = execution.frame.clone();
                changed[2] ^= 1 << bit;
                assert!(!gate::compare(&source, &local, &changed)?);
                output_bit_controls += 1;
            }
            boundary.calls.push(PublicCall {
                callee: "narrow_reference".into(),
                arguments: input.to_vec(),
                results: vec![a * b],
            });
            frames.push(execution.frame);
        }
        let mut backend = local.project_frame(&frames[3])?;
        for auxiliary in &local.backend_auxiliary_projections {
            for bit in 0..64 {
                backend[auxiliary.backend_column as usize] ^= 1 << bit;
                assert!(!gate::admitted(&local, &backend));
                backend[auxiliary.backend_column as usize] ^= 1 << bit;
                auxiliary_bit_controls += 1;
            }
        }
        for (a, b) in [(1 << 21, 1), (1, 1 << 21), (u64::MAX, 1), (1, u64::MAX)] {
            let invalid = source.evaluate(&[raw(a, nonunit, false), raw(b, nonunit, true)])?;
            assert!(!gate::compare(&source, &local, &invalid.frame)?);
            range_controls += 1;
        }
        for bit in 42..64 {
            let mut changed = frames[3].clone();
            changed[2] ^= 1 << bit;
            assert!(!gate::compare(&source, &local, &changed)?);
            range_controls += 1;
        }
        let program = StockMixedProgram::new(
            std::slice::from_ref(&source),
            &[frames.len() as u32],
            &boundary,
            1,
        )?;
        let proof = program.prove(&[frames.clone()])?;
        assert!(program.verify(&proof));
        std::fs::write(
            out.join(format!("narrow-{nonunit}.json")),
            serde_json::to_vec(&proof)?,
        )?;
        // Public output is changed too: rejection must come from local arithmetic.
        for bit in [0, 42] {
            let mut changed = frames.clone();
            changed[3][2] ^= 1 << bit;
            let mut changed_boundary = boundary.clone();
            changed_boundary.calls[3].results[0] ^= 1 << bit;
            let invalid = StockMixedProgram::new(
                std::slice::from_ref(&source),
                &[frames.len() as u32],
                &changed_boundary,
                1,
            )?;
            let false_proof = invalid.prove(&[changed])?;
            assert!(!invalid.verify(&false_proof));
            false_proofs += 1;
            std::fs::write(
                out.join(format!("narrow-{nonunit}-false-output-{bit}.json")),
                serde_json::to_vec(&false_proof)?,
            )?;
        }
        let mut changed = program.project_frames(&[frames.clone()])?;
        changed[0][3][local.backend_auxiliary_projections[0].backend_column as usize] ^= 1;
        let false_proof = false_backend(&program, changed)?;
        false_proofs += 1;
        std::fs::write(
            out.join(format!("narrow-{nonunit}-false-aux.json")),
            serde_json::to_vec(&false_proof)?,
        )?;
        let invalid = source.evaluate(&[raw(1 << 21, nonunit, false), raw(1, nonunit, true)])?;
        let invalid_boundary = Boundary {
            calls: vec![PublicCall {
                callee: "narrow_reference".into(),
                arguments: invalid.frame[..2].to_vec(),
                results: vec![invalid.frame[2]],
            }],
            ..Boundary::default()
        };
        let invalid_program =
            StockMixedProgram::new(std::slice::from_ref(&source), &[1], &invalid_boundary, 1)?;
        let false_proof = invalid_program.prove(&[vec![invalid.frame]])?;
        assert!(!invalid_program.verify(&false_proof));
        false_proofs += 1;
        std::fs::write(
            out.join(format!("narrow-{nonunit}-false-operand.json")),
            serde_json::to_vec(&false_proof)?,
        )?;
        summary.push(json!({"nonunit_affine_ports":nonunit,"literal_reference_cases":pairs.len(),"shape":shape(&local),"proof_bytes":proof.bytes.len()}));
    }
    // Exactly the published original MSTORE segment; full 14-op replay is separate.
    let vector: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1])?)?;
    let hex = vector["execution_result"]["byteCode"]
        .as_str()
        .unwrap()
        .strip_prefix("0x")
        .unwrap();
    let code = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(code.len(), 74);
    assert_eq!(code[4], 0x52);
    assert_eq!(code[5], 0x60);
    let mut code_word = [0u64; 4];
    for (i, &byte) in code[..32].iter().enumerate() {
        code_word[3 - i / 8] |= u64::from(byte) << (8 * (7 - i % 8));
    }
    let client = all
        .iter()
        .find(|source| source.source().name == "opcode_MSTORE_0x52_aligned_grow")
        .unwrap()
        .clone();
    let helper = all
        .iter()
        .find(|source| source.source().name == "memory_grow")
        .unwrap()
        .clone();
    let mut inputs = BTreeMap::from_iter(
        [
            ("run", 3),
            ("frame", 5),
            ("code", 9),
            ("clock", 12),
            ("pc", 5),
            ("hot", 46 + (2 << 32)),
            ("code_size", 74),
            ("top_time", 11),
            ("lower_time", 10),
            ("memory_first_time", 0),
            ("code_time", 11),
            ("expanded_gas", 34),
        ]
        .map(|(name, value)| (name.into(), value)),
    );
    assign(&mut inputs, "code_word", code_word);
    assign(&mut inputs, "stack_top", [64, 0, 0, 0]);
    assign(&mut inputs, "stack_lower", [128, 0, 0, 0]);
    assign(&mut inputs, "memory_first", [0; 4]);
    let execution = execute(&client, &inputs)?;
    assert_eq!(execution.outputs, vec![128, 0, 0, 0]);
    assert_eq!(execution.calls.len(), 1);
    assert_eq!(
        execution.calls[0].arguments,
        vec![43, 0, 64, 0, 0, 0, 32, 0, 0, 0]
    );
    assert_eq!(execution.calls[0].results, vec![34, 3]);
    assert_eq!(
        execution.sends[0],
        vec![2, 0x60, 3, 13, 5, 9, 6, 34 + (3 << 43), 74]
    );
    assert!(
        execution
            .sends
            .contains(&vec![1, 0, 5, 2, 12, 128, 0, 0, 0])
    );
    let helper_execution = helper.generate(&execution.calls[0].arguments)?;
    assert_eq!(helper_execution.returns, execution.calls[0].results);
    let sources = vec![client, helper];
    let frames = vec![
        vec![execution.frame.clone()],
        vec![helper_execution.frame.clone()],
    ];
    let mut boundary = Boundary::default();
    boundary.resources.sends = execution.receives;
    boundary.resources.receives = execution.sends;
    for (source, visits) in sources.iter().zip(&frames) {
        let local = single_local::lower(source)?;
        for frame in visits {
            assert!(gate::compare(source, &local, frame)?);
        }
    }
    let program = StockMixedProgram::new(&sources, &[1, 1], &boundary, 1)?;
    let proof = program.prove(&frames)?;
    assert!(program.verify(&proof));
    std::fs::write(
        out.join("actual-mstore-growth.json"),
        serde_json::to_vec(&proof)?,
    )?;
    let mut changed = program.project_frames(&frames)?;
    changed[1][0]
        [program.lowered_locals()[1].backend_auxiliary_projections[0].backend_column as usize] ^= 1;
    let false_proof = false_backend(&program, changed)?;
    false_proofs += 1;
    std::fs::write(
        out.join("actual-mstore-false-square-aux.json"),
        serde_json::to_vec(&false_proof)?,
    )?;
    inputs.insert("expanded_gas".into(), 33);
    let forged = execute(&sources[0], &inputs)?;
    let forged_boundary = Boundary {
        resources: word::link::ResourceBoundary {
            sends: forged.receives,
            receives: forged.sends,
        },
        calls: vec![],
    };
    let invalid = StockMixedProgram::new(&sources, &[1, 1], &forged_boundary, 1)?;
    let false_proof = invalid.prove(&[vec![forged.frame], vec![helper_execution.frame]])?;
    assert!(!invalid.verify(&false_proof));
    false_proofs += 1;
    std::fs::write(
        out.join("actual-mstore-false-charging-receipt.json"),
        serde_json::to_vec(&false_proof)?,
    )?;
    let layouts = sources
        .iter()
        .zip(program.lowered_locals())
        .map(|(source, local)| {
            json!({"name":source.source().name,
        "source_words":source.witness_words(),"backend_shape":shape(local)})
        })
        .collect::<Vec<_>>();
    let report = json!({"scope":"Finite local Boolean integer multiplication and actual original MSTORE/memory growth segment through STOCK intermediate proof; no final raw-word endpoint, transaction validity or timing claim",
        "narrow_shapes":summary,"changed_product_bit_controls":output_bit_controls,"changed_auxiliary_bit_controls":auxiliary_bit_controls,
        "high_range_controls":range_controls,"generated_false_proofs_rejected":false_proofs,"accepted_complete_proofs":3,
        "actual_MSTORE":{"execution_gas":12,"original_message_execution_gas":52,"memory_expand_results":[34,3],"RAM_cell_2":[128,0,0,0],
            "source_layouts":layouts,"proof_bytes":proof.bytes.len(),"boundary":"Actual segment incoming/outgoing control, stack, RAM and code histories explicitly public; memory helper receipt closed internally"}});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
