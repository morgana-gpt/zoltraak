extern crate rcs;
use rcs::{dsl::word::{self,link::{self,Boundary}},word_chiplets::protocol::WordProgram};
use serde_json::{Value,json};
use std::collections::BTreeMap;
fn reject(program:&WordProgram,frames:&[Vec<Vec<u64>>])->bool{match program.prove(frames){Ok(proof)=>!program.verify(&proof),Err(_)=>true}}
fn input(source:&word::Compiled,values:&Value)->Vec<u64>{source.source().inputs.iter().map(|i|values[&i.name].as_u64().unwrap_or_else(||panic!("{}: missing {}",source.source().name,i.name))).collect()}
fn change(source:&word::Compiled,frame:&[u64],field:&str)->Vec<u64>{let mut values=source.source().inputs.iter().map(|i|frame[source.layout().iter().find(|w|w.name.as_deref()==Some(&i.name)).unwrap().column as usize]).collect::<Vec<_>>();let index=source.source().inputs.iter().position(|i|i.name==field).unwrap();values[index]^=1;source.generate(&values).unwrap().frame}
fn main()->Result<(),Box<dyn std::error::Error>>{
 parallel::set_num_threads(4);parallel::init();let a=std::env::args().skip(1).collect::<Vec<_>>();assert!(a.len()==5||a.len()==6,"old-source-json BE-source-json copy-terminals-json fixture-json report-json [--generate-only]");
 let mut records:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(&a[0])?)?;
 let current:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(&a[1])?)?;
 records.extend(current.into_iter().filter(|v|v["name"].as_str().unwrap().starts_with("keccak_be_")));
 let terminals:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(&a[2])?)?;
 for terminal in terminals{if !records.iter().any(|s|s["name"]==terminal["name"]){records.push(terminal);}}
 let all=word::compile_library(&serde_json::to_string(&records)?,&BTreeMap::new())?;
 let cases:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(&a[3])?)?;let mut reports=vec![];let mut controls=0;
 for case in &cases{
  let mut grouped=BTreeMap::<String,Vec<Vec<u64>>>::new();let mut ledger=BTreeMap::<Vec<u64>,i32>::new();let mut owned_permutation_receipt=None;
  for visit in case["visits"].as_array().unwrap(){let name=visit["name"].as_str().unwrap();let source=all.iter().find(|s|s.source().name==name).unwrap_or_else(||panic!("missing {name}"));let execution=source.generate(&input(source,&visit["inputs"]))?;
   for tuple in &execution.receives{*ledger.entry(tuple.clone()).or_default()-=1;}
   for tuple in &execution.sends{*ledger.entry(tuple.clone()).or_default()+=1;}
   if name=="keccak_be_tail_one_to_32_word_alignment_0"{assert_eq!(&execution.sends[0][4..8],case["loader_hash_digest"].as_array().unwrap().iter().map(|v|v.as_u64().unwrap()).collect::<Vec<_>>());owned_permutation_receipt=Some(execution.sends[0].clone());}
   grouped.entry(name.into()).or_default().push(execution.frame);
  }
  assert!(owned_permutation_receipt.is_some());ledger.retain(|_,n|*n!=0);
  let boundary:Boundary=serde_json::from_value(case["boundary"].clone())?;
  assert!(!boundary.resources.sends.iter().chain(&boundary.resources.receives).any(|m|matches!(m[0],32|34|118)));
  let mut expected=BTreeMap::<Vec<u64>,i32>::new();for m in &boundary.resources.sends{*expected.entry(m.clone()).or_default()-=1;}for m in &boundary.resources.receives{*expected.entry(m.clone()).or_default()+=1;}expected.retain(|_,n|*n!=0);
  if ledger!=expected{let mut delta=vec![];for(m,n)in &ledger{let e=expected.get(m).copied().unwrap_or(0);if e!=*n{delta.push((m,*n,e));}}for(m,n)in &expected{if !ledger.contains_key(m){delta.push((m,0,*n));}}panic!("{} unmatched messages {delta:?}",case["kind"]);}
  let sources=grouped.keys().map(|name|all.iter().find(|s|s.source().name==*name).unwrap().clone()).collect::<Vec<_>>();let frames=grouped.values().cloned().collect::<Vec<_>>();let counts=frames.iter().map(|f|f.len()as u32).collect::<Vec<_>>();
  if a.len()==6{println!("{} owned loader -> actual BE hash -> property -> one-hop CALL ledger passed",case["kind"]);continue;}
  let program=link::program(&sources,&counts,&boundary)?;let proof=program.prove(&frames)?;assert!(program.verify(&proof));
  let sponge=sources.iter().position(|s|s.source().name=="keccak_be_tail_one_to_32_word_alignment_0").unwrap();
  for field in ["source_cell_0_3","source_owner","source_address"]{let mut bad=frames.clone();bad[sponge][0]=change(&sources[sponge],&bad[sponge][0],field);assert!(reject(&program,&bad));controls+=1;}
  let index=sources.iter().position(|s|s.source().name=="code_load_hash_complete").unwrap();for field in ["digest_0","code_size"]{let mut bad=frames.clone();bad[index][0]=change(&sources[index],&bad[index][0],field);assert!(reject(&program,&bad));controls+=1;}
  let begin=sources.iter().position(|s|s.source().name=="keccak_be_begin_nonempty").unwrap();let mut bad=frames.clone();bad[begin].clear();let mut n=counts.clone();n[begin]=0;assert!(reject(&link::program(&sources,&n,&boundary)?,&bad));controls+=1;
  reports.push(json!({"kind":case["kind"],"original_case":case["original_case"],"proof_bytes":proof.len(),"bodies":sources.len(),"hash_receipt":owned_permutation_receipt,"external_hash_messages":0}));
 }
 if a.len()==6{return Ok(());}
 let report=json!({"scope":"Actual fresh-owner code scanner/first-word property -> namespace-5 request/begin/BE permutation -> authenticated digest receipt -> manifest -> one-hop CALL, including self and A-to-B-to-C cases. External hash receipts are removed. Account/code-root and initial request/allocator admission remain explicit boundaries; no transaction or block authentication claim.","valid_complete_proofs":reports.len(),"proofs":reports,"actual_false_proofs_rejected":controls,"checked_SHA3_sources_changed":false});std::fs::write(&a[4],serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())
}
