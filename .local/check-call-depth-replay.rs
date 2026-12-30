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
    let all = word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-call-depth.json")?, &BTreeMap::new())?;
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(".local/call-depth-fixtures.json")?)?;
    let mut reports = vec![];
    let mut controls = 0;
    let mut guards = 0;
    for case in &cases {
        let mut frames = BTreeMap::<String, Vec<Vec<u64>>>::new();
        let mut ledger = BTreeMap::<Vec<u64>, i32>::new();
        for visit in case["visits"].as_array().unwrap() {
            let name = visit["name"].as_str().unwrap();
            let source = all.iter().find(|source| source.source().name == name).unwrap();
            let input = inputs(source, &visit["inputs"]);
            let evaluation = source.generate(&input)?;
            for tuple in &evaluation.receives { *ledger.entry(tuple.clone()).or_default() -= 1; }
            for tuple in &evaluation.sends { *ledger.entry(tuple.clone()).or_default() += 1; }
            frames.entry(name.to_string()).or_default().push(evaluation.frame);
            if name.ends_with("_depth_limit_soft_failure") {
                for (field, value) in [("parent_depth_time", 10), ("executed_code_size", 0),
                    ("source_opcode", 0), ("clock", 0), ("clock", u64::MAX),
                    ("parent_dispatch", 256), ("parent_dispatch", 65537), ("parent_dispatch", 1u64 << 40)] {
                    let mut bad = input.clone();
                    let column = source.source().inputs.iter().position(|word| word.name == field).unwrap();
                    bad[column] = value;
                    assert!(source.generate(&bad).is_err(), "unexpected admitted {}={}", field, value);
                    guards += 1;
                }
            }
        }
        let boundary: Boundary = serde_json::from_value(case["boundary"].clone())?;
        let mut expected = BTreeMap::<Vec<u64>, i32>::new();
        for tuple in &boundary.resources.sends { *expected.entry(tuple.clone()).or_default() -= 1; }
        for tuple in &boundary.resources.receives { *expected.entry(tuple.clone()).or_default() += 1; }
        ledger.retain(|_, value| *value != 0); expected.retain(|_, value| *value != 0);
        assert_eq!(ledger, expected, "unclosed soft-depth trace for {:?}", case["opcode"]);
        let sources = frames.keys().map(|name| all.iter().find(|source| source.source().name == *name).unwrap().clone()).collect::<Vec<_>>();
        let fs = frames.values().cloned().collect::<Vec<_>>();
        let counts = fs.iter().map(|frames| frames.len() as u32).collect::<Vec<_>>();
        let program = link::program(&sources, &counts, &boundary)?;
        let proof = program.prove(&fs)?; assert!(program.verify(&proof));
        if case["opcode"] == 0xf1 && case["parent_next_fault"] == false {
            let mut wrong_depth = boundary.clone();
            for tuple in wrong_depth.resources.sends.iter_mut().chain(&mut wrong_depth.resources.receives) {
                if tuple.starts_with(&[1, 4, 5, 0x104]) { tuple[5] = 1023; }
            }
            assert!(rejected(&link::program(&sources, &counts, &wrong_depth)?, &fs)); controls += 1;
            let mut wrong_result = boundary.clone();
            wrong_result.resources.receives.iter_mut().find(|tuple| tuple.starts_with(&[1, 3, 5, 0])).unwrap()[5] = 1;
            assert!(rejected(&link::program(&sources, &counts, &wrong_result)?, &fs)); controls += 1;
            let mut wrong_gas = boundary.clone();
            wrong_gas.resources.receives.iter_mut().find(|tuple| tuple.starts_with(&[16, 3, 5])).unwrap()[5] = 9999;
            assert!(rejected(&link::program(&sources, &counts, &wrong_gas)?, &fs)); controls += 1;
            let index = sources.iter().position(|source| source.source().name.ends_with("_depth_limit_soft_failure")).unwrap();
            let mut bad = fs.clone();
            bad[index][0] = replace_input(&sources[index], &fs[index][0], "parent_dispatch", 65536);
            assert!(rejected(&program, &bad)); controls += 1;
            let mut orphan = boundary.clone();
            orphan.resources.sends.retain(|tuple| !tuple.starts_with(&[1, 4, 5, 0x104]));
            assert!(rejected(&link::program(&sources, &counts, &orphan)?, &fs)); controls += 1;
        }
        if case["opcode"] == 0xf2 && case["parent_next_fault"] == false {
            let index = sources.iter().position(|source| source.source().name == "declare_account_warmth_1").unwrap();
            let mut bad = fs.clone();
            bad[index][0] = replace_input(&sources[index], &fs[index][0], "final_warm_0", 0);
            assert!(rejected(&program, &bad)); controls += 1;
        }
        reports.push(json!({"opcode": case["opcode"], "cold_account": case["cold"],
            "memory_growth": case["memory_growth"], "parent_next_fault": case["parent_next_fault"],
            "parent_depth": 1024, "preserved_zero_result": true,
            "proof_bytes": proof.len()}));
    }
    let source = all.iter().find(|source| source.source().name.ends_with("_depth_limit_soft_failure")).unwrap();
    let report = json!({"scope": "Valid zero-explicit-value, ordinary nonempty/nonnative resolved domain. Actual opcode preparation, account/warmth providers and cold journal append precede exact-depth-1024 soft failure. Parent resumes cached dispatch/PC/hot without child allocation or a new result/return-data write. Existing reserved zero result and post-lookup gas are preserved; cached shared fault alone clears gas. Root/account/code admission and global reachability remain external.",
        "proofs": reports, "fresh_forged_depth_result_gas_dispatch_warmth_or_missing_history_rejected": controls,
        "source_guard_rejections": guards,
        "geometry": {"source": source.source().name, "primary_words": source.witness_words(),
            "arithmetic_images": source.images().unwrap().matrix.rows.len()}});
    std::fs::write(".local/call-depth-proof-report.json", serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
