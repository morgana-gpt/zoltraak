pub use rcs::{Error,ErrorPath,ErrorType,Result,K}; pub use rcs::word_chiplets;
#[path="/home/codex/work/lean-agents/word-arithmetic-migration/.local/word_current.rs"]mod word;
use word::*;use word::link::Boundary;use std::collections::BTreeMap;
type Inputs=BTreeMap<String,u64>;
mod connected_copy;
fn next(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn random(s:&mut u64)->[u64;4]{std::array::from_fn(|_|next(s))}
fn bytes(a:[u64;4])->Vec<u8>{a.into_iter().rev().flat_map(u64::to_be_bytes).collect()}
fn limbs(a:&[u8])->Vec<u64>{a.chunks_exact(8).rev().map(|v|u64::from_be_bytes(v.try_into().unwrap())).collect()}
fn assign(m:&mut Inputs,p:&str,a:[u64;4]){for(i,v)in a.into_iter().enumerate(){m.insert(format!("{p}_{i}"),v);}}
fn evaluate(c:&Compiled,m:&Inputs)->Result<Execution>{c.evaluate(&c.source().inputs.iter().map(|v|*m.get(&v.name).unwrap_or_else(||panic!("{} missing {}",c.source().name,v.name))).collect::<Vec<_>>())}
fn price(w:u64)->u64{3*w+w*w/512}
fn add(c:usize,e:Execution,all:&[Compiled],frames:&mut[Vec<Vec<u64>>],boundary:&mut Boundary)->Result<()>{
 if frames[c].len()>=2{return Ok(())}assert!(e.admitted);for call in&e.calls{
  let i=all.iter().position(|c|c.source().callable.as_ref().is_some_and(|v|v.name==call.callee)).unwrap();
  let h=all[i].evaluate(&call.arguments)?;assert!(h.admitted);assert_eq!(h.returns,call.results);frames[i].push(h.frame);
 }
 boundary.resources.sends.extend(e.receives);boundary.resources.receives.extend(e.sends);frames[c].push(e.frame);Ok(())
}
fn main()->std::result::Result<(),Box<dyn std::error::Error>>{
 parallel::set_num_threads(4);parallel::init();let mut seed=0x7265736f75726365;
 let mut sources:Vec<Source>=serde_json::from_str(&std::fs::read_to_string(".local/memory-resource-sources.json")?)?;assert_eq!(sources.len(),113);
 let helpers:Vec<Source>=serde_json::from_str(&std::fs::read_to_string(".local/memory-copy-sources.json")?)?;sources.extend([helpers[3].clone(),helpers[4].clone()]);
 let bounded:Vec<Source>=serde_json::from_str(&std::fs::read_to_string(".local/prefix-bounded-source.json")?)?;sources.extend(bounded);
 let all=compile_library(&serde_json::to_string(&sources)?,&BTreeMap::new())?;
 let descriptions=all.iter().map(Compiled::public_description).collect::<Vec<_>>();std::fs::write(".local/memory-resource-layouts.json",serde_json::to_vec(&descriptions)?)?;
 let mut frames=vec![vec![];all.len()];let mut boundary=Boundary::default();let mut memory_cases=0;let mut resource_cases=0;
 for i in 0..42{
  let c=&all[i];let name=&c.source().name;let load=name.contains("MLOAD");let byte=name.contains("MSTORE8");let grow=name.ends_with("_grow")||name.ends_with("_grow_one");
  let q=name.split("window_").nth(1).map(|s|s[..1].parse::<usize>().unwrap());
  for residual in 0..8{
   if q.is_none()&&residual>0{continue}if !byte&&q==Some(0)&&residual==0{continue}
   let offset=32+q.unwrap_or(0)*8+residual;let required=(offset as u64+if byte{1}else{32}+31)/32;
   let old=if name.ends_with("_grow_one"){required-1}else if grow{0}else{required+1};let gas=100_000;
   let after=gas-3-if grow{price(required)-price(old)}else{0};let hot=gas|(4<<32)|(old<<43);
   let first=random(&mut seed);let second=random(&mut seed);let value=random(&mut seed);
   let mut m=Inputs::from_iter([("run",1),("frame",2),("code",3),("clock",100),("pc",0),("hot",hot),("code_size",32),("top_time",1),("lower_time",2),("memory_first_time",3),("memory_second_time",4),("code_time",5),("expanded_gas",after)].map(|(k,v)|(k.into(),v)));
   assign(&mut m,"code_word",[0,0,0,0x5b<<56]);assign(&mut m,"stack_top",[offset as u64,0,0,0]);assign(&mut m,"stack_lower",value);assign(&mut m,"memory_first",first);assign(&mut m,"memory_second",second);
   let e=evaluate(c,&m)?;assert!(e.admitted,"{name} offset{offset}");let mut ram=[bytes(first),bytes(second)].concat();let at=offset%32;
   let expected=if load{ram[at..at+32].to_vec()}else{if byte{ram[at]=value[0]as u8}else{ram[at..at+32].copy_from_slice(&bytes(value))}ram[..32].to_vec()};assert_eq!(e.outputs,limbs(&expected),"{name} offset{offset}");
   let expected_hot=after|((if load{4}else{2})<<32)|((if grow{required}else{old})<<43);assert_eq!(e.sends[0][7],expected_hot);
   add(i,e,&all,&mut frames,&mut boundary)?;memory_cases+=1;
  }
 }
 for i in 42..113{
  let c=&all[i];let name=&c.source().name;let mut m=Inputs::from_iter([
   ("run",1),("clock",100),("space",2),("source_owner",6),("source_index",5),("source_address",5),
   ("target_owner",7),("target_index",9),("target_address",64),("remaining",2),("valid",2),("backward",0),
   ("ticket",40),("whole_ticket",40),("job_ticket",100),("byte_offset",0),("source_offset",0),("target_offset",0),("count",16),
   ("first_time",1),("second_time",2),("target_time",3),("completed_clock",101),("dispatch",0x5b),("frame",2),("code",3),("pc",1),("hot",1000|(2<<32)|(4<<43)),("code_size",32)
  ].map(|(k,v)|(k.into(),v)));
  let first=random(&mut seed);let second=random(&mut seed);let old=random(&mut seed);
  assign(&mut m,"source_first",first);assign(&mut m,"source_second",second);assign(&mut m,"target_old",old);
  if name.starts_with("copy_resource_full_")&&!name.ends_with("_done"){
   let offset=name.split("window_").nth(1).map(|s|s[..1].parse::<u64>().unwrap()*8+1).unwrap_or(0);m.insert("byte_offset".into(),offset);
   if name.ends_with("_first"){m.insert("space".into(),0);m.insert("source_owner".into(),7);m.insert("target_index".into(),5);}
   if name.ends_with("_second"){m.insert("space".into(),0);m.insert("source_owner".into(),7);m.insert("target_index".into(),6);}
   for backward in [0,1]{m.insert("backward".into(),backward);let e=evaluate(c,&m)?;assert!(e.admitted,"{name}");let data=[bytes(first),bytes(second)].concat();assert_eq!(e.outputs,limbs(&data[offset as usize..offset as usize+32]));add(i,e,&all,&mut frames,&mut boundary)?;resource_cases+=1;}
   continue
  }else if name.starts_with("copy_resource_fragment_"){
   let zero=name.contains("_zero_");let qs=name.split("_source_").nth(1).unwrap()[..1].parse::<u64>().unwrap();let qt=name.split("_target_").nth(1).unwrap().parse::<u64>().unwrap();
   let second_alias=name.contains("_second_");let first_alias=name.contains("_first_");
   let source=qs*8+if second_alias&&qs==qt{1}else{0};let target=qt*8;let count=32-target;let valid=if zero{0}else{count};
   m.extend([("source_offset".into(),source),("target_offset".into(),target),("count".into(),count),("valid".into(),valid)]);
   if first_alias||second_alias{m.insert("space".into(),0);m.insert("source_owner".into(),7);m.insert("target_index".into(),if first_alias{5}else{6});}
   if source+valid<=32{m.insert("second_time".into(),110);}
   let mut expected=bytes(if first_alias{first}else if second_alias{second}else{old});let data=[bytes(first),bytes(second)].concat();
   for j in 0..count as usize{expected[target as usize+j]=if j<valid as usize{data[source as usize+j]}else{0};}
   let e=evaluate(c,&m)?;assert!(e.admitted,"{name}");assert_eq!(e.outputs,limbs(&expected),"{name}");add(i,e,&all,&mut frames,&mut boundary)?;resource_cases+=1;continue
  }else if name.starts_with("copy_resource_dispatch_"){
   let backward=name.ends_with("_backward");let fragment=name.contains("_fragment_");let zero=name.ends_with("_zero_bulk");
   m.insert("remaining".into(),if fragment{45}else{96});m.insert("valid".into(),if zero{0}else if fragment&&!backward{20}else if fragment{45}else{96});m.insert("target_address".into(),if fragment{65}else{64});
  }else if name=="copy_resource_full_done"||name=="copy_resource_zero_done"||name=="copy_resource_slice_done"{m.insert("remaining".into(),0);if name=="copy_resource_slice_done"{m.insert("valid".into(),0);}}
  if name=="copy_resource_full_done"{m.insert("packed".into(),m["space"]|(m["byte_offset"]<<3)|(m["target_index"]<<8)|(m["backward"]<<50));}
  let e=evaluate(c,&m)?;assert!(e.admitted,"{name}");add(i,e,&all,&mut frames,&mut boundary)?;resource_cases+=1;
  if name=="copy_resource_slice_next"{let mut bad=m.clone();bad.insert("whole_ticket".into(),100);bad.insert("job_ticket".into(),100);bad.insert("remaining".into(),0);bad.insert("valid".into(),0);assert!(!evaluate(c,&bad)?.admitted);}
 }
 for count in (0..=64).chain([u64::MAX]){let e=all[115].evaluate(&[count])?;assert_eq!(e.admitted,count<=32);if e.admitted{let mut expected=vec![0;32];expected[..count as usize].fill(255);assert_eq!(e.returns,limbs(&expected));frames[115].push(e.frame);boundary.calls.push(word::link::PublicCall{callee:"bounded_prefix_fixture".into(),arguments:vec![count],results:limbs(&expected)});}}
 assert!(frames.iter().all(|v|!v.is_empty()));let counts=frames.iter().map(|v|v.len()as u32).collect::<Vec<_>>();
 let program=word::link::program(&all,&counts,&boundary)?;let proof=program.prove(&frames)?;assert!(program.verify(&proof));std::fs::write(".local/memory-resource-local.proof",&proof)?;
 let mut changed_boundary=boundary.clone();changed_boundary.resources.sends[0][3]^=1;assert!(!word::link::program(&all,&counts,&changed_boundary)?.verify(&proof));
 let ci=all.iter().position(|c|c.source().name=="opcode_MLOAD_0x51_aligned_grow").unwrap();let column=all[ci].layout().iter().find(|v|v.name.as_deref()==Some("expanded_gas")).unwrap().column as usize;
 let mut bad=frames.clone();bad[ci][0][column]^=1;assert!(all[ci].check_native_relations(&bad[ci][0])?);match program.prove(&bad){Ok(p)=>assert!(!program.verify(&p)),Err(_)=>()};
 let done_indices=["copy_resource_full_done","copy_resource_slice_done","copy_resource_zero_done"].map(|name|all.iter().position(|c|c.source().name==name).unwrap());
 let terminal_sources=done_indices.iter().map(|&i|all[i].clone()).collect::<Vec<_>>();let terminal_frames=done_indices.iter().map(|&i|vec![frames[i][0].clone()]).collect::<Vec<_>>();let mut terminal_boundary=Boundary::default();
 for(i,c)in terminal_sources.iter().enumerate(){let frame=&terminal_frames[i][0];for tuple in c.receives(){terminal_boundary.resources.sends.push(tuple.iter().map(|e|e.constant^e.terms.iter().fold(0u64,|v,term|v^(K(frame[term.column as usize])*K(term.coefficient)).0)).collect());}for tuple in c.sends(){terminal_boundary.resources.receives.push(tuple.iter().map(|e|e.constant^e.terms.iter().fold(0u64,|v,term|v^(K(frame[term.column as usize])*K(term.coefficient)).0)).collect());}}
 let terminal_program=word::link::program(&terminal_sources,&[1,1,1],&terminal_boundary)?;let terminal_proof=terminal_program.prove(&terminal_frames)?;assert!(terminal_program.verify(&terminal_proof));std::fs::write(".local/copy-terminals.proof",&terminal_proof)?;
 for(control,column,mask)in[(0,6,1<<29),(1,9,1),(1,10,1),(2,6,1)]{let mut invalid=terminal_boundary.clone();invalid.resources.sends[control][column]^=mask;let invalid_program=word::link::program(&terminal_sources,&[1,1,1],&invalid)?;match invalid_program.prove(&terminal_frames){Ok(p)=>assert!(!invalid_program.verify(&p)),Err(_)=>()};}
 let(connected_bytes,connected_cases,connected_visits)=connected_copy::run(&all[42..113])?;
 let summary=serde_json::json!({"memoryOpcodeSources":42,"copyResourceSources":71,"memoryCases":memory_cases,"copyResourceCases":resource_cases,"fullLinkedProofsAccepted":2,"malformedResourceBoundaryRejected":1,"locallyValidForgedMemoryCallResultRejected":1,"locallyValidForgedWholeCopyTicketRejected":1,"equalTicketZeroRemainingJoinRejected":1,"boundedPrefixCases":66,"terminalTupleForgeriesRejected":4,"terminalProofBytes":terminal_proof.len(),"localProofBytes":proof.len(),"connectedProofBytes":connected_bytes,"connectedCopyCases":connected_cases,"connectedCopyVisits":connected_visits,"scope":"independent opcode/fragment byte results and connected forward/backward/overlap/zero-padding copy traces, with complete linked word proofs; no full EVM transaction/world-state equivalence claim"});
 std::fs::write(".local/memory-resource-validation.json",serde_json::to_vec_pretty(&summary)?)?;println!("{summary}");Ok(())
}
