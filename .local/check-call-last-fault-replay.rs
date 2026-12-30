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
    let all = word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-call-last-fault.json")?, &BTreeMap::new())?;
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(".local/call-last-fault-fixtures.json")?)?;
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
            if name == "opcode_CALL_0xF1_static_value_fault" {
                let context_column = source.source().inputs.iter().position(|word| word.name == "storage_owner_scope_flags").unwrap();
                let changes = [("hot", (6 << 32) | 10000), ("hot", (1025 << 32) | 10000),
                    ("storage_owner_scope_flags", input[context_column] ^ (1 << 32)),
                    ("value_time", 5), ("context_time", 5), ("clock", 0), ("clock", u64::MAX)];
                for (field, value) in changes {
                    let mut bad = input.clone(); let column = source.source().inputs.iter().position(|word| word.name == field).unwrap();
                    bad[column] = value; assert!(source.generate(&bad).is_err()); guards += 1;
                }
                let mut zero = input.clone();
                for limb in 0..4 { let column = source.source().inputs.iter().position(|word| word.name == format!("call_value_{limb}")).unwrap(); zero[column] = 0; }
                assert!(source.generate(&zero).is_err()); guards += 1;
            }
            if name == "call_resolve_zero_value_account_access_gas_fault" {
                let warm_column = source.source().inputs.iter().position(|word| word.name == "was_warm").unwrap();
                let hot_column = source.source().inputs.iter().position(|word| word.name == "parent_hot").unwrap();
                let price = if input[warm_column] == 1 { 100 } else { 2600 };
                let preserved_hot = input[hot_column] & !((1u64 << 32) - 1);
                for (field, value) in [("was_warm", 2), ("warm_time", 9), ("clock", 0), ("clock", u64::MAX),
                    ("parent_hot", preserved_hot | price), ("parent_hot", preserved_hot | (price + 1))] {
                    let mut bad = input.clone(); let column = source.source().inputs.iter().position(|word| word.name == field).unwrap();
                    bad[column] = value; assert!(source.generate(&bad).is_err()); guards += 1;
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
    for (name, field) in [("call_resolve_zero_value_account_access_gas_fault", "was_warm"), ("declare_account_warmth_1", "initial_warm_0")] {
        let index = sources.iter().position(|source| source.source().name == name).unwrap();
        let word = sources[index].layout().iter().find(|word| word.name.as_deref() == Some(field)).unwrap();
        let mut bad = fs.clone(); bad[index][0] = replace_input(&sources[index], &fs[index][0], field, fs[index][0][word.column as usize] ^ 1);
        assert!(rejected(&program, &bad)); controls += 1;
    }
    let index = sources.iter().position(|source| source.source().name == "declare_account_warmth_1").unwrap();
    let mut counts_missing = counts.clone(); counts_missing[index] = 0;
    let mut bad = fs.clone(); bad[index].clear();
    assert!(rejected(&link::program(&sources, &counts_missing, &boundary)?, &bad)); controls += 1;
    let mut wrong_opcode = boundary.clone(); wrong_opcode.resources.sends[0][1] = 0xf2;
    assert!(rejected(&link::program(&sources, &counts, &wrong_opcode)?, &fs)); controls += 1;
    let mut wrong_value = boundary.clone();
    let cell = wrong_value.resources.sends.iter_mut().find(|tuple| tuple.starts_with(&[1, 3, 100, 4])).unwrap();
    cell[5..9].fill(0); assert!(rejected(&link::program(&sources, &counts, &wrong_value)?, &fs)); controls += 1;
    let mut wrong_static = boundary.clone();
    let cell = wrong_static.resources.sends.iter_mut().find(|tuple| tuple.starts_with(&[1, 4, 100, 0x102])).unwrap();
    cell[7] ^= 1u64 << 32; assert!(rejected(&link::program(&sources, &counts, &wrong_static)?, &fs)); controls += 1;
    let geometry = all.iter().filter(|source| source.source().name == "opcode_CALL_0xF1_static_value_fault" || source.source().name == "call_resolve_zero_value_account_access_gas_fault").map(|source| json!({
        "source": source.source().name, "primary_words": source.witness_words(),
        "arithmetic_images": source.images().unwrap().matrix.rows.len()
    })).collect::<Vec<_>>();
    let report = json!({"scope": "Actual CALL-only nonzero-value/static-context failure, plus zero-explicit-value Prepared access-gas failure linked to actual opcode preparation and warmth authority. Static failure reads only the relevant value/context with complete stack bounds; access failure preserves actual warmth and makes no metadata/journal/allocation effect. Root admission and account authentication remain external.",
        "accepted_full_proofs": 1, "connected_fault_cases": cases.len(), "proof_bytes": proof.len(),
        "fresh_forged_warmth_context_value_opcode_or_missing_authority_rejected": controls,
        "source_guard_rejections": guards, "geometry": geometry});
    std::fs::write(".local/call-last-fault-proof-report.json", serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
