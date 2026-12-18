//! Complete proof gate for the explicitly intermediate stock mixed wrapper.
use rcs::{
    dsl::word::{
        self,
        link::{Boundary, PublicCall},
        single_tiling::{StockMixedProgram, StockMixedProof},
    },
    verifier::pack_frames,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;

fn expression(name: &str) -> Value {
    json!({"constant":0,"terms":[{"register":name,"coefficient":1}]})
}
fn source(nonunit_port: bool) -> Outcome<word::Compiled> {
    let product_port = if nonunit_port {
        json!({"constant":13,"terms":[{"register":"product","coefficient":3}]})
    } else {
        expression("product")
    };
    let source = json!({"schemaVersion":2,"name":"mixed_add_and_native_field_product",
        "inputs":[{"name":"a","role":"First public operand"},{"name":"b","role":"Second public operand"}],
        "instructions":[
            {"results":[{"name":"sum","role":"Integer sum without overflow"}],
             "operation":{"add64":{"left":expression("a"),"right":expression("b"),"carryOut":false}}},
            {"results":[{"name":"product","role":"Native binary-field product"}],
             "operation":{"fieldMul":{"left":{"constant":7,"terms":[{"register":"a","coefficient":27}]},
                                        "right":{"constant":66,"terms":[{"register":"b","coefficient":1}]}}}}
        ],"assertions":[],"outputs":[
            {"name":"sum_result","role":"Integer result","value":expression("sum")},
            {"name":"field_result","role":"Field result","value":expression("product")}],
        "sends":[[{"constant":42,"terms":[]},expression("sum"),product_port]],
        "receives":[[{"constant":41,"terms":[]},expression("a"),expression("b")]],
        "callable":{"name":"mixed_relation","arguments":[expression("a"),expression("b")]},
        "calls":[],"returns":[expression("sum"),expression("product")]});
    let mut compiled =
        word::compile_library(&serde_json::to_string(&vec![source])?, &BTreeMap::new())?;
    Ok(compiled.remove(0))
}

fn positive(
    program: &StockMixedProgram,
    frames: &Frames,
    out: &Path,
    label: &str,
) -> Outcome<Value> {
    let proof = program.prove(frames)?;
    assert!(program.verify(&proof), "valid {label} rejected");
    let mut trailing = proof.clone();
    trailing.bytes.push(0);
    assert!(!program.verify(&trailing));
    std::fs::write(
        out.join(format!("{label}.proof.json")),
        serde_json::to_vec(&proof)?,
    )?;
    Ok(
        json!({"label":label,"accepted":true,"proof_bytes":proof.bytes.len(),"header":proof.header,
        "native_rows":program.lowered_locals()[0].native_word_rows.len(),
        "boolean_words":program.lowered_locals()[0].boolean_words(),
        "component":program.source().components[0]}),
    )
}

/// Build actual malformed proof bytes directly from the old physical frame.
/// This bypasses any source witness/admission check and isolates constraints.
fn false_proof(
    program: &StockMixedProgram,
    valid: &Frames,
    malformed: &Frames,
    bad_marker: bool,
    out: &Path,
    label: &str,
) -> Outcome<Value> {
    let mut projected = program.project_frames(valid)?;
    for (component, (good, bad)) in valid.iter().zip(malformed).enumerate() {
        for (visit, (_, bad)) in good.iter().zip(bad).enumerate() {
            for (original, &backend) in program.lowered_locals()[component]
                .original_to_backend()
                .iter()
                .enumerate()
            {
                projected[component][visit][backend as usize] = bad[original];
            }
        }
    }
    if bad_marker {
        projected.last_mut().unwrap()[0][0] ^= 1;
    }
    let (header, words) = pack_frames(program.verifier().program(), &projected, vec![])?;
    let bytes = program
        .verifier()
        .prove_owned(program.statement(), &header, words)?;
    let proof = StockMixedProof { header, bytes };
    assert!(!program.verify(&proof), "accepted false {label}");
    std::fs::write(
        out.join(format!("{label}.proof.json")),
        serde_json::to_vec(&proof)?,
    )?;
    Ok(
        json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.bytes.len()}),
    )
}

fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 2 {
        return Err("single_tiling_bridge_check FRESH_OUTPUT".into());
    }
    let out = Path::new(&args[1]);
    std::fs::create_dir_all(out)?;
    let mut positives = vec![];
    let mut negatives = vec![];
    for (count, nonunit) in [(1u32, false), (3, false), (65, false), (3, true)] {
        let compiled = vec![source(nonunit)?];
        let mut frames = vec![vec![]];
        let mut boundary = Boundary::default();
        for index in 0..count {
            let a = 5 + u64::from(index);
            let b = 7 + 2 * u64::from(index);
            let execution = compiled[0].generate(&[a, b])?;
            assert_eq!(execution.outputs[0], a + b);
            assert_eq!(
                execution.outputs[1],
                ((rcs::K(a) * rcs::K(27) + rcs::K(7)) * (rcs::K(b) + rcs::K(66))).0
            );
            boundary.resources.sends.extend(execution.receives.clone());
            boundary.resources.receives.extend(execution.sends.clone());
            boundary.calls.push(PublicCall {
                callee: "mixed_relation".into(),
                arguments: vec![a, b],
                results: execution.returns,
            });
            frames[0].push(execution.frame);
        }
        let program = StockMixedProgram::new(&compiled, &[count], &boundary, 1)?;
        let label = format!("mixed-{count}-nonunit-{nonunit}");
        positives.push(positive(&program, &frames, out, &label)?);
        assert!(!program.lowered_locals()[0].native_word_rows.is_empty());
        for (name, result_index, port_delta) in
            [("sum", 0, 1), ("product", 1, if nonunit { 3 } else { 1 })]
        {
            let column = compiled[0]
                .layout()
                .iter()
                .find(|word| word.name.as_deref() == Some(name))
                .unwrap()
                .column as usize;
            let mut malformed = frames.clone();
            malformed[0][0][column] ^= 1;
            let mut matching_boundary = boundary.clone();
            matching_boundary.resources.receives[0][result_index + 1] ^= port_delta;
            matching_boundary.calls[0].results[result_index] ^= 1;
            let bad_key = StockMixedProgram::new(&compiled, &[count], &matching_boundary, 1)?;
            negatives.push(false_proof(
                &bad_key,
                &frames,
                &malformed,
                false,
                out,
                &format!("{label}-false-local-{name}"),
            )?);
        }
        for (reason, bad) in [
            ("zero_suffix_arity_alias", {
                let mut b = boundary.clone();
                b.resources.sends[0].push(0);
                b
            }),
            ("wrong_call_argument", {
                let mut b = boundary.clone();
                b.calls[0].arguments[0] ^= 1;
                b
            }),
            ("wrong_call_result", {
                let mut b = boundary.clone();
                b.calls[0].results[0] ^= 1;
                b
            }),
            ("resource_call_domain_alias", {
                let mut b = boundary.clone();
                let call = b.calls.remove(0);
                b.resources
                    .sends
                    .push(call.arguments.into_iter().chain(call.results).collect());
                b
            }),
        ] {
            let bad_key = StockMixedProgram::new(&compiled, &[count], &bad, 1)?;
            negatives.push(false_proof(
                &bad_key,
                &frames,
                &frames,
                false,
                out,
                &format!("{label}-{reason}"),
            )?);
        }
        negatives.push(false_proof(
            &program,
            &frames,
            &frames,
            true,
            out,
            &format!("{label}-wrong-entry-marker"),
        )?);
        let mut unknown = boundary.clone();
        unknown.calls[0].callee = "private_external_helper".into();
        assert!(StockMixedProgram::new(&compiled, &[count], &unknown, 1).is_err());
        assert!(program.project_frames(&[]).is_err());
        let mut wrong_count = frames.clone();
        let extra = wrong_count[0][0].clone();
        wrong_count[0].push(extra);
        assert!(program.project_frames(&wrong_count).is_err());
    }
    let report = json!({"scope":"Intermediate stock mixed Rs64 proof; whole-opening ring switch, NOT the final Boolean-only ring endpoint",
        "positives":positives,"negatives":negatives,"complete_valid_proofs":4,"generated_false_proofs":28,
        "native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads()});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{}", json!({"passed":true,"valid":4,"false":28}));
    Ok(())
}
