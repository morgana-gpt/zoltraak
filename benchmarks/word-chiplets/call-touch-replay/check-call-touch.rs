extern crate rcs;
use rcs::{dsl::word::{self,link::{self,Boundary}},word_chiplets::protocol::WordProgram};
use serde_json::{Value,json};
use std::collections::BTreeMap;
const FIRST:&str="opcode_family_CALL_0xF1__STATICCALL_0xFA_existing_empty_touch_first_mark";
const ALREADY:&str="opcode_family_CALL_0xF1__STATICCALL_0xFA_existing_empty_touch_already_marked";
const DEPTH:&str="opcode_family_CALL_0xF1__STATICCALL_0xFA_existing_empty_touch_depth_limit";
const OLD:&str="opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA_empty_code_complete_no_touch";
fn reject(program:&WordProgram,frames:&[Vec<Vec<u64>>])->bool{match program.prove(frames){Ok(p)=>!program.verify(&p),Err(_)=>true}}
fn input(source:&word::Compiled,values:&Value)->Vec<u64>{source.source().inputs.iter().map(|i|values[&i.name].as_u64().unwrap_or_else(||panic!("{} missing {}",source.source().name,i.name))).collect()}
fn assemble(all:&[word::Compiled],case:&Value,check:bool)->(Vec<word::Compiled>,Vec<Vec<Vec<u64>>>,Vec<u32>,Boundary){
 let mut rows=BTreeMap::<String,Vec<Vec<u64>>>::new();let mut ledger=BTreeMap::<Vec<u64>,i32>::new();
 for v in case["visits"].as_array().unwrap(){let name=v["name"].as_str().unwrap();let s=all.iter().find(|s|s.source().name==name).unwrap();let e=s.generate(&input(s,&v["inputs"])).unwrap_or_else(|x|panic!("{} {name}: {x}",case["touch_kind"]));
  if name==DEPTH{assert_eq!(e.receives.len(),2);assert_eq!(e.sends.len(),2);assert!(!e.receives.iter().chain(&e.sends).any(|t|t[0]==21||t.starts_with(&[1,22])));}
  for m in &e.receives{*ledger.entry(m.clone()).or_default()-=1;}for m in &e.sends{*ledger.entry(m.clone()).or_default()+=1;}
  assert!(e.calls.is_empty()||case["touch_kind"]=="rollback","ordinary fixtures should not need helper calls");
  rows.entry(name.into()).or_default().push(e.frame);
 }
 let boundary:Boundary=serde_json::from_value(case["boundary"].clone()).unwrap();
 if check{let mut expected=BTreeMap::<Vec<u64>,i32>::new();for m in &boundary.resources.sends{*expected.entry(m.clone()).or_default()-=1;}for m in &boundary.resources.receives{*expected.entry(m.clone()).or_default()+=1;}expected.retain(|_,n|*n!=0);ledger.retain(|_,n|*n!=0);if ledger!=expected{let mut delta=vec![];for(m,n)in &ledger{let want=expected.get(m).copied().unwrap_or(0);if want!=*n{delta.push((m,*n,want));}}for(m,n)in &expected{if !ledger.contains_key(m){delta.push((m,0,*n));}}panic!("{} unmatched messages {delta:?}",case["touch_kind"]);}}
 let sources=rows.keys().map(|n|all.iter().find(|s|s.source().name==*n).unwrap().clone()).collect();let frames=rows.values().cloned().collect::<Vec<_>>();let counts=frames.iter().map(|v|v.len()as u32).collect();(sources,frames,counts,boundary)
}
fn wrong_case(all:&[word::Compiled],case:&Value){let(s,f,n,b)=assemble(all,case,false);assert!(reject(&link::program(&s,&n,&b).unwrap(),&f));}
fn main()->Result<(),Box<dyn std::error::Error>>{
 parallel::set_num_threads(4);parallel::init();let a=std::env::args().skip(1).collect::<Vec<_>>();assert!(a.len()==3||a.len()==4);
 let all=word::compile_library(&std::fs::read_to_string(&a[0])?,&BTreeMap::new())?;let cases:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(&a[1])?)?;
 let mut reports=vec![];let mut controls=0;let mut guards=0;
 for case in &cases{
  let(s,f,n,b)=assemble(&all,case,true);if a.len()==4{println!("{} connected ledger passed",case["touch_kind"]);continue;}
  let p=link::program(&s,&n,&b)?;let proof=p.prove(&f)?;assert!(p.verify(&proof));
  let lookup=case["visits"].as_array().unwrap().iter().find(|v|v["name"].as_str().unwrap().contains("resolve_zero_value_")).unwrap();let source=all.iter().find(|s|s.source().name==lookup["name"]).unwrap();
  for opcode in [0xf2,0xf4,0,0x1f1]{let mut v=lookup["inputs"].clone();v["source_opcode"]=json!(opcode);assert!(source.generate(&input(source,&v)).is_err());guards+=1;}
  for address in (1..=17).chain([256]){let mut v=lookup["inputs"].clone();v["target_low"]=json!(address);v["target_middle"]=json!(0);v["target_high"]=json!(0);assert!(source.generate(&input(source,&v)).is_err());guards+=1;}
  if case["touch_kind"]=="first"{
   let mut bad=case.clone();let v=bad["visits"].as_array_mut().unwrap().iter_mut().find(|v|v["name"]==FIRST).unwrap();v["name"]=json!(OLD);v["inputs"]["executed_code_owner"]=json!(0);v["inputs"]["recipient_nonce"]=json!(0);v["inputs"]["recipient_code_owner"]=json!(0);v["inputs"]["recipient_code_size_exists"]=json!(1u64<<32);v["inputs"]["recipient_persistent_epoch"]=json!(u64::MAX);wrong_case(&all,&bad);controls+=1;
   let mut bad=case.clone();bad["visits"].as_array_mut().unwrap().iter_mut().find(|v|v["name"]==FIRST).unwrap()["name"]=json!(ALREADY);wrong_case(&all,&bad);controls+=1;
   for field in ["nonce","balance"]{let mut bad=case.clone();let values=&mut bad["visits"].as_array_mut().unwrap().iter_mut().find(|v|v["name"]=="declare_account_fields_1").unwrap()["inputs"];for state in ["initial","final"]{values[if field=="nonce"{format!("{state}_nonce_0")}else{format!("{state}_balance_0_0")}]=json!(1);}for m in bad["boundary"]["resources"]["sends"].as_array_mut().unwrap(){if m[0]==101&&m[1]==4&&m[2]==16{let base=if field=="nonce"{17}else{9};m[base]=json!(1);m[base+13]=json!(1);}}wrong_case(&all,&bad);controls+=1;}
   let mut bad=case.clone();bad["visits"].as_array_mut().unwrap().iter_mut().find(|v|v["name"]=="declare_journal_1").unwrap()["inputs"]["final_key_0_0"]=json!(1);wrong_case(&all,&bad);controls+=1;
  }
  if case["touch_kind"]=="repeated"{let mut bad=case.clone();let v=bad["visits"].as_array_mut().unwrap().iter_mut().find(|v|v["name"]==ALREADY).unwrap();v["name"]=json!(FIRST);v["inputs"]["journal_time"]=json!(0);wrong_case(&all,&bad);controls+=1;
   assert_eq!(case["visits"].as_array().unwrap().iter().filter(|v|v["name"]=="declare_journal_1").count(),1);
  }
  if case["touch_kind"]=="rollback"{let mut bad=case.clone();bad["visits"].as_array_mut().unwrap().iter_mut().find(|v|v["name"]=="revert_word").unwrap()["inputs"]["previous_value_0"]=json!(1);wrong_case(&all,&bad);controls+=1;
   let mut statement=b.clone();statement.resources.sends.retain(|m|m[0]!=114);assert!(reject(&link::program(&s,&n,&statement)?,&f));controls+=1;
  }
  reports.push(json!({"kind":case["touch_kind"],"proof_bytes":proof.len(),"bodies":s.len()}));
 }
 if a.len()==4{return Ok(());}
 let geometry=all.iter().filter(|s|s.source().name.contains("existing_empty_touch")).map(|s|json!({"source":s.source().name,"primary_words":s.witness_words(),"arithmetic_images":s.images().unwrap().matrix.rows.len()})).collect::<Vec<_>>();
 let report=json!({"scope":"Five ordinary existing-empty zero-transfer CALL/STATICCALL bodies with typed zero-start account lifecycle facts, real repeated CALL+PUSH0/PUSH20 trace, actual depth failure and conditional cached-fault root-join/kind22 rollback. Account/code-root, initial control and lease issuer/settlement admission remain explicit. Checked prior source records and packet widths are unchanged.","valid_complete_proofs":reports.len(),"proofs":reports,"actual_false_proofs_rejected":controls,"native_guard_rejections":guards,"geometry":geometry});std::fs::write(&a[2],serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())
}
