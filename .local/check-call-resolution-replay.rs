extern crate rcs;
use rcs::{dsl::word::{self,link::{self,Boundary}},word_chiplets::protocol::WordProgram};
use serde_json::{Value,json};
use std::collections::BTreeMap;
fn reject(p:&WordProgram,f:&[Vec<Vec<u64>>])->bool{match p.prove(f){Ok(x)=>!p.verify(&x),Err(_)=>true}}
fn main()->Result<(),Box<dyn std::error::Error>>{
let mut sj:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/word-dsl-v2-call-resolution.json")?)?;
let engine:Vec<Value>=serde_json::from_str(&std::fs::read_to_string("/home/codex/work/evm-message-proof-artifacts/word-chiplets/memory-resources-terminals-v3/memory-resource-sources.json")?)?;
for n in["copy_resource_slice_done","copy_resource_resume"]{sj.push(engine.iter().find(|s|s["name"]==n).unwrap().clone());}
let all=word::compile_library(&serde_json::to_string(&sj)?,&BTreeMap::new())?;
let cases:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/call-resolution-fixtures.json")?)?;
let mut reports=vec![];let mut controls=0;let mut guard_rejections=0;
for case in cases{
let mut frames=BTreeMap::<String,Vec<Vec<u64>>>::new();let mut ledger=BTreeMap::<Vec<u64>,i32>::new();
for visit in case["visits"].as_array().unwrap(){let name=visit["name"].as_str().unwrap();let p=all.iter().find(|p|p.source().name==name).unwrap();let inputs=p.source().inputs.iter().map(|w|visit["inputs"][&w.name].as_u64().unwrap_or_else(||panic!("missing {} for {}",w.name,name))).collect::<Vec<_>>();let e=p.generate(&inputs)?;for t in&e.receives{*ledger.entry(t.clone()).or_default()-=1}for t in&e.sends{*ledger.entry(t.clone()).or_default()+=1}frames.entry(name.to_string()).or_default().push(e.frame);}
let lookup=case["visits"].as_array().unwrap().iter().find(|v|v["name"].as_str().unwrap().contains("call_resolve_zero_value")).unwrap();
let lp=all.iter().find(|p|p.source().name==lookup["name"].as_str().unwrap()).unwrap();
let base=lp.source().inputs.iter().map(|w|lookup["inputs"][&w.name].as_u64().unwrap()).collect::<Vec<_>>();
let mut changes=vec![("parent_hot",(1u64<<32)+if case["cold"]==true{2599}else{99}),("clock",u64::MAX),("metadata_time",9),("warm_time",9),("property_time",9),("return_descriptor_time",9),("return_size_time",9),("account_code_size_exists",(1u64<<32)+1+(1u64<<40)),("account_code_size_exists",1u64<<32),("account_code_size_exists",1),("account_code_owner",0),("target_high",1u64<<32)];
if case["cold"]==true{changes.extend([("journal_frontier",10),("trail_top",u64::MAX),("journal_time",9)]);}
for(field,value)in changes{let mut input=base.clone();let i=lp.source().inputs.iter().position(|w|w.name==field).unwrap();input[i]=value;assert!(lp.generate(&input).is_err(),"unexpected admitted {}={}",field,value);guard_rejections+=1;}
let mut native=base.clone();for field in["target_middle","target_high"]{let i=lp.source().inputs.iter().position(|w|w.name==field).unwrap();native[i]=0;}assert!(lp.generate(&native).is_err());guard_rejections+=1;
let boundary:Boundary=serde_json::from_value(case["boundary"].clone())?;let mut expected=BTreeMap::<Vec<u64>,i32>::new();for t in&boundary.resources.sends{*expected.entry(t.clone()).or_default()-=1}for t in&boundary.resources.receives{*expected.entry(t.clone()).or_default()+=1}ledger.retain(|_,n|*n!=0);expected.retain(|_,n|*n!=0);assert_eq!(ledger,expected,"unclosed resolution/account/warmth/journal/entry records");
let sources=frames.keys().map(|n|all.iter().find(|p|p.source().name==*n).unwrap().clone()).collect::<Vec<_>>();let fs=frames.values().cloned().collect::<Vec<_>>();let counts=fs.iter().map(|f|f.len()as u32).collect::<Vec<_>>();let program=link::program(&sources,&counts,&boundary)?;let proof=program.prove(&fs)?;assert!(program.verify(&proof));
if case["opcode"]==0xf2{let i=sources.iter().position(|p|p.source().name=="declare_cold_frame_profile").unwrap();for field in["storage_context_final_value_2","storage_context_final_value_3"]{let mut input=sources[i].source().inputs.iter().map(|w|fs[i][0][sources[i].layout().iter().find(|v|v.name.as_deref()==Some(&w.name)).unwrap().column as usize]).collect::<Vec<_>>();let col=sources[i].source().inputs.iter().position(|w|w.name==field).unwrap();input[col]^=if field.ends_with("_2"){1<<33}else{1};let mut bad=fs.clone();bad[i][0]=sources[i].generate(&input)?.frame;assert!(reject(&program,&bad));controls+=1;}let mut cs=counts.clone();cs[i]=0;let missing=link::program(&sources,&cs,&boundary)?;let mut bad=fs.clone();bad[i].clear();assert!(reject(&missing,&bad));controls+=1;}
if case["cold"]==true {
 for (source,field,bit) in [("declare_account_fields_1","final_persistent_epoch_0",1),("declare_account_warmth_1","final_warm_0",1)] {
  let i=sources.iter().position(|p|p.source().name==source).unwrap();
  let mut input=sources[i].source().inputs.iter().map(|w|fs[i][0][sources[i].layout().iter().find(|v|v.name.as_deref()==Some(&w.name)).unwrap().column as usize]).collect::<Vec<_>>();
  let col=sources[i].source().inputs.iter().position(|w|w.name==field).unwrap();input[col]^=bit;
  let mut bad=fs.clone();bad[i][0]=sources[i].generate(&input)?.frame;assert!(reject(&program,&bad));controls+=1;
 }
}
reports.push(json!({"opcode":case["opcode"],"cold_account":case["cold"],"parent_static":case["parent_static"],"undefined_child_opcode":case["fault"],"expected_child_epoch":case["child_epoch"],"proof_bytes":proof.len()}));}
let geometry=all.iter().filter(|p|p.source().name.contains("call_resolve_zero_value")||p.source().name.contains("entry_zero_value")||p.source().name=="declare_cold_frame_profile").map(|p|json!({"source":p.source().name,"primary_words":p.witness_words(),"arithmetic_images":p.images().unwrap().matrix.rows.len()})).collect::<Vec<_>>();
let report=json!({"scope":"Starts from a valid externally supplied prepared zero-value packet and admitted raw account/warmth facts. Actual metadata/warmth histories, a cold warmth journal append, journal declarations, return-data clearing, allocation/cold initialization, child STOP/shared fault and parent resumption are all connected. Account fact authentication, code-object binding, preparation, settlement and whole-block allocator admission remain external.","proofs":reports,"forged_profile_account_warmth_or_missing_provider_rejected":controls,"source_guard_rejections":guard_rejections,"geometry":geometry});std::fs::write(".local/call-resolution-proof-report.json",serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())}
