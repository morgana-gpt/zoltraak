pub use rcs::{Error,ErrorPath,ErrorType,Result,K};pub use rcs::word_chiplets;
#[path="/home/codex/work/lean-agents/word-arithmetic-migration/.local/word_current.rs"]mod word;
use word::*;use word::link::Boundary;use std::collections::BTreeMap;
type Inputs=BTreeMap<String,u64>;mod engine_driver;
fn next(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn random(s:&mut u64)->[u64;4]{std::array::from_fn(|_|next(s))}
fn bytes(a:[u64;4])->Vec<u8>{a.into_iter().rev().flat_map(u64::to_be_bytes).collect()}
fn assign(m:&mut Inputs,p:&str,a:[u64;4]){for(i,v)in a.into_iter().enumerate(){m.insert(format!("{p}_{i}"),v);}}
fn evaluate(c:&Compiled,m:&Inputs)->Result<Execution>{c.evaluate(&c.source().inputs.iter().map(|v|*m.get(&v.name).unwrap_or_else(||panic!("{} missing {}",c.source().name,v.name))).collect::<Vec<_>>())}
fn price(w:u64)->u64{3*w+w*w/512}
fn less(a:[u64;4],b:[u64;4])->bool{for i in(0..4).rev(){if a[i]!=b[i]{return a[i]<b[i]}}false}
fn quote(a:&[u64])->Vec<u64>{let(gas,old)=(a[0],a[1]);if a[6..10].iter().all(|&v|v==0){return vec![gas,old,0]}let mask=(1<<26)-1;let required=((a[2]&mask)+(a[6]&mask)+31)/32;let extent=if old<required{required&((1<<21)-1)}else{old};let invalid=a[2]>mask||a[3..6].iter().any(|&v|v!=0)||a[6]>mask||a[7..10].iter().any(|&v|v!=0)||required>=1<<21;if invalid{return vec![0,extent,1]}let cost=if required>old{price(required)-price(old)}else{0};if gas<cost{vec![0,extent,1]}else{vec![gas-cost,extent,0]}}
#[derive(Clone)]struct Case{gas:u64,height:u64,old:u64,destination:[u64;4],source:[u64;4],length:[u64;4],next:u64,opcode:u64}
fn defined(op:u64)->bool{matches!(op,0..=11|0x10..=0x1e|0x20|0x30..=0x4a|0x50..=0x9f|0xa0..=0xa4|0xf0..=0xf5|0xfa|0xfd|0xff)}
fn main()->std::result::Result<(),Box<dyn std::error::Error>>{
 parallel::set_num_threads(4);parallel::init();let all=compile_library(&std::fs::read_to_string(".local/copy-program-sources.json")?,&BTreeMap::new())?;assert_eq!(all.len(),95);
 std::fs::write(".local/copy-opcode-layouts.json",serde_json::to_vec(&all.iter().map(Compiled::public_description).collect::<Vec<_>>())?)?;
 let mut frames=vec![vec![];all.len()];let mut global=engine_driver::Global::new();let(mut admitted,mut rejected,mut visits)=(0,0,0);let mut forged=None;
 for ci in 81..95{
  let c=&all[ci];let name=&c.source().name;let pooled=name.starts_with("opcode_family_");let opcode=if pooled||name.contains("MCOPY"){0x5e}else if name.contains("CODECOPY"){0x39}else if name.contains("CALLDATACOPY"){0x37}else{0x3e};
  let ram=opcode==0x5e;let strict=opcode==0x3e;let empty=name.ends_with("_empty");let pessimistic=name.ends_with("_pessimistic");let grows=name.ends_with("_grow");
  let base=Case{gas:100_000,height:4,old:if grows{0}else{8},destination:[if ram{13}else{29},0,0,0],source:[if ram{5}else{3},0,0,0],length:[if empty{0}else if strict{33}else if ram{95}else{75},0,0,0],next:if pessimistic{0x0c}else{0x5b},opcode};
  let mut cases=vec![base.clone()];
  if pooled{for op in[0x39,0x37]{let mut t=base.clone();t.opcode=op;cases.push(t)}}
  if pessimistic{
   for(gas,height)in[(2,4),(100_000,2),(100_000,1025),(3,4)]{let mut t=base.clone();t.gas=gas;t.height=height;t.next=0x5b;cases.push(t)}
   let mut t=base.clone();t.gas=3+3*((t.length[0]+31)/32)+1;t.old=0;t.next=0x5b;cases.push(t);
   let mut t=base.clone();t.destination=[1<<26,0,0,0];t.next=0x5b;cases.push(t);
   let mut t=base.clone();t.length=[0,1,0,0];t.next=0x5b;cases.push(t);
   let mut t=base.clone();t.length=[0;4];cases.push(t);
   let mut t=base.clone();t.next=0x5b;cases.push(t);
   let mut t=base.clone();t.source=[0,1,0,0];if strict{t.next=0x5b}cases.push(t);
   if strict{let mut t=base.clone();t.source=[65,0,0,0];t.length=[0;4];t.next=0x5b;cases.push(t)}
  }
  for case in cases{
   let run=1000+admitted+rejected;let frame=7000+run;let code=3000+run;let slice_owner=6000+run;let size=if strict{64}else{20};
   let low_count=case.length[0]&((1<<26)-1);let full_price=3+3*((low_count+31)/32);let base_active=case.gas>=3&&(3..=1024).contains(&case.height);let price_active=base_active&&case.gas>=full_price;
   let maximum=if ram&&less(case.destination,case.source){case.source}else{case.destination};let qargs=[vec![if price_active{case.gas-full_price}else{0},case.old],maximum.to_vec(),case.length.to_vec()].concat();let q=quote(&qargs);
   let strict_ok=!strict||(case.source[1..].iter().all(|&v|v==0)&&case.source[0]<=size&&low_count<=size-case.source[0]);let performed=price_active&&q[2]==0&&strict_ok;
   let expected_admitted=if pessimistic{!performed||!defined(case.next)}else{true};
   let hot=case.gas|(case.height<<32)|(case.old<<43);let mut m=Inputs::from_iter([("run",run),("frame",frame),("code",code),("clock",100),("pc",1),("hot",hot),("code_size",64),("destination_time",0),("source_time",0),("length_time",0),("code_time",0),("descriptor_time",0),("slice_owner",slice_owner),("slice_base",0),("slice_length",size),("slice_space",2),("source_opcode",case.opcode),("expanded_gas",q[0]),("quote_gas_next",q[0]),("quote_extent",q[1]),("quote_failed",q[2])].map(|(k,v)|(k.into(),v)));
   let code_word=[0,0,0,(case.opcode<<56)|(case.next<<48)];assign(&mut m,"code_word",code_word);assign(&mut m,"destination",case.destination);assign(&mut m,"source",case.source);assign(&mut m,"length",case.length);
   let e=evaluate(c,&m)?;assert_eq!(e.admitted,expected_admitted,"{name}, gas{}, height{}, q{q:?}, performed{performed}",case.gas,case.height);
   if !e.admitted{rejected+=1;continue}admitted+=1;
   let expected_hot=if pessimistic{((if performed{case.height-3}else{case.height})<<32)|((if performed{q[1]}else{case.old})<<43)}else if empty{(case.gas-3)|((case.height-3)<<32)|(case.old<<43)}else{q[0]|((case.height-3)<<32)|(q[1]<<43)};
   let saved=e.sends.iter().find(|t|t[0]==7).cloned();let cursor=e.sends.iter().find(|t|t[0]==17).cloned();
   if let Some(s)=&saved{assert_eq!(s[7],expected_hot,"{name} hot");assert_eq!(s[6],if pessimistic&&!performed{1}else{2});assert_eq!(s[3],if pessimistic{65536}else{case.next});let job=cursor.as_ref().unwrap();if pessimistic&&!performed{assert_eq!(&job[8..],&[0,0,0,0]);}}
   let mut seed=0x636c69656e745f63^run;let mut state=engine_driver::State::new();for i in 0..16{state.insert((0,frame,i),(0,random(&mut seed)));state.insert((2,slice_owner,i),(0,random(&mut seed)));state.insert((5,code,i),(0,random(&mut seed)));}state.insert((5,code,0),(0,code_word));
   for t in&e.receives{if t[0]==1{state.insert((t[1],t[2],t[3]),(t[4],t[5..9].try_into().unwrap()));}}
   let mut expected:Vec<_>=(0..16).flat_map(|i|bytes(state[&(0,frame,i)].1)).collect();
   if !empty&&(!pessimistic||performed)&&case.length[0]!=0{
    let physical_space=if ram{0}else if opcode==0x39{5}else{2};let physical_owner=if ram{frame}else if opcode==0x39{code}else{slice_owner};let source_bytes:Vec<_>=(0..16).flat_map(|i|bytes(state[&(physical_space,physical_owner,i)].1)).collect();
    let source_inside=case.source[1..].iter().all(|&v|v==0)&&(ram||case.source[0]<(if opcode==0x39{64}else{size}));let source_valid=if ram||strict{case.length[0]}else if source_inside{case.length[0].min((if opcode==0x39{64}else{size})-case.source[0])}else{0};
    for j in 0..case.length[0]as usize{expected[case.destination[0]as usize+j]=if j<source_valid as usize{source_bytes[case.source[0]as usize+j]}else{0};}
    let job=cursor.as_ref().unwrap();assert_eq!(job[4],physical_space);assert_eq!(job[5],physical_owner);assert_eq!(job[9],case.length[0]);assert_eq!(job[10],source_valid);
   }
   for call in&e.calls{let mut selected=0;for hi in 0..10{if all[hi].source().callable.as_ref().is_some_and(|v|v.name==call.callee){let h=all[hi].evaluate(&call.arguments)?;if h.admitted{assert_eq!(h.returns,call.results);frames[hi].push(h.frame);selected+=1}}}assert_eq!(selected,1,"{} helper {}",name,call.callee);}
   if forged.is_none()&&pessimistic&&ram&&performed{let mut wrong=m.clone();wrong.insert("quote_failed".into(),1);wrong.insert("quote_gas_next".into(),0);let altered=evaluate(c,&wrong)?;assert!(altered.admitted);forged=Some((ci,frames[ci].len(),altered.frame));}
   engine_driver::apply(&e,&mut state,&mut global);frames[ci].push(e.frame);let final_control=if let Some(saved)=saved{let(out,n)=engine_driver::drive(admitted as usize,&all,&mut state,&mut frames,&mut global,saved,cursor.unwrap())?;visits+=n;out}else{e.sends.iter().find(|t|t[0]==2).unwrap().clone()};
   assert_eq!(final_control[7],expected_hot);assert_eq!(final_control[6],if pessimistic&&!performed{1}else{2});assert_eq!(final_control[1],if pessimistic{65536}else{case.next});let result:Vec<_>=(0..16).flat_map(|i|bytes(state[&(0,frame,i)].1)).collect();assert_eq!(result,expected,"{name} connected byte result");
   // No internal channel remains at the public boundary for any unique run.
   for(t,count)in&global{if *count!=0&&t[0]!=1&&((t[0]==2&&t[2]==run)||(t[0]!=2&&t[1]==run)){assert!(t[0]==2,"unjoined client job {t:?}");}}
  }
 }
 assert!((81..95).all(|i|!frames[i].is_empty()));let mut boundary=Boundary::default();for(t,n)in global{for _ in 0..n.unsigned_abs(){if n<0{boundary.resources.sends.push(t.clone())}else{boundary.resources.receives.push(t.clone())}}}
 let counts=frames.iter().map(|v|v.len()as u32).collect::<Vec<_>>();let program=word::link::program(&all,&counts,&boundary)?;let proof=program.prove(&frames)?;assert!(program.verify(&proof));std::fs::write(".local/copy-opcode-connected.proof",&proof)?;
 let(ci,visit,altered)=forged.unwrap();let mut bad=frames.clone();bad[ci][visit]=altered;match program.prove(&bad){Ok(p)=>assert!(!program.verify(&p)),Err(_)=>()};
 let result=serde_json::json!({"copyOpcodeBodies":14,"admittedConnectedCases":admitted,"rejectedSuccessfulDefinedNextPessimisticCases":rejected,"engineBodyVisits":visits,"completeConnectedWhirProofsAccepted":1,"locallyValidForgedQuoteReceiptRejected":1,"proofBytes":proof.len(),"scope":"direct copy opcodes plus charging receipts and connected copy-engine jobs; per-case unique owners and initial/final byte-array reference; no full EVM transaction claim"});std::fs::write(".local/copy-opcode-validation.json",serde_json::to_vec_pretty(&result)?)?;println!("{result}");Ok(())
}
