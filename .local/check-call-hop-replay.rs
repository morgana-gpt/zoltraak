extern crate rcs;
use rcs::{dsl::word::{self, link::{self, Boundary}}, word_chiplets::protocol::WordProgram};
use serde_json::{Value,json};
use std::collections::BTreeMap;

fn reject(program:&WordProgram,frames:&[Vec<Vec<u64>>])->bool {
    match program.prove(frames) { Ok(proof)=>!program.verify(&proof),Err(_)=>true }
}
fn inputs(source:&word::Compiled,values:&Value)->Vec<u64> {
    source.source().inputs.iter().map(|input|values[&input.name].as_u64()
        .unwrap_or_else(||panic!("missing {} for {}",input.name,source.source().name))).collect()
}
fn change(source:&word::Compiled,values:&[u64],changes:&[(&str,u64)])->Vec<u64> {
    let mut next=values.to_vec();
    for (name,value) in changes {
        let index=source.source().inputs.iter().position(|input|input.name==*name).unwrap();
        next[index]=*value;
    }
    next
}
fn frame_inputs(source:&word::Compiled,frame:&[u64])->Vec<u64> {
    source.source().inputs.iter().map(|input| {
        let column=source.layout().iter().find(|column|column.name.as_deref()==Some(&input.name)).unwrap();
        frame[column.column as usize]
    }).collect()
}
fn main()->Result<(),Box<dyn std::error::Error>> {
    let mut source_json:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/word-dsl-v2-call-hop.json")?)?;
    let previous_json:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/word-dsl-v2-call-empty.json")?)?;
    for previous in &previous_json {
        let name=previous["name"].as_str().unwrap();
        assert_eq!(source_json.iter().find(|source|source["name"]==name),Some(previous),"changed prior source {name}");
    }
    let engine:Vec<Value>=serde_json::from_str(&std::fs::read_to_string("/home/codex/work/evm-message-proof-artifacts/word-chiplets/memory-resources-terminals-v3/memory-resource-sources.json")?)?;
    for name in ["copy_resource_slice_done","copy_resource_resume"] {
        source_json.push(engine.iter().find(|source|source["name"]==name).unwrap().clone());
    }
    let all=word::compile_library(&serde_json::to_string(&source_json)?,&BTreeMap::new())?;
    let cases:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/call-hop-fixtures.json")?)?;
    let mut reports=vec![];
    let mut controls=0;
    let mut guards=0;
    let mut native_guards=0;
    for (case_index,case) in cases.iter().enumerate() {
        let mut frames=BTreeMap::<String,Vec<Vec<u64>>>::new();
        let mut ledger=BTreeMap::<Vec<u64>,i32>::new();
        let mut forwarded=None;
        for visit in case["visits"].as_array().unwrap() {
            let name=visit["name"].as_str().unwrap();
            let source=all.iter().find(|source|source.source().name==name).unwrap();
            let input=inputs(source,&visit["inputs"]);
            let execution=source.generate(&input).unwrap_or_else(|error|panic!("case {case_index} {name}: {error}"));
            if name.ends_with("_entry_zero_value") || name=="opcode_DELEGATECALL_0xF4_entry" {
                let control=execution.sends.iter().find(|tuple|tuple[0]==2&&tuple[4]==100).unwrap();
                forwarded=Some(control[7]&((1<<32)-1));
                if case["cap_case"]==true { assert_eq!(forwarded,Some(9844)); }
            }
            for tuple in &execution.receives { *ledger.entry(tuple.clone()).or_default()-=1; }
            for tuple in &execution.sends { *ledger.entry(tuple.clone()).or_default()+=1; }
            frames.entry(name.to_string()).or_default().push(execution.frame);
            if name.ends_with("_delegation_indicator") || name.ends_with("_ordinary_destination") {
                let destination=name.ends_with("_ordinary_destination");
                let clock=if destination {10}else{9};
                let cold=if destination {case["second_cold"]==true}else{case["first_cold"]==true};
                let price=if cold {2600}else{100};
                let mut invalid=vec![("clock",u64::MAX),("metadata_time",clock),("warm_time",clock),
                    ("parent_hot",(1<<32)|(price-1)),("delegate_high",1<<32)];
                if !destination { invalid.extend([("property_time",9),("recipient_code_owner",0),("return_descriptor_time",9),("return_size_time",9),("target_high",1<<32)]); }
                if destination { invalid.push(("delegate_code_size_exists",1<<40)); }
                if cold { invalid.extend([("journal_frontier",clock+1),("trail_top",u64::MAX),("journal_time",clock)]); }
                for (field,value) in invalid {
                    assert!(source.generate(&change(source,&input,&[(field,value)])).is_err(),"unexpected {name} admission {field}={value}");
                    guards+=1;
                }
                if case_index<2 {
                    let fields=if destination {["delegate_low","delegate_middle","delegate_high"]}else{["target_low","target_middle","target_high"]};
                    for address in (1u64..=17).chain([256]) {
                        assert!(source.generate(&change(source,&input,&[(fields[0],address),(fields[1],0),(fields[2],0)])).is_err());
                        native_guards+=1;
                        assert!(source.generate(&change(source,&input,&[(fields[0],address),(fields[1],1),(fields[2],0)])).is_ok());
                    }
                    for address in [0u64,18,255,257,u64::MAX] {
                        assert!(source.generate(&change(source,&input,&[(fields[0],address),(fields[1],0),(fields[2],0)])).is_ok());
                    }
                }
                if destination {
                    let changed=source.generate(&change(source,&input,&[("delegate_persistent_epoch",0)]))?;
                    let packet=changed.sends.iter().find(|tuple|tuple[0]==29).unwrap();
                    assert_eq!(*packet.last().unwrap(),u64::MAX,"selected code epoch must never replace original storage epoch");
                    assert!(!changed.receives.iter().any(|tuple|tuple.starts_with(&[1,7])),"destination property must not be inspected");
                }
            }
        }
        let boundary:Boundary=serde_json::from_value(case["boundary"].clone())?;
        assert!(!boundary.resources.sends.iter().chain(&boundary.resources.receives).any(|tuple|tuple.starts_with(&[1,7,99,0])),"original property must be closed by the real finalizer");
        let mut expected=BTreeMap::<Vec<u64>,i32>::new();
        for tuple in &boundary.resources.sends { *expected.entry(tuple.clone()).or_default()-=1; }
        for tuple in &boundary.resources.receives { *expected.entry(tuple.clone()).or_default()+=1; }
        ledger.retain(|_,value|*value!=0);expected.retain(|_,value|*value!=0);
        if ledger!=expected {
            let mut differences=vec![];
            for (tuple,count) in &ledger {if expected.get(tuple).copied().unwrap_or(0)!=*count {differences.push((tuple.clone(),*count,expected.get(tuple).copied().unwrap_or(0)));}}
            for (tuple,count) in &expected {if !ledger.contains_key(tuple) {differences.push((tuple.clone(),0,*count));}}
            panic!("case {case_index} unclosed trace {differences:?}");
        }
        let sources=frames.keys().map(|name|all.iter().find(|source|source.source().name==*name).unwrap().clone()).collect::<Vec<_>>();
        let fs=frames.values().cloned().collect::<Vec<_>>();
        let counts=fs.iter().map(|rows|rows.len()as u32).collect::<Vec<_>>();
        let program=link::program(&sources,&counts,&boundary)?;
        let proof=program.prove(&fs)?;assert!(program.verify(&proof));
        if case_index==0 || case["kind"]=="self" || case["kind"]=="chain" || case_index==7 {
            for field in ["result","gas"] {
                let mut false_statement=boundary.clone();
                if field=="result" {false_statement.resources.receives.iter_mut().find(|tuple|tuple.starts_with(&[1,3,5,0])).unwrap()[5]^=1;}
                else {false_statement.resources.receives.iter_mut().find(|tuple|tuple.starts_with(&[16,3,5])).unwrap()[5]^=1;}
                assert!(reject(&link::program(&sources,&counts,&false_statement)?,&fs));controls+=1;
            }
        }
        if case_index==0 {
            let first=sources.iter().position(|source|source.source().name.ends_with("_delegation_indicator")).unwrap();
            let second=sources.iter().position(|source|source.source().name.ends_with("_ordinary_destination")).unwrap();
            for (index,field) in [(first,"delegate_low"),(second,"delegate_persistent_epoch"),(second,"delegate_code_owner")] {
                let input=frame_inputs(&sources[index],&fs[index][0]);
                let column=sources[index].source().inputs.iter().position(|input|input.name==field).unwrap();
                let mut bad=fs.clone();bad[index][0]=sources[index].generate(&change(&sources[index],&input,&[(field,input[column]^1)]))?.frame;
                assert!(reject(&program,&bad));controls+=1;
            }
            let finalizer=sources.iter().position(|source|source.source().name=="code_scan_done").unwrap();
            let input=frame_inputs(&sources[finalizer],&fs[finalizer][0]);
            let column=sources[finalizer].source().inputs.iter().position(|input|input.name=="first_word_2").unwrap();
            let mut bad=fs.clone();bad[finalizer][0]=sources[finalizer].generate(&change(&sources[finalizer],&input,&[("first_word_2",input[column]^1)]))?.frame;
            assert!(reject(&program,&bad));controls+=1;
            let mut missing=counts.clone();missing[finalizer]=0;let mut bad=fs.clone();bad[finalizer].clear();
            assert!(reject(&link::program(&sources,&missing,&boundary)?,&bad));controls+=1;
        }
        if case["kind"]=="self" {
            let second=sources.iter().position(|source|source.source().name.ends_with("_ordinary_destination")).unwrap();
            let input=frame_inputs(&sources[second],&fs[second][0]);
            for field in ["metadata_time","warm_time"] {
                let mut bad=fs.clone();bad[second][0]=sources[second].generate(&change(&sources[second],&input,&[(field,0)]))?.frame;
                assert!(reject(&program,&bad));controls+=1;
            }
            let cold=all.iter().find(|source|source.source().name=="call_resolve_delegated_zero_value_cold_ordinary_destination").unwrap();
            let visit=case["visits"].as_array().unwrap().iter().find(|visit|visit["name"].as_str().unwrap().ends_with("_ordinary_destination")).unwrap();
            let mut values=visit["inputs"].clone();values["journal_frontier"]=json!(10);values["trail_top"]=json!(1);values["journal_time"]=json!(0);
            let cold_frame=cold.generate(&inputs(cold,&values))?.frame;
            let mut changed_sources=sources.clone();changed_sources[second]=cold.clone();
            let mut bad=fs.clone();bad[second][0]=cold_frame;
            assert!(reject(&link::program(&changed_sources,&counts,&boundary)?,&bad));controls+=1;
        }
        reports.push(json!({"kind":case["kind"],"opcode":case["opcode"],"first_cold":case["first_cold"],"second_cold":case["second_cold"],"parent_next_fault":case["parent_next_fault"],"selected_code_owner":case["selected_owner"],"selected_code_size":case["selected_size"],"eip150_cap_case":case["cap_case"],"observed_child_gas":forwarded,"proof_bytes":proof.len()}));
    }
    let geometry=all.iter().filter(|source|source.source().name.ends_with("_delegation_indicator")||source.source().name.ends_with("_ordinary_destination"))
        .map(|source|json!({"source":source.source().name,"primary_words":source.witness_words(),"arithmetic_images":source.images().unwrap().matrix.rows.len()})).collect::<Vec<_>>();
    let report=json!({"scope":"Zero-explicit-transfer one-hop designation resolution for ordinary original and destination addresses. Genuine CodeFinalization property is linked to direct allocation/scanning; account/warmth/journal providers and existing entry/empty/depth/return bodies are connected. Both access charges precede EIP-150; self history is sequential; second designation is executed raw. Native destination, delegated-access OOG, account/code-root authority and actual hash accelerator remain external or missing.","proofs":reports,"valid_complete_proofs":reports.len(),"fresh_false_proof_controls_rejected":controls,"source_guard_rejections":guards,"selected_native_guard_rejections":native_guards,"preserved_prior_source_records":previous_json.len(),"geometry":geometry});
    std::fs::write(".local/call-hop-proof-report.json",serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
