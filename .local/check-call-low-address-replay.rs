extern crate rcs;
use rcs::{dsl::word::{self,link::{self,Boundary}},word_chiplets::protocol::WordProgram};
use serde_json::{Value,json};
use std::collections::BTreeMap;
fn reject(p:&WordProgram,f:&[Vec<Vec<u64>>])->bool{match p.prove(f){Ok(x)=>!p.verify(&x),Err(_)=>true}}
fn main()->Result<(),Box<dyn std::error::Error>>{
let mut sj:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/word-dsl-v2-call-low-address.json")?)?;
let engine:Vec<Value>=serde_json::from_str(&std::fs::read_to_string("/home/codex/work/evm-message-proof-artifacts/word-chiplets/memory-resources-terminals-v3/memory-resource-sources.json")?)?;
for n in["copy_resource_slice_done","copy_resource_resume"]{sj.push(engine.iter().find(|s|s["name"]==n).unwrap().clone());}
let all=word::compile_library(&serde_json::to_string(&sj)?,&BTreeMap::new())?;
let cases:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(".local/call-low-address-fixtures.json")?)?;
let mut reports=vec![];let mut controls=0;let mut guard_rejections=0;let mut ignored_native_conversions=0;
for case in cases{
let mut frames=BTreeMap::<String,Vec<Vec<u64>>>::new();let mut ledger=BTreeMap::<Vec<u64>,i32>::new();
for visit in case["visits"].as_array().unwrap(){let name=visit["name"].as_str().unwrap();let p=all.iter().find(|p|p.source().name==name).unwrap();let inputs=p.source().inputs.iter().map(|w|visit["inputs"][&w.name].as_u64().unwrap_or_else(||panic!("missing {} for {}",w.name,name))).collect::<Vec<_>>();let e=p.generate(&inputs)?;for t in&e.receives{*ledger.entry(t.clone()).or_default()-=1}for t in&e.sends{*ledger.entry(t.clone()).or_default()+=1}frames.entry(name.to_string()).or_default().push(e.frame);}
let lookup=case["visits"].as_array().unwrap().iter().find(|v|v["name"].as_str().unwrap().contains("call_resolve_zero_value")).unwrap();
let lp=all.iter().find(|p|p.source().name==lookup["name"].as_str().unwrap()).unwrap();
let base=lp.source().inputs.iter().map(|w|lookup["inputs"][&w.name].as_u64().unwrap()).collect::<Vec<_>>();
let mut changes=vec![("parent_hot",(1u64<<32)+if case["cold"]==true{2599}else{99}),("clock",u64::MAX),("metadata_time",9),("warm_time",9),("property_time",9),("return_descriptor_time",9),("return_size_time",9),("account_code_size_exists",(1u64<<32)+1+(1u64<<40)),("account_code_size_exists",1u64<<32),("account_code_size_exists",1),("account_code_owner",0)];
if case["cold"]==true{changes.extend([("journal_frontier",10),("trail_top",u64::MAX),("journal_time",9)]);}
for(field,value)in changes{let mut input=base.clone();let i=lp.source().inputs.iter().position(|w|w.name==field).unwrap();input[i]=value;assert!(lp.generate(&input).is_err(),"unexpected admitted {}={}",field,value);guard_rejections+=1;}
if case["target_address"]==0 {
 for address in (1u64..=17).chain([256]){let mut input=base.clone();let column=lp.source().inputs.iter().position(|word|word.name=="target_low").unwrap();input[column]=address;assert!(lp.generate(&input).is_err());guard_rejections+=1;}
 for address in [0u64,18,255,257,u64::MAX]{let mut input=base.clone();let column=lp.source().inputs.iter().position(|word|word.name=="target_low").unwrap();input[column]=address;assert!(lp.generate(&input).is_ok());}
}

let pv=case["visits"].as_array().unwrap().iter().find(|v|v["name"].as_str().unwrap().contains("prepare_")).unwrap();
let pp=all.iter().find(|p|p.source().name==pv["name"].as_str().unwrap()).unwrap();let pi=pp.source().inputs.iter().map(|w|pv["inputs"][&w.name].as_u64().unwrap()).collect::<Vec<_>>();
let argument_count=if case["opcode"]==0xf1||case["opcode"]==0xf2{7}else{6};
let mut changes=vec![("hot",((argument_count-1)<<32)|10000),("hot",(1025u64<<32)|10000),("clock",u64::MAX),("pc",u64::MAX),("input_length",1u64<<26),("output_length",1u64<<26),("storage_context_time",8),("code_time",8),("argument_time_0",8)];
if case["grow"]==true{changes.push(("input_offset_1",1));}
for(field,value)in changes{let mut input=pi.clone();let i=pp.source().inputs.iter().position(|w|w.name==field).unwrap();input[i]=value;assert!(pp.generate(&input).is_err(),"unexpected preparation admission {}={}",field,value);guard_rejections+=1;}
let mut invalid_opcode=pi.clone();let opcode_column=pp.source().inputs.iter().position(|word|word.name=="source_opcode").unwrap();invalid_opcode[opcode_column]=0;assert!(pp.generate(&invalid_opcode).is_err());guard_rejections+=1;
if case["target_address"]==0&&case["cold"]==false {
 // Prepared message: one tag, ten header words, then four context words.
 const PREPARED_TARGET_START:usize=1+10+4;
 for address in [17u64,256]{
  let mut input=pi.clone();let column=pp.source().inputs.iter().position(|word|word.name=="target_word_0").unwrap();input[column]=address;
  let evaluation=pp.generate(&input)?;let packet=evaluation.sends.iter().find(|tuple|tuple[0]==28).unwrap();
  assert_eq!(&packet[PREPARED_TARGET_START..PREPARED_TARGET_START+3],&[address,0,0]);
  let mut low=base.clone();let column=lp.source().inputs.iter().position(|word|word.name=="target_low").unwrap();low[column]=address;assert!(lp.generate(&low).is_err());ignored_native_conversions+=1;
 }
}
if case["delegate"]==true {
 let visit=case["visits"].as_array().unwrap().iter().find(|visit|visit["name"]=="opcode_DELEGATECALL_0xF4_entry").unwrap();
 let source=all.iter().find(|source|source.source().name=="opcode_DELEGATECALL_0xF4_entry").unwrap();
 let input=source.source().inputs.iter().map(|word|visit["inputs"][&word.name].as_u64().unwrap()).collect::<Vec<_>>();
 for(field,value)in[("parent_caller_high",1u64<<32),("parent_caller_time",10),("parent_value_time",10)]{
  let mut bad=input.clone();let column=source.source().inputs.iter().position(|word|word.name==field).unwrap();bad[column]=value;assert!(source.generate(&bad).is_err());guard_rejections+=1;
 }
}
let boundary:Boundary=serde_json::from_value(case["boundary"].clone())?;let mut expected=BTreeMap::<Vec<u64>,i32>::new();for t in&boundary.resources.sends{*expected.entry(t.clone()).or_default()-=1}for t in&boundary.resources.receives{*expected.entry(t.clone()).or_default()+=1}ledger.retain(|_,n|*n!=0);expected.retain(|_,n|*n!=0);assert_eq!(ledger,expected,"unclosed preparation/resolution/account/warmth/journal/entry records");
let sources=frames.keys().map(|n|all.iter().find(|p|p.source().name==*n).unwrap().clone()).collect::<Vec<_>>();let fs=frames.values().cloned().collect::<Vec<_>>();let counts=fs.iter().map(|f|f.len()as u32).collect::<Vec<_>>();let program=link::program(&sources,&counts,&boundary)?;let proof=program.prove(&fs)?;assert!(program.verify(&proof));
if case["target_address"]==18&&case["cold"]==false {
 let index=sources.iter().position(|source|source.source().name.ends_with("_code_low_address")).unwrap();
 for field in ["address_is_zero","address_is_native_256"]{
  let column=sources[index].layout().iter().find(|word|word.name.as_deref()==Some(field)).unwrap().column as usize;
  let mut bad=fs.clone();bad[index][0][column]^=1;assert!(reject(&program,&bad));controls+=1;
 }
}
if case["opcode"]==0xf2{let i=sources.iter().position(|p|p.source().name=="declare_cold_frame_profile").unwrap();for field in["storage_context_final_value_2","storage_context_final_value_3"]{let mut input=sources[i].source().inputs.iter().map(|w|fs[i][0][sources[i].layout().iter().find(|v|v.name.as_deref()==Some(&w.name)).unwrap().column as usize]).collect::<Vec<_>>();let col=sources[i].source().inputs.iter().position(|w|w.name==field).unwrap();input[col]^=if field.ends_with("_2"){1<<33}else{1};let mut bad=fs.clone();bad[i][0]=sources[i].generate(&input)?.frame;assert!(reject(&program,&bad));controls+=1;}let mut cs=counts.clone();cs[i]=0;let missing=link::program(&sources,&cs,&boundary)?;let mut bad=fs.clone();bad[i].clear();assert!(reject(&missing,&bad));controls+=1;}
if case["cold"]==true {
 for (source,field,bit) in [("declare_account_fields_1","final_persistent_epoch_0",1),("declare_account_warmth_1","final_warm_0",1)] {
  let i=sources.iter().position(|p|p.source().name==source).unwrap();
  let mut input=sources[i].source().inputs.iter().map(|w|fs[i][0][sources[i].layout().iter().find(|v|v.name.as_deref()==Some(&w.name)).unwrap().column as usize]).collect::<Vec<_>>();
  let col=sources[i].source().inputs.iter().position(|w|w.name==field).unwrap();input[col]^=bit;
  let mut bad=fs.clone();bad[i][0]=sources[i].generate(&input)?.frame;assert!(reject(&program,&bad));controls+=1;
 }
}
let i=sources.iter().position(|p|p.source().name==pp.source().name).unwrap();
for field in if pp.source().inputs.iter().any(|word|word.name=="memory_gas"){vec!["requested_gas_1","memory_gas"]}else{vec!["requested_gas_1"]}{
 let mut input=pi.clone();let col=pp.source().inputs.iter().position(|w|w.name==field).unwrap();input[col]^=1;let mut bad=fs.clone();bad[i][0]=pp.generate(&input)?.frame;assert!(reject(&program,&bad));controls+=1;
}
if case["opcode"]==0xf1||case["opcode"]==0xf2{
 let mut statement=boundary.clone();let cell=statement.resources.sends.iter_mut().find(|v|v.starts_with(&[1,3,5,4])).unwrap();cell[5]=1;
 let bad=link::program(&sources,&counts,&statement)?;assert!(reject(&bad,&fs));controls+=1;
}
if case["delegate"]==true {
 let entry=sources.iter().position(|source|source.source().name=="opcode_DELEGATECALL_0xF4_entry").unwrap();
 let profile=sources.iter().position(|source|source.source().name=="declare_cold_frame_profile").unwrap();
 let getter=sources.iter().position(|source|source.source().name.starts_with("opcode_family_ADDRESS_")).unwrap();
 for(index,row,field)in[(entry,0,"parent_caller_low"),(entry,0,"parent_call_value_3"),(profile,0,"storage_context_final_value_3"),(getter,1,"field_value_3")]{
  let source=&sources[index];let mut input=source.source().inputs.iter().map(|word|fs[index][row][source.layout().iter().find(|column|column.name.as_deref()==Some(&word.name)).unwrap().column as usize]).collect::<Vec<_>>();
  let column=source.source().inputs.iter().position(|word|word.name==field).unwrap();input[column]^=1;let mut bad=fs.clone();bad[index][row]=source.generate(&input)?.frame;assert!(reject(&program,&bad));controls+=1;
 }
 if case["parent_next_fault"]==false&&case["grow"]==false{
  let mut missing=boundary.clone();missing.resources.sends.retain(|tuple|!tuple.starts_with(&[1,4,5,0x33]));let orphan=link::program(&sources,&counts,&missing)?;assert!(reject(&orphan,&fs));controls+=1;
 }
}
reports.push(json!({"opcode":case["opcode"],"target_address":case["target_address"],"delegate":case["delegate"],"parent_next_fault":case["parent_next_fault"],"memory_growth":case["grow"],"cold_account":case["cold"],"parent_static":case["parent_static"],"undefined_child_opcode":case["fault"],"expected_child_epoch":case["child_epoch"],"proof_bytes":proof.len()}));}
let geometry=all.iter().filter(|p|p.source().name.starts_with("call_resolve_zero_value_")).map(|p|json!({"source":p.source().name,"primary_words":p.witness_words(),"arithmetic_images":p.images().unwrap().matrix.rows.len()})).collect::<Vec<_>>();
let report=json!({"scope":"Zero-explicit-value ordinary nonempty/nonnative low-address targets, with upper address limbs literally zero. The exact selected native set is 1 through 17 and 256; (low < 18) = (low = 0), together with low != 256, excludes precisely that set. Full original operands retain discarded bits above the 160-bit address. Real preparation, account/warmth/journal providers, unchanged entry and child/return flows are connected. Account/code/root authentication and allocator authority remain external.","proofs":reports,"fresh_forged_inheritance_state_helper_provider_or_missing_history_rejected":controls,"source_guard_rejections":guard_rejections,"ignored_high_operand_native_conversions_rejected":ignored_native_conversions,"selected_native_set":(1u64..=17).chain([256]).collect::<Vec<_>>(),"geometry":geometry});std::fs::write(".local/call-low-address-proof-report.json",serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())}
