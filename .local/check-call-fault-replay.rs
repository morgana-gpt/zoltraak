extern crate rcs;
use rcs::{dsl::word::{self, link::{self, Boundary}}, word_chiplets::protocol::WordProgram};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn rejected(program: &WordProgram, frames: &[Vec<Vec<u64>>]) -> bool {
    match program.prove(frames) { Ok(proof) => !program.verify(&proof), Err(_) => true }
}
fn inputs(compiled: &word::Compiled, values: &Value) -> Vec<u64> {
    compiled.source().inputs.iter().map(|input| values[&input.name].as_u64()
        .unwrap_or_else(|| panic!("missing {} for {}", input.name, compiled.source().name))).collect()
}
fn replace_input(compiled: &word::Compiled, frame: &[u64], field: &str, value: u64) -> Vec<u64> {
    let mut input = compiled.source().inputs.iter().map(|word| {
        let column = compiled.layout().iter().find(|column| column.name.as_deref() == Some(&word.name)).unwrap();
        frame[column.column as usize]
    }).collect::<Vec<_>>();
    let column = compiled.source().inputs.iter().position(|word| word.name == field).unwrap();
    input[column] = value;
    compiled.generate(&input).unwrap().frame
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let all = word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-call-fault.json")?, &BTreeMap::new())?;
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(".local/call-fault-fixtures.json")?)?;
    let mut frames = BTreeMap::<String, Vec<Vec<u64>>>::new();
    let mut ledger = BTreeMap::<Vec<u64>, i32>::new();
    let mut boundary = Boundary::default();
    let mut guards = 0;
    for case in &cases {
        for visit in case["visits"].as_array().unwrap() {
            let name = visit["name"].as_str().unwrap();
            let source = all.iter().find(|source| source.source().name == name).unwrap();
            let input = inputs(source, &visit["inputs"]);
            let evaluation = source.generate(&input)?;
            for tuple in &evaluation.receives { *ledger.entry(tuple.clone()).or_default() -= 1; }
            for tuple in &evaluation.sends { *ledger.entry(tuple.clone()).or_default() += 1; }
            frames.entry(name.to_string()).or_default().push(evaluation.frame);
            if name.contains("_source_fault") || name.contains("_memory_fault") {
                let required = if case["opcode"] == 0xf1 || case["opcode"] == 0xf2 { 7 } else { 6 };
                let mut changes = vec![("source_opcode", 0xf0), ("source_opcode", 0), ("clock", 0), ("clock", u64::MAX)];
                if name.contains("_source_fault") {
                    for height in [required, 1024] { changes.push(("hot", (height << 32) | 10000)); }
                } else {
                    changes.extend([("hot", ((required - 1) << 32) | 10000), ("hot", (1025 << 32) | 10000),
                        ("output_offset_time", 5), ("output_length_time", 5)]);
                    if name.contains("_input_") { changes.extend([("input_offset_time", 5), ("input_length_time", 5)]); }
                }
                for (field, value) in changes {
                    let mut bad = input.clone();
                    let index = source.source().inputs.iter().position(|word| word.name == field).unwrap();
                    bad[index] = value;
                    assert!(source.generate(&bad).is_err(), "unexpected admitted {} {}={}", name, field, value);
                    guards += 1;
                }
            }
        }
        let statement: Boundary = serde_json::from_value(case["boundary"].clone())?;
        boundary.resources.sends.extend(statement.resources.sends);
        boundary.resources.receives.extend(statement.resources.receives);
    }
    let mut expected = BTreeMap::<Vec<u64>, i32>::new();
    for tuple in &boundary.resources.sends { *expected.entry(tuple.clone()).or_default() -= 1; }
    for tuple in &boundary.resources.receives { *expected.entry(tuple.clone()).or_default() += 1; }
    ledger.retain(|_, value| *value != 0); expected.retain(|_, value| *value != 0);
    assert_eq!(ledger, expected);
    let sources = frames.keys().map(|name| all.iter().find(|source| source.source().name == *name).unwrap().clone()).collect::<Vec<_>>();
    let fs = frames.values().cloned().collect::<Vec<_>>();
    let counts = fs.iter().map(|frames| frames.len() as u32).collect::<Vec<_>>();
    let program = link::program(&sources, &counts, &boundary)?;
    let proof = program.prove(&fs)?; assert!(program.verify(&proof));
    let mut controls = 0;
    for (suffix, field) in [("_output_memory_fault", "quoted_extent"), ("_input_memory_fault", "output_gas")] {
        let index = sources.iter().position(|source| source.source().name.ends_with(suffix)).unwrap();
        let word = sources[index].layout().iter().find(|word| word.name.as_deref() == Some(field)).unwrap();
        let mut bad = fs.clone();
        bad[index][0] = replace_input(&sources[index], &fs[index][0], field, fs[index][0][word.column as usize] ^ 1);
        assert!(rejected(&program, &bad)); controls += 1;
    }
    let index = sources.iter().position(|source| source.source().name == "memory_quote_grow").unwrap();
    let mut counts_missing = counts.clone(); counts_missing[index] -= 1;
    let mut bad = fs.clone(); bad[index].pop();
    let missing = link::program(&sources, &counts_missing, &boundary)?;
    assert!(rejected(&missing, &bad)); controls += 1;
    let mut wrong_status = boundary.clone(); wrong_status.resources.receives[0][4] = 0;
    assert!(rejected(&link::program(&sources, &counts, &wrong_status)?, &fs)); controls += 1;
    let geometry = all.iter().filter(|source| source.source().name.starts_with("opcode_family_CALL_")).map(|source| json!({
        "source": source.source().name, "primary_words": source.witness_words(),
        "arithmetic_images": source.images().unwrap().matrix.rows.len()
    })).collect::<Vec<_>>();
    let report = json!({"scope": "Actual stack underflow/invalid height and stack-valid failed memory quotes for all four CALL-family bytes. Output failure reads only its range; input failure follows a real successful output quote. No speculative quote on stack failure, no result reservation or account lookup. Root/whole-EVM admission remains external.",
        "accepted_full_proofs": 1, "connected_fault_cases": cases.len(), "proof_bytes": proof.len(),
        "fresh_forged_quote_missing_helper_or_status_controls_rejected": controls,
        "source_guard_rejections": guards, "geometry": geometry});
    std::fs::write(".local/call-fault-proof-report.json", serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
