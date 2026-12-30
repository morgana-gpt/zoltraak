extern crate rcs;
use rcs::{dsl::word::{self, link::{self, Boundary}}, word_chiplets::protocol::WordProgram};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn reject(program: &WordProgram, frames: &[Vec<Vec<u64>>]) -> bool {
    match program.prove(frames) { Ok(proof) => !program.verify(&proof), Err(_) => true }
}
fn inputs(compiled: &word::Compiled, values: &Value) -> Vec<u64> {
    compiled.source().inputs.iter().map(|input| values[&input.name].as_u64()
        .unwrap_or_else(|| panic!("missing {} for {}", input.name, compiled.source().name))).collect()
}
fn change(compiled: &word::Compiled, input: &[u64], changes: &[(&str,u64)]) -> Vec<u64> {
    let mut values = input.to_vec();
    for (name,value) in changes {
        let index = compiled.source().inputs.iter().position(|input| input.name == *name).unwrap();
        values[index] = *value;
    }
    values
}
fn frame_inputs(compiled: &word::Compiled, frame: &[u64]) -> Vec<u64> {
    compiled.source().inputs.iter().map(|input| {
        let column = compiled.layout().iter().find(|column| column.name.as_deref() == Some(&input.name)).unwrap();
        frame[column.column as usize]
    }).collect()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source_json: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(".local/word-dsl-v2-call-empty.json")?)?;
    let previous_json: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(".local/word-dsl-v2-call-low-address.json")?)?;
    let nonempty_names = previous_json.iter().filter(|source| source["name"].as_str().unwrap().starts_with("call_resolve_zero_value_"))
        .map(|source| source["name"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(nonempty_names.len(),4);
    for name in &nonempty_names {
        assert_eq!(source_json.iter().find(|source| source["name"] == *name), previous_json.iter().find(|source| source["name"] == *name));
    }
    let all = word::compile_library(&serde_json::to_string(&source_json)?, &BTreeMap::new())?;
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(".local/call-empty-fixtures.json")?)?;
    let mut reports = vec![];
    let mut controls = 0;
    let mut guards = 0;
    let mut native_guards = 0;
    let mut touch_guards = 0;
    for (case_index,case) in cases.iter().enumerate() {
        let mut frames = BTreeMap::<String,Vec<Vec<u64>>>::new();
        let mut ledger = BTreeMap::<Vec<u64>,i32>::new();
        for visit in case["visits"].as_array().unwrap() {
            let name = visit["name"].as_str().unwrap();
            let source = all.iter().find(|source| source.source().name == name).unwrap();
            let input = inputs(source, &visit["inputs"]);
            let evaluation = source.generate(&input)?;
            for tuple in &evaluation.receives { *ledger.entry(tuple.clone()).or_default() -= 1; }
            for tuple in &evaluation.sends { *ledger.entry(tuple.clone()).or_default() += 1; }
            frames.entry(name.to_string()).or_default().push(evaluation.frame);
            if name.ends_with("_empty_code_no_touch") {
                let price = if case["cold"] == true { 2600 } else { 100 };
                let mut invalid = vec![
                    ("clock",u64::MAX),("target_high",1<<32),("account_exists",2),
                    ("parent_hot",(1<<32) | (price-1)),("source_opcode",0),
                    ("metadata_time",9),("balance_time",9),("warm_time",9),
                    ("return_descriptor_time",9),("return_size_time",9)];
                if case["cold"] == true {
                    invalid.extend([("journal_frontier",10),("trail_top",u64::MAX),("journal_time",9)]);
                }
                for (field,value) in invalid {
                    assert!(source.generate(&change(source,&input,&[(field,value)])).is_err(), "unexpected lookup admission {field}={value}");
                    guards += 1;
                }
                if case_index < 2 {
                    for address in (1u64..=17).chain([256]) {
                        assert!(source.generate(&change(source,&input,&[("target_low",address),("target_middle",0),("target_high",0)])).is_err());
                        native_guards += 1;
                        assert!(source.generate(&change(source,&input,&[("target_low",address),("target_middle",1),("target_high",0)])).is_ok());
                    }
                    for address in [0u64,18,255,257,u64::MAX] {
                        assert!(source.generate(&change(source,&input,&[("target_low",address),("target_middle",0),("target_high",0)])).is_ok());
                    }
                    for opcode in [0xf1,0xfa] {
                        let mut bad = change(source,&input,&[("source_opcode",opcode),("account_exists",1),("account_nonce",0)]);
                        for limb in 0..4 {
                            bad = change(source,&bad,&[(&format!("account_balance_{limb}"),0)]);
                        }
                        assert!(source.generate(&bad).is_err()); touch_guards += 1;
                        for pair in [[7u64,7,0,0],[1,1,1,1]] {
                            let mut good = bad.clone();
                            for limb in 0..4 { good = change(source,&good,&[(&format!("account_balance_{limb}"),pair[limb])]); }
                            assert!(source.generate(&good).is_ok(), "full-word OR must preserve repeated nonzero limbs");
                        }
                        for inherited in [0xf2,0xf4] {
                            let good = change(source,&bad,&[("source_opcode",inherited)]);
                            assert!(source.generate(&good).is_ok());
                        }
                    }
                }
            }
            if name.ends_with("_empty_code_complete_no_touch") {
                for (field,value) in [
                    ("parent_depth",1024),("parent_depth",1025),("parent_depth",u64::MAX),
                    ("parent_depth_time",10),("clock",u64::MAX),("call_ticket",10),
                    ("parent_hot",10000),("parent_hot",(1025u64<<32)|10000),
                    ("parent_dispatch",256),("parent_dispatch",65537),("parent_dispatch",1<<40),
                    ("source_opcode",0)] {
                    assert!(source.generate(&change(source,&input,&[(field,value)])).is_err(), "unexpected completion admission {field}={value}"); guards += 1;
                }
            }
            if name.ends_with("_depth_limit_soft_failure") {
                assert_eq!(visit["inputs"]["executed_code_size"],0);
                for (field,value) in [("parent_depth_time",10),("clock",u64::MAX),("source_opcode",0),("parent_dispatch",256)] {
                    assert!(source.generate(&change(source,&input,&[(field,value)])).is_err()); guards += 1;
                }
            }
        }
        let boundary: Boundary = serde_json::from_value(case["boundary"].clone())?;
        assert!(!boundary.resources.sends.iter().chain(&boundary.resources.receives)
            .any(|tuple| tuple[0] == 27 || tuple[0] == 25 || tuple.starts_with(&[1,7])));
        let mut expected = BTreeMap::<Vec<u64>,i32>::new();
        for tuple in &boundary.resources.sends { *expected.entry(tuple.clone()).or_default() -= 1; }
        for tuple in &boundary.resources.receives { *expected.entry(tuple.clone()).or_default() += 1; }
        ledger.retain(|_,value| *value != 0); expected.retain(|_,value| *value != 0);
        assert_eq!(ledger,expected,"unclosed empty-code trace {case_index}");
        let sources = frames.keys().map(|name| all.iter().find(|source| source.source().name == *name).unwrap().clone()).collect::<Vec<_>>();
        let fs = frames.values().cloned().collect::<Vec<_>>();
        let counts = fs.iter().map(|frames| frames.len() as u32).collect::<Vec<_>>();
        let program = link::program(&sources,&counts,&boundary)?;
        let proof = program.prove(&fs)?; assert!(program.verify(&proof));
        if case_index < 2 || case["soft_failure"] == true {
            let mut false_result = boundary.clone();
            false_result.resources.receives.iter_mut().find(|tuple| tuple.starts_with(&[1,3,5,0])).unwrap()[5] ^= 1;
            assert!(reject(&link::program(&sources,&counts,&false_result)?,&fs)); controls += 1;
            let mut false_gas = boundary.clone();
            false_gas.resources.receives.iter_mut().find(|tuple| tuple.starts_with(&[16,3,5])).unwrap()[5] ^= 1;
            assert!(reject(&link::program(&sources,&counts,&false_gas)?,&fs)); controls += 1;
        }
        if case_index == 0 {
            let lookup = sources.iter().position(|source| source.source().name.ends_with("_empty_code_no_touch")).unwrap();
            for flag in ["address_upper_is_zero","balance_is_zero","nonce_is_zero","existing_empty_metadata"] {
                let column = sources[lookup].layout().iter().find(|column| column.name.as_deref() == Some(flag)).unwrap().column as usize;
                let mut bad = fs.clone(); bad[lookup][0][column] ^= 1;
                assert!(reject(&program,&bad)); controls += 1;
            }
            let account = sources.iter().position(|source| source.source().name == "declare_account_fields_1").unwrap();
            let input = frame_inputs(&sources[account],&fs[account][0]);
            for changes in [vec![("initial_full_code_size_0",1),("final_full_code_size_0",1)],
                            vec![("initial_balance_0_0",1),("final_balance_0_0",1)]] {
                let mut bad = fs.clone(); bad[account][0] = sources[account].generate(&change(&sources[account],&input,&changes))?.frame;
                assert!(reject(&program,&bad)); controls += 1;
            }
            let mut missing = boundary.clone();
            missing.resources.sends.retain(|tuple| !tuple.starts_with(&[1,4,5,0x104]));
            assert!(reject(&link::program(&sources,&counts,&missing)?,&fs)); controls += 1;
            let mut missing_counts = counts.clone(); missing_counts[account] = 0;
            let missing = link::program(&sources,&missing_counts,&boundary)?;
            let mut bad = fs.clone(); bad[account].clear();
            assert!(reject(&missing,&bad)); controls += 1;
        }
        if case_index == 1 {
            let warmth = sources.iter().position(|source| source.source().name == "declare_account_warmth_1").unwrap();
            let input = frame_inputs(&sources[warmth],&fs[warmth][0]);
            let mut bad = fs.clone(); bad[warmth][0] = sources[warmth].generate(&change(&sources[warmth],&input,&[("final_warm_0",0)]))?.frame;
            assert!(reject(&program,&bad)); controls += 1;
        }
        reports.push(json!({"opcode":case["opcode"],"target_address":case["target_address"],
            "exists":case["exists"],"nonce":case["nonce"],"balance":case["balance"],
            "cold":case["cold"],"memory_growth":case["memory_growth"],
            "parent_next_fault":case["parent_next_fault"],"parent_depth":case["parent_depth"],
            "result":case["parent_result"],"proof_bytes":proof.len()}));
    }
    let geometry = all.iter().filter(|source| source.source().name.contains("empty_code") || source.source().name.ends_with("depth_limit_soft_failure"))
        .map(|source| json!({"source":source.source().name,"primary_words":source.witness_words(),
            "arithmetic_images":source.images().unwrap().matrix.rows.len()})).collect::<Vec<_>>();
    let report = json!({"scope":"Zero-explicit-transfer ordinary empty-code CALL-family paths. Actual metadata/balance and exact full-address native exclusion establish no-touch, then real depth selects direct success result 1 or depth-1024 zero. Real preparation, memory, account/warmth providers, cold journal and cached parent STOP/fault are linked. Account/code authentication, root authority, touched/native/sticky and nonzero transfer remain outside this checkpoint.",
        "proofs":reports,"valid_complete_proofs":reports.len(),"fresh_false_proof_controls_rejected":controls,
        "source_guard_rejections":guards,"selected_native_guard_rejections":native_guards,
        "actual_empty_touch_guard_rejections":touch_guards,"unchanged_nonempty_source_records":nonempty_names,
        "geometry":geometry});
    std::fs::write(".local/call-empty-proof-report.json",serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
