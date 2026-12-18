//! Exact old/new host-generation comparison, including actual protocol checks.
#[path = "evm_loop_trace.rs"]
mod trace;
use rcs::dsl::word as reference;
use rcs_candidate::dsl::word as candidate;
use serde_json::json;
use std::{collections::BTreeMap, path::Path};

fn equal_execution(a: &reference::Execution, b: &candidate::Execution) {
    assert_eq!(a.frame, b.frame);
    assert_eq!(a.source_trace, b.source_trace);
    assert_eq!(a.outputs, b.outputs);
    assert_eq!(a.sends, b.sends);
    assert_eq!(a.receives, b.receives);
    assert_eq!(a.returns, b.returns);
    assert_eq!(a.admitted, b.admitted);
    assert_eq!(a.calls.len(), b.calls.len());
    for (a, b) in a.calls.iter().zip(&b.calls) {
        assert_eq!(a.callee, b.callee);
        assert_eq!(a.arguments, b.arguments);
        assert_eq!(a.results, b.results);
    }
}
fn equal_evaluation(a: &reference::Compiled, b: &candidate::Compiled, inputs: &[u64]) -> bool {
    match (a.evaluate(inputs), b.evaluate(inputs)) {
        (Ok(a), Ok(b)) => {
            equal_execution(&a, &b);
            a.admitted
        }
        (Err(a), Err(b)) => {
            assert_eq!(a.to_string(), b.to_string());
            false
        }
        _ => panic!("different evaluation/error result"),
    }
}
fn probe() -> String {
    let var = |name: &str| json!({"constant":0,"terms":[{"register":name,"coefficient":1}]});
    let named = |name: &str| json!({"name":name,"role":"Differential host-arithmetic control"});
    serde_json::to_string(&json!([{"schemaVersion":2,"name":"host_field_control",
        "inputs":[named("value"),named("left"),named("right")],
        "instructions":[{"results":[named("product")],"operation":{"fieldMul":{"left":var("left"),"right":var("right")}}},
            {"results":[named("zero")],"operation":{"isZero64":{"value":var("value")}}}],
        "assertions":[],"outputs":[],"sends":[],"receives":[],"calls":[],"returns":[]}])).unwrap()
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
    let json = std::fs::read_to_string(&args[0])?;
    let old = reference::compile_library(&json, &BTreeMap::new())?;
    let new = candidate::compile_library(&json, &BTreeMap::new())?;
    assert_eq!(old.len(), new.len());
    for (a, b) in old.iter().zip(&new) {
        assert_eq!(a.public_description(), b.public_description());
    }
    let mut field_cases = 0;
    let probe = probe();
    let a = reference::compile_library(&probe, &BTreeMap::new())?;
    let b = candidate::compile_library(&probe, &BTreeMap::new())?;
    assert_eq!(a[0].public_description(), b[0].public_description());
    for index in 0..4096u64 {
        let value = if index % 17 == 0 {
            0
        } else {
            index
                .wrapping_mul(0x9e3779b97f4a7c15)
                .rotate_left((index % 64) as u32)
        };
        let input = [
            value,
            value.rotate_left(17) ^ u64::MAX,
            index.wrapping_mul(0xd6e8feb86659fd93),
        ];
        let original = a[0].generate(&input)?;
        let changed = b[0].generate(&input)?;
        equal_execution(&original, &changed);
        for column in 3..original.frame.len() {
            let mut bad = original.frame.clone();
            bad[column] ^= 1;
            assert_eq!(
                a[0].check_native_relations(&bad)?,
                b[0].check_native_relations(&bad)?
            );
            let free_zero_inverse = value == 0
                && matches!(
                    a[0].layout()[column].auxiliary_kind,
                    Some(reference::AuxiliaryKind::ZeroTestInverse)
                );
            assert_eq!(b[0].check_native_relations(&bad)?, free_zero_inverse);
        }
        field_cases += 1;
    }
    let (mut visits, mut input_controls, mut rejected_inputs) = (0, 0, 0);
    let mut proof_records = vec![];
    for iterations in [1, 65, 4096] {
        let witness = trace::generate(&old, iterations, 101)?;
        for ((a, b), frames) in old.iter().zip(&new).zip(&witness.frames) {
            for frame in frames {
                let inputs = &frame[..a.source().inputs.len()];
                let original = a.generate(inputs)?;
                let changed = b.generate(inputs)?;
                equal_execution(&original, &changed);
                assert_eq!(&changed.frame, frame);
                visits += 1;
            }
            if let Some(frame) = frames.first() {
                let inputs = &frame[..a.source().inputs.len()];
                for (column, input) in a.source().inputs.iter().enumerate() {
                    if [
                        "hot",
                        "clock",
                        "pc",
                        "top_time",
                        "lower_time",
                        "code_time",
                        "source_opcode",
                    ]
                    .contains(&input.name.as_str())
                    {
                        for value in [0, u64::MAX] {
                            let mut changed = inputs.to_vec();
                            changed[column] = value;
                            rejected_inputs += usize::from(!equal_evaluation(a, b, &changed));
                            input_controls += 1;
                        }
                    }
                }
                let short = &inputs[..inputs.len() - 1];
                assert!(!equal_evaluation(a, b, short));
                input_controls += 1;
                rejected_inputs += 1;
            }
        }
        let counts: Vec<_> = witness
            .frames
            .iter()
            .map(|frames| frames.len() as u32)
            .collect();
        let boundary: candidate::link::Boundary =
            serde_json::from_value(serde_json::to_value(&witness.boundary)?)?;
        let original = reference::link::program(&old, &counts, &witness.boundary)?
            .with_fused_frontier_secondary();
        let changed =
            candidate::link::program(&new, &counts, &boundary)?.with_fused_frontier_secondary();
        let proof = original.prove(&witness.frames)?;
        let other = changed.prove(&witness.frames)?;
        assert_eq!(proof, other);
        assert!(original.verify(&proof));
        assert!(changed.verify(&other));
        std::fs::write(out.join(format!("iterations-{iterations}.proof")), &proof)?;
        let mut controls = vec![];
        if iterations == 65 {
            let (component, visit) = witness.first_add;
            let column = old[component]
                .layout()
                .iter()
                .find(|word| word.name.as_deref() == Some("arithmetic_result_0"))
                .unwrap()
                .column as usize;
            let mut bad = witness.frames.clone();
            bad[component][visit][column] ^= 1;
            let false_old = original.prove(&bad)?;
            let false_new = changed.prove(&bad)?;
            assert_eq!(false_old, false_new);
            assert!(!original.verify(&false_old));
            assert!(!changed.verify(&false_new));
            std::fs::write(out.join("false-ADD-result.proof"), &false_new)?;
            controls.push("changed actual ADD result");
            let jump = old
                .iter()
                .position(|source| source.source().name == "opcode_JUMPI_0x57_variant_1")
                .unwrap();
            let column = old[jump]
                .layout()
                .iter()
                .find(|word| word.name.as_deref() == Some("condition_zero"))
                .unwrap()
                .column as usize;
            let mut bad = witness.frames.clone();
            bad[jump][0][column] ^= 1;
            let false_old = original.prove(&bad)?;
            let false_new = changed.prove(&bad)?;
            assert_eq!(false_old, false_new);
            assert!(!original.verify(&false_old));
            assert!(!changed.verify(&false_new));
            std::fs::write(out.join("false-JUMPI-condition.proof"), &false_new)?;
            controls.push("changed actual JUMPI condition flag");
            let mut bad_boundary = witness.boundary.clone();
            let result = bad_boundary
                .resources
                .receives
                .iter_mut()
                .find(|tuple| tuple[0] == 1 && tuple[1] == 3 && tuple[3] == 0)
                .unwrap();
            result[5] ^= 1;
            let new_boundary: candidate::link::Boundary =
                serde_json::from_value(serde_json::to_value(&bad_boundary)?)?;
            let bad_old = reference::link::program(&old, &counts, &bad_boundary)?
                .with_fused_frontier_secondary();
            let bad_new = candidate::link::program(&new, &counts, &new_boundary)?
                .with_fused_frontier_secondary();
            let false_old = bad_old.prove(&witness.frames)?;
            let false_new = bad_new.prove(&witness.frames)?;
            assert_eq!(false_old, false_new);
            assert!(!bad_old.verify(&false_old));
            assert!(!bad_new.verify(&false_new));
            std::fs::write(out.join("false-public-result.proof"), &false_new)?;
            controls.push("changed actual public final accumulator");
        }
        proof_records.push(json!({"iterations":iterations,"proof_bytes":proof.len(),"exact_proof_bytes":true,"verified_both":true,"generated_false_proof_controls":controls}));
    }
    let report = json!({"scope":"Exact differential host generation, all source outputs/tuples/admission and complete unchanged protocol proofs; no skipped checks or changed witness representation",
        "catalogue_components_equal":old.len(),"field_multiply_inverse_cases":field_cases,
        "actual_opcode_visits_compared":visits,"altered_input_or_arity_controls":input_controls,
        "rejected_altered_inputs_or_arities":rejected_inputs,"proofs":proof_records});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
