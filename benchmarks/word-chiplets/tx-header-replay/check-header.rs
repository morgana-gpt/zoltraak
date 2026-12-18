use rcs::dsl::word::{self, link::{self, Boundary, PublicCall}};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn rejected(program: &rcs::word_chiplets::protocol::WordProgram, frames: &[Vec<Vec<u64>>]) -> bool {
    match program.prove(frames) { Ok(proof) => !program.verify(&proof), Err(_) => true }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    assert_eq!(args.len(), 3, "SOURCE_JSON FIXTURE_JSON REPORT_JSON");
    let sources = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    assert_eq!(sources.len(), 1);
    let source = &sources[0];
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&args[1])?)?;
    let mut positive = vec![];
    let mut boundary = Boundary::default();
    let mut positive_cases = vec![];
    let mut negative_cases = vec![];
    for case in &cases {
        let inputs = source.source().inputs.iter().map(|input|
            case["inputs"][&input.name].as_u64().unwrap()).collect::<Vec<_>>();
        let execution = source.evaluate(&inputs)?;
        let accepted = case["accepted"].as_bool().unwrap();
        assert_eq!(execution.admitted, accepted, "{}", case["name"]);
        if accepted {
            let expected = case["expected_results"].as_array().unwrap().iter()
                .map(|word| word.as_u64().unwrap()).collect::<Vec<_>>();
            assert_eq!(execution.returns, expected, "{}", case["name"]);
            boundary.calls.push(PublicCall { callee: "transaction_header_fee_gas".into(),
                arguments: inputs, results: expected });
            positive.push(execution.frame);
            positive_cases.push(case["name"].clone());
        } else {
            // Public outputs agree with this actual bad frame, so the rejection
            // must come from the local header constraints, not an output mismatch.
            let public = Boundary { calls: vec![PublicCall {
                callee: "transaction_header_fee_gas".into(), arguments: inputs,
                results: execution.returns }], ..Default::default() };
            let program = link::program(&sources, &[1], &public)?;
            assert!(rejected(&program, &[vec![execution.frame]]), "{}", case["name"]);
            negative_cases.push(case["name"].clone());
        }
    }
    let program = link::program(&sources, &[positive.len() as u32], &boundary)?;
    let frames = vec![positive];
    let proof = program.prove(&frames)?;
    assert!(program.verify(&proof));
    let mut output_controls = 0;
    for field in ["execution_gas", "intrinsic_gas", "calldata_floor_gas", "effective_price_0"] {
        let column = source.layout().iter().find(|word| word.name.as_deref() == Some(field))
            .unwrap().column as usize;
        let mut bad = frames.clone(); bad[0][0][column] ^= 1;
        assert!(rejected(&program, &bad), "{field}"); output_controls += 1;
    }
    let images = source.images()?;
    let report = json!({"scope":"Parsed-field nonce/gas/normalized-fee arithmetic only; actual envelope/counts/signature/account binding remains required.",
        "valid_public_calls": positive_cases, "local_constraint_false_proofs_rejected": negative_cases,
        "changed_output_false_proofs_rejected":output_controls,"complete_proof_bytes":proof.len(),
        "primary_words":source.witness_words(),"arithmetic_image_words":images.matrix.rows.len()});
    std::fs::write(&args[2], serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
