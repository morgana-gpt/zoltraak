extern crate rcs;
use rcs::{dsl::word::{self,link::{self,Boundary}},word_chiplets::protocol::WordProgram};
use serde_json::{Value,json};
use std::collections::BTreeMap;

fn reject(program:&WordProgram,frames:&[Vec<Vec<u64>>])->bool {
    match program.prove(frames) {Ok(proof)=>!program.verify(&proof),Err(_)=>true}
}
fn inputs(source:&word::Compiled,values:&Value)->Vec<u64> {
    source.source().inputs.iter().map(|input|values[&input.name].as_u64()
        .unwrap_or_else(||panic!("missing {} for {}",input.name,source.source().name))).collect()
}
fn change(source:&word::Compiled,input:&[u64],field:&str,value:u64)->Vec<u64> {
    let mut values=input.to_vec();
    let index=source.source().inputs.iter().position(|input|input.name==field).unwrap();values[index]=value;values
}
fn frame_inputs(source:&word::Compiled,frame:&[u64])->Vec<u64> {
    source.source().inputs.iter().map(|input|frame[source.layout().iter().find(|column|column.name.as_deref()==Some(&input.name)).unwrap().column as usize]).collect()
}
fn assemble(all:&[word::Compiled],case:&Value)->(Vec<word::Compiled>,Vec<Vec<Vec<u64>>>,Vec<u32>,BTreeMap<Vec<u64>,i32>) {
    let mut frames=BTreeMap::<String,Vec<Vec<u64>>>::new();let mut ledger=BTreeMap::<Vec<u64>,i32>::new();
    for visit in case["visits"].as_array().unwrap() {
        let name=visit["name"].as_str().unwrap();let source=all.iter().find(|source|source.source().name==name).unwrap();
        let execution=source.generate(&inputs(source,&visit["inputs"])).unwrap_or_else(|error|panic!("{name}: {error}"));
        for tuple in &execution.receives {*ledger.entry(tuple.clone()).or_default()-=1;}
        for tuple in &execution.sends {*ledger.entry(tuple.clone()).or_default()+=1;}
        frames.entry(name.to_string()).or_default().push(execution.frame);
    }
    ledger.retain(|_,count|*count!=0);
    let sources=frames.keys().map(|name|all.iter().find(|source|source.source().name==*name).unwrap().clone()).collect::<Vec<_>>();
    let frames=frames.values().cloned().collect::<Vec<_>>();let counts=frames.iter().map(|rows|rows.len()as u32).collect();
    (sources,frames,counts,ledger)
}
fn main()->Result<(),Box<dyn std::error::Error>> {
    let source_json:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/word-dsl-v2-call-hop-outcomes.json")?)?;
    let previous:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/word-dsl-v2-call-hop.json")?)?;
    for source in &previous {assert_eq!(source_json.iter().find(|current|current["name"]==source["name"]),Some(source));}
    let all=word::compile_library(&serde_json::to_string(&source_json)?,&BTreeMap::new())?;
    let cases:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/call-hop-outcomes-fixtures.json")?)?;
    let mut reports=vec![];let mut controls=0;let mut guards=0;
    for (case_index,case) in cases.iter().enumerate() {
        let (sources,frames,counts,ledger)=assemble(&all,case);
        let boundary:Boundary=serde_json::from_value(case["boundary"].clone())?;
        let mut expected=BTreeMap::<Vec<u64>,i32>::new();
        for tuple in &boundary.resources.sends {*expected.entry(tuple.clone()).or_default()-=1;}
        for tuple in &boundary.resources.receives {*expected.entry(tuple.clone()).or_default()+=1;}
        expected.retain(|_,count|*count!=0);
        if ledger!=expected {
            let mut delta=vec![];for (tuple,count) in &ledger {if expected.get(tuple).copied().unwrap_or(0)!=*count {delta.push((tuple.clone(),*count,expected.get(tuple).copied().unwrap_or(0)));}}
            for (tuple,count) in &expected {if !ledger.contains_key(tuple) {delta.push((tuple.clone(),0,*count));}}
            panic!("case {case_index} resource mismatch {delta:?}");
        }
        let program=link::program(&sources,&counts,&boundary)?;
        let proof=program.prove(&frames)?;assert!(program.verify(&proof));
        let outcome=sources.iter().position(|source|source.source().name=="call_resolve_delegated_zero_value_warm_native_destination_empty_code"||source.source().name=="call_resolve_delegated_zero_value_account_access_gas_fault").unwrap();
        let source=&sources[outcome];let input=frame_inputs(source,&frames[outcome][0]);
        for (field,value) in [("warm_time",10),("clock",u64::MAX)] {assert!(source.generate(&change(source,&input,field,value)).is_err());guards+=1;}
        if case["kind"]=="native_success" {
            for address in [0u64,18,255,257,u64::MAX] {assert!(source.generate(&change(source,&input,"delegate_low",address)).is_err());guards+=1;}
            for address in (1u64..=17).chain([256]) {assert!(source.generate(&change(source,&input,"delegate_low",address)).is_ok());}
            assert!(source.generate(&change(source,&input,"parent_hot",(1<<32)|99)).is_err());guards+=1;
            assert!(!source.source().inputs.iter().any(|word|word.name=="delegate_middle"||word.name=="delegate_high"||word.name=="was_warm"));
        } else {
            let price=if case["actual_warm"]==1 {100}else{2600};
            assert!(source.generate(&change(source,&input,"parent_hot",(1<<32)|price)).is_err());guards+=1;
            assert!(source.generate(&change(source,&input,"was_warm",2)).is_err());guards+=1;
            let execution=source.generate(&input)?;
            assert_eq!(execution.receives.len(),2);assert_eq!(execution.sends.len(),2);
            assert_eq!(execution.sends[0],vec![16,3,5,11,2,0,0,0,0]);
        }
        if case_index==0||case["kind"]=="access_gas_fault" {
            for field in ["result","gas"] {
                let mut statement=boundary.clone();
                if field=="result" {statement.resources.receives.iter_mut().find(|tuple|tuple.starts_with(&[1,3,5,0])).unwrap()[5]^=1;}
                else {statement.resources.receives.iter_mut().find(|tuple|tuple.starts_with(&[16,3,5])).unwrap()[5]^=1;}
                assert!(reject(&link::program(&sources,&counts,&statement)?,&frames));controls+=1;
            }
        }
        if case_index==0 {
            let native=case["native_address"].as_array().unwrap().iter().map(|value|value.as_u64().unwrap()).collect::<Vec<_>>();
            let provider=sources.iter().position(|source|source.source().name=="declare_account_warmth_1").unwrap();
            let row=frames[provider].iter().position(|frame| {
                let values=frame_inputs(&sources[provider],frame);
                ["owner_low_0","owner_middle_0","owner_high_0"].iter().map(|field|values[sources[provider].source().inputs.iter().position(|input|input.name==*field).unwrap()]).collect::<Vec<_>>()==native
            }).unwrap();
            let values=frame_inputs(&sources[provider],&frames[provider][row]);
            let mut bad=frames.clone();bad[provider][row]=sources[provider].generate(&change(&sources[provider],&values,"initial_warm_0",0))?.frame;
            let mut statement=boundary.clone();
            statement.resources.sends.iter_mut().find(|tuple|tuple.starts_with(&[101,4,14,3])&&tuple[4..7]==native[..]).unwrap()[10]=0;
            assert!(reject(&link::program(&sources,&counts,&statement)?,&bad));controls+=1;
        }
        if case_index==6 {
            let mut bad=frames.clone();bad[outcome][0]=source.generate(&change(source,&input,"was_warm",0))?.frame;
            assert!(reject(&program,&bad));controls+=1;
        }
        if case_index==7 {
            let provider=sources.iter().position(|source|source.source().name=="declare_account_warmth_1").unwrap();
            let row=frames[provider].iter().position(|frame| {
                let values=frame_inputs(&sources[provider],frame);
                let index=sources[provider].source().inputs.iter().position(|input|input.name=="owner_low_0").unwrap();
                values[index]==21
            }).unwrap();
            let values=frame_inputs(&sources[provider],&frames[provider][row]);
            let mut bad=frames.clone();bad[provider][row]=sources[provider].generate(&change(&sources[provider],&values,"final_warm_0",0))?.frame;
            assert!(reject(&program,&bad));controls+=1;
        }
        reports.push(json!({"kind":case["kind"],"opcode":case["opcode"],"first_cold":case["first_cold"],"parent_next_fault":case["parent_next_fault"],"parent_depth":case["parent_depth"],"native_address":case.get("native_address"),"actual_warm":case.get("actual_warm"),"remaining_gas":case.get("remaining_gas"),"proof_bytes":proof.len()}));
    }
    let upper:Value=serde_json::from_str(&std::fs::read_to_string(".local/call-hop-upper-native-negative.json")?)?;
    let (sources,frames,counts,_)=assemble(&all,&upper);let boundary:Boundary=serde_json::from_value(upper["boundary"].clone())?;
    assert!(reject(&link::program(&sources,&counts,&boundary)?,&frames));controls+=1;
    let geometry=all.iter().filter(|source|source.source().name=="call_resolve_delegated_zero_value_warm_native_destination_empty_code"||source.source().name=="call_resolve_delegated_zero_value_account_access_gas_fault")
        .map(|source|json!({"source":source.source().name,"primary_words":source.witness_words(),"arithmetic_images":source.images().unwrap().matrix.rows.len()})).collect::<Vec<_>>();
    let report=json!({"scope":"Warm-only delegated native destination emits ordinary empty execution after actual warm access. Exact full address, actual literal warmth, existing empty/depth completion and genuine first-property producer are linked. Pooled delegated-access OOG preserves actual warmth and emits exceptional parent halt without second metadata/journal/allocation. Warm-set/account/code-root admission, actual hash accelerator and enclosing rollback remain outside this checkpoint.","valid_complete_proofs":reports.len(),"proofs":reports,"fresh_false_proof_controls_rejected":controls,"source_guard_rejections":guards,"preserved_prior_source_records":previous.len(),"geometry":geometry});
    std::fs::write(".local/call-hop-outcomes-proof-report.json",serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())
}
