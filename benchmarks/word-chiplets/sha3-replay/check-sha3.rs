extern crate rcs;
use rcs::{dsl::word::{self,link::{self,Boundary}},word_chiplets::protocol::WordProgram};
use serde_json::{Value,json};
use std::collections::{BTreeMap,BTreeSet};
type Values=BTreeMap<String,u64>;
fn set(values:&mut Values,prefix:&str,words:&[u64]){for(i,v)in words.iter().enumerate(){values.insert(format!("{prefix}_{i}"),*v);}}
fn words(bytes:&[u8])->Vec<u64>{(0..4).map(|i|u64::from_be_bytes(bytes[24-8*i..32-8*i].try_into().unwrap())).collect()}
fn cost(extent:u64)->u64{3*extent+extent*extent/512}
fn reject(program:&WordProgram,frames:&[Vec<Vec<u64>>])->bool{match program.prove(frames){Ok(proof)=>!program.verify(&proof),Err(_)=>true}}
struct Trace<'a>{all:&'a[word::Compiled],rows:BTreeMap<String,Vec<Vec<u64>>>,ledger:BTreeMap<Vec<u64>,i32>,call_visits:usize}
impl<'a> Trace<'a>{
 fn new(all:&'a[word::Compiled])->Self{Self{all,rows:BTreeMap::new(),ledger:BTreeMap::new(),call_visits:0}}
 fn source(&self,name:&str)->&word::Compiled{self.all.iter().find(|s|s.source().name==name).unwrap_or_else(||panic!("source absent: {name}"))}
 fn visit(&mut self,name:&str,values:&Values)->word::Execution{
  let source=self.source(name);
  let inputs=source.source().inputs.iter().map(|i|*values.get(&i.name).unwrap_or_else(||panic!("{name}: missing {}",i.name))).collect::<Vec<_>>();
  let execution=source.generate(&inputs).unwrap_or_else(|e|panic!("{name}: {e}"));
  assert!(execution.admitted);
  for m in &execution.receives{*self.ledger.entry(m.clone()).or_default()-=1;}
  for m in &execution.sends{*self.ledger.entry(m.clone()).or_default()+=1;}
  self.rows.entry(name.into()).or_default().push(execution.frame.clone());
  for call in &execution.calls{
   assert!(call.callee=="memory_expand"||call.callee=="memory_quote");
   let a=&call.arguments;assert_eq!(a.len(),10);
   let count_zero=a[6..10].iter().all(|v|*v==0);
   let geometry=a[2]>=1<<26||a[6]>=1<<26||a[3..6].iter().chain(&a[7..10]).any(|v|*v!=0)||((a[2]&((1<<26)-1))+(a[6]&((1<<26)-1))+31)/32>=1<<21;
   let extent=(a[2].wrapping_add(a[6]).wrapping_add(31))/32;
   let mode=if count_zero{"empty"}else if geometry{"geometry"}else if extent<=a[1]{"within"}else if cost(extent)-cost(a[1])>a[0]{"unfunded"}else{"grow"};
   let helper=if call.callee=="memory_quote"{format!("memory_quote_{mode}")}else{format!("memory_{mode}")};
   let mut input=Values::from([("gas".into(),a[0]),("old_extent".into(),a[1])]);set(&mut input,"offset",&a[2..6]);set(&mut input,"count",&a[6..10]);
   let result=self.visit(&helper,&input);assert_eq!(result.returns,call.results);self.call_visits+=1;
  }
  execution
 }
 fn finish(&self)->(Vec<word::Compiled>,Vec<Vec<Vec<u64>>>,Vec<u32>){
  let sources=self.rows.keys().map(|name|self.source(name).clone()).collect();
  let frames=self.rows.values().cloned().collect::<Vec<_>>();let counts=frames.iter().map(|f|f.len()as u32).collect();(sources,frames,counts)
 }
}
fn base(control:&[u64])->Values{assert_eq!(control[0],2);Values::from([("run".into(),control[2]),("frame".into(),control[4]),("code".into(),control[5]),("clock".into(),control[3]),("pc".into(),control[6]),("hot".into(),control[7]),("code_size".into(),control[8])])}
fn memory(space:u64,owner:u64,index:u64,time:u64,payload:&[u64])->Vec<u64>{[vec![1,space,owner,index,time],payload.to_vec()].concat()}
fn control(dispatch:u64,run:u64,clock:u64,frame:u64,code:u64,pc:u64,hot:u64)->Vec<u64>{vec![2,dispatch,run,clock,frame,code,pc,hot,3]}
fn hash_values(message:&[u64])->Values{Values::from([("run".into(),message[1]),("hash_ticket".into(),message[2]),("clock".into(),message[3]),("source_space".into(),message[4]),("source_owner".into(),message[5]),("source_address".into(),message[6]),("remaining".into(),message[7])])}
struct CaseReport{boundary:Boundary,digest:Vec<u64>,permutations:usize,inactive_cells:usize}
fn build_case(trace:&mut Trace<'_>,case:&Value,index:usize)->CaseReport{
 let mode=case["mode"].as_str().unwrap();let run=index as u64+1;let frame=100+10*index as u64;let code=frame+1;let start=10;
 let address=case["address"].as_u64().unwrap();let length=case["length"].as_u64().unwrap();let extent=case["extent"].as_u64().unwrap();let gas=case["gas"].as_u64().unwrap();
 let digest=case["digest"].as_array().unwrap().iter().map(|v|v.as_u64().unwrap()).collect::<Vec<_>>();
 let length_words=case.get("raw_length").map(|v|v.as_array().unwrap().iter().map(|w|w.as_u64().unwrap()).collect::<Vec<_>>()).unwrap_or_else(||vec![length,0,0,0]);
 let bytes=case["bytes"].as_array().unwrap().iter().map(|v|v.as_u64().unwrap()as u8).collect::<Vec<_>>();
 let rare_completed=mode.starts_with("pessimistic_completed");let source_fault=mode=="pessimistic_source_fault";
 let failure=case["failure"].as_str().unwrap_or("stack");
 let reads_length=!source_fault||!matches!(failure,"stack"|"base_gas");let reads_offset=length>0&&(!source_fault||matches!(failure,"memory"|"geometry"));
 let height=if source_fault&&failure=="stack"{1}else{2};let old_extent=if mode.ends_with("grow"){0}else{extent};let hot=gas|(height<<32)|(old_extent<<43);
 let mut code_bytes=[0u8;32];code_bytes[..3].copy_from_slice(&[0x20,if rare_completed{0x0c}else{0x15},0]);let code_words=words(&code_bytes);
 let initial_control=control(0x20,run,start,frame,code,1,hot);
 let mut input=base(&initial_control);set(&mut input,"code_word",&code_words);
 input.extend([("length_time".into(),0),("offset_time".into(),0),("code_time".into(),0)]);
 let price=30+6*((length+31)/32);let after_price=gas.saturating_sub(price);let expansion=if extent>old_extent{cost(extent)-cost(old_extent)}else{0};let remaining_gas=after_price-expansion;
 let name=if mode.starts_with("pessimistic"){
  set(&mut input,"raw_length",&length_words);set(&mut input,"raw_offset",&[address,0,0,0]);
  input.extend([("memory_gas".into(),if source_fault{0}else{remaining_gas}),("memory_extent".into(),if source_fault{case["quoted_extent"].as_u64().unwrap_or(old_extent)}else{extent}),("memory_failed".into(),u64::from(source_fault&&matches!(failure,"memory"|"geometry")))]);
  if !reads_offset{input.insert("offset_time".into(),u64::MAX);set(&mut input,"raw_offset",&[u64::MAX;4]);}
  if source_fault{if !reads_length{input.insert("length_time".into(),u64::MAX);set(&mut input,"raw_length",&[u64::MAX;4]);}if !reads_offset{input.insert("offset_time".into(),u64::MAX);set(&mut input,"raw_offset",&[u64::MAX;4]);}input.insert("code_time".into(),u64::MAX);set(&mut input,"code_word",&[u64::MAX;4]);}
  "opcode_SHA3_0x20_pessimistic".to_string()
 }else{input.extend([("offset".into(),address),("length".into(),length),("memory_gas".into(),remaining_gas)]);format!("opcode_SHA3_0x20_{mode}")};
 let entry=trace.visit(&name,&input);
 let mut sends=vec![initial_control];let mut receives=vec![];
 if reads_length{sends.push(memory(3,frame,0,0,&length_words));if source_fault{receives.push(memory(3,frame,0,start,&length_words));}}if !source_fault{sends.push(memory(5,code,0,0,&code_words));}if reads_offset{sends.push(memory(3,frame,1,0,&[address,0,0,0]));receives.push(memory(3,frame,1,start,&[address,0,0,0]));}
 let mut ram_times=BTreeMap::<u64,u64>::new();let mut permutations=0;let mut inactive_cells=0;
 let final_control=if mode=="empty"{entry.sends.iter().find(|m|m[0]==2).unwrap().clone()}else{
  let request=entry.sends.iter().find(|m|m[0]==32).unwrap();let pending=entry.sends.iter().find(|m|m[0]==117).unwrap();
  let begin=trace.visit(if request[7]==0{"keccak_be_begin_empty"}else{"keccak_be_begin_nonempty"},&hash_values(request));
  let mut message=begin.sends[0].clone();
  while message[0]==118{
   let remaining=message[7];let current_address=message[6];let q=(current_address%32)/8;
   let source=if remaining>=136{format!("keccak_be_full_word_alignment_{q}")}else if remaining==0{"keccak_be_tail_zero_data".into()}else{format!("keccak_be_tail_{}_word_alignment_{q}",if remaining<=32{"one_to_32"}else if remaining<=64{"33_to_64"}else{"65_to_135"})};
   let mut values=hash_values(&message);set(&mut values,"sponge_lane",&message[8..33]);
   let count=trace.source(&source).source().inputs.iter().filter(|i|i.name.starts_with("source_cell_")&&i.name.ends_with("_time")).count();
   let required_end=current_address+remaining.min(136);
   for cell in 0..count{
    let key=current_address/32+cell as u64;let active=32*key<required_end;
    let(payload,time)=if active{assert!(key<extent);(words(&bytes[key as usize*32..key as usize*32+32]),ram_times.get(&key).copied().unwrap_or(0))}else{inactive_cells+=1;(vec![u64::MAX;4],u64::MAX)};
    set(&mut values,&format!("source_cell_{cell}"),&payload);values.insert(format!("source_cell_{cell}_time"),time);
   }
   let next=trace.visit(&source,&values);permutations+=1;
   for record in &next.sends{if record[0]==1{assert_eq!(record[1],0);assert_eq!(record[2],frame);let key=record[3];assert!(key<extent);assert_eq!(record[5..],words(&bytes[key as usize*32..key as usize*32+32]));ram_times.insert(key,record[4]);}}
   message=next.sends[0].clone();
  }
  assert_eq!(message[0],34);assert_eq!(message[4..8],digest);assert_eq!(permutations,if source_fault||length==0{0}else{(length/136+1)as usize});
  let mut values=Values::from([("run".into(),run),("hash_ticket".into(),start),("dispatch".into(),pending[3]),("frame".into(),frame),("code".into(),code),("pc".into(),pending[6]),("hot".into(),pending[7]),("code_size".into(),3),("performed".into(),pending[9]),("completion_clock".into(),message[3])]);set(&mut values,"digest",&digest);
  trace.visit("helper_SHA3_0x20_resume",&values).sends[0].clone()
 };
 for(key,time)in ram_times{let payload=words(&bytes[key as usize*32..key as usize*32+32]);sends.push(memory(0,frame,key,0,&payload));receives.push(memory(0,frame,key,time,&payload));}
 if source_fault||rare_completed{
  assert_eq!(final_control[1],65536);let stop=trace.visit("shared_fault",&base(&final_control));receives.push(stop.sends[0].clone());
  if rare_completed{receives.push(memory(3,frame,0,final_control[3]-1,&digest));receives.push(memory(5,code,0,start,&code_words));}
 }else{
  assert_eq!(final_control[1],0x15);assert_eq!(final_control[7],remaining_gas|(1<<32)|(extent<<43));
  let result_time=if mode=="empty"{start}else{final_control[3]-1};
  let mut values=base(&final_control);set(&mut values,"stack_top",&digest);set(&mut values,"code_word",&code_words);values.insert("top_time".into(),result_time);values.insert("code_time".into(),start);
  let comparison=trace.visit("opcode_ISZERO_0x15_variant_1",&values);let next=&comparison.sends[0];assert_eq!(next[1],0);
  let stop=trace.visit("opcode_STOP_0x00_variant_1",&base(next));assert_eq!(stop.sends[0][5],remaining_gas-3);
  receives.push(memory(3,frame,0,final_control[3],&[0;4]));receives.push(memory(5,code,0,final_control[3],&code_words));receives.push(stop.sends[0].clone());
 }
 let boundary:Boundary=serde_json::from_value(json!({"resources":{"sends":sends,"receives":receives},"calls":[]})).unwrap();
 CaseReport{boundary,digest,permutations,inactive_cells}
}
fn inputs_from_frame(source:&word::Compiled,frame:&[u64])->Vec<u64>{source.source().inputs.iter().map(|i|frame[source.layout().iter().find(|w|w.name.as_deref()==Some(&i.name)).unwrap().column as usize]).collect()}
fn frame_change(source:&word::Compiled,frame:&[u64],name:&str,value:u64)->Vec<u64>{let mut input=inputs_from_frame(source,frame);let position=source.source().inputs.iter().position(|i|i.name==name).unwrap();input[position]=value;source.generate(&input).unwrap().frame}
fn check_ledger(trace:&Trace<'_>,boundary:&Boundary){
 let mut expected=BTreeMap::<Vec<u64>,i32>::new();for m in &boundary.resources.sends{*expected.entry(m.clone()).or_default()-=1;}for m in &boundary.resources.receives{*expected.entry(m.clone()).or_default()+=1;}expected.retain(|_,n|*n!=0);
 let mut actual=trace.ledger.clone();actual.retain(|_,n|*n!=0);
 if expected!=actual{let keys=expected.keys().chain(actual.keys()).cloned().collect::<BTreeSet<_>>();let differences=keys.into_iter().filter_map(|m|{let a=actual.get(&m).copied().unwrap_or(0);let e=expected.get(&m).copied().unwrap_or(0);if a==e{None}else{Some((m,a,e))}}).collect::<Vec<_>>();panic!("unmatched owned messages: {differences:?}");}
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 parallel::set_num_threads(4);parallel::init();
 let arguments=std::env::args().skip(1).collect::<Vec<_>>();assert!(arguments.len()==3||arguments.len()==4,"source-json fixture-json report-json [--generate-only]");
 let sources=word::compile_library(&std::fs::read_to_string(&arguments[0])?,&BTreeMap::new())?;
 let cases:Vec<Value>=serde_json::from_str(&std::fs::read_to_string(&arguments[1])?)?;
 let mut trace=Trace::new(&sources);let mut boundary:Boundary=serde_json::from_value(json!({"resources":{"sends":[],"receives":[]},"calls":[]}))?;let mut reports=vec![];
 for(index,case)in cases.iter().enumerate(){let built=build_case(&mut trace,case,index);boundary.resources.sends.extend(built.boundary.resources.sends);boundary.resources.receives.extend(built.boundary.resources.receives);reports.push(json!({"mode":case["mode"],"failure":case.get("failure"),"address":case["address"],"length":case["length"],"digest":built.digest,"permutations":built.permutations,"inactive_MAX_cells":built.inactive_cells}));}
 check_ledger(&trace,&boundary);
 let(compiled,frames,counts)=trace.finish();let program=link::program(&compiled,&counts,&boundary)?;
 if arguments.len()==4{println!("All {} connected native cases and exact owned-message ledgers pass; {} bodies, {} real helper visits",cases.len(),compiled.len(),trace.call_visits);return Ok(());}
 let proof=program.prove(&frames)?;assert!(program.verify(&proof));
 let mut controls=0;let mut guards=0;
 // Every negative uses an actual complete proof attempt; none is only a host predicate.
 let mut small=Trace::new(&sources);let small_case=build_case(&mut small,&cases[1],1000);check_ledger(&small,&small_case.boundary);let(compiled,frames,counts)=small.finish();let baseline=link::program(&compiled,&counts,&small_case.boundary)?;
 for name in ["keccak_be_begin_nonempty","helper_SHA3_0x20_resume"]{
  let index=compiled.iter().position(|s|s.source().name==name).unwrap();let mut bad=frames.clone();bad[index].clear();let mut n=counts.clone();n[index]=0;assert!(reject(&link::program(&compiled,&n,&small_case.boundary)?,&bad));controls+=1;
 }
 let sponge=compiled.iter().position(|s|s.source().name.starts_with("keccak_be_tail_one_to_32")).unwrap();let source=&compiled[sponge];
 for name in ["sponge_lane_0","source_cell_0_0"]{let mut bad=frames.clone();let column=source.layout().iter().find(|w|w.name.as_deref()==Some(name)).unwrap().column as usize;bad[sponge][0]=frame_change(source,&bad[sponge][0],name,bad[sponge][0][column]^1);assert!(reject(&baseline,&bad));controls+=1;}
 for column in [source.layout().iter().find(|w|w.name.as_deref()==Some("permuted_lane_0")).unwrap().column as usize,source.layout().iter().find(|w|w.name.is_none()&&matches!(w.auxiliary_kind.as_ref(),Some(word::AuxiliaryKind::KeccakMidpointBE{..}))).unwrap().column as usize]{let mut bad=frames.clone();bad[sponge][0][column]^=1;assert!(reject(&baseline,&bad));controls+=1;}
 let mut changed=small_case.boundary.clone();changed.resources.sends.iter_mut().find(|m|m.starts_with(&[1,0])).unwrap()[5]^=1;assert!(reject(&link::program(&compiled,&counts,&changed)?,&frames));controls+=1;
 let mut changed=small_case.boundary.clone();changed.resources.receives.iter_mut().find(|m|m[0]==16).unwrap()[5]^=1;assert!(reject(&link::program(&compiled,&counts,&changed)?,&frames));controls+=1;
 // Exact-rate messages must keep the additional zero-data padding permutation.
 let mut exact=Trace::new(&sources);let exact_case=build_case(&mut exact,&cases[15],1001);let(c,f,n)=exact.finish();let i=c.iter().position(|s|s.source().name=="keccak_be_tail_zero_data").unwrap();let mut bad=f.clone();bad[i].clear();let mut counts=n.clone();counts[i]=0;assert!(reject(&link::program(&c,&counts,&exact_case.boundary)?,&bad));controls+=1;
 // A locally valid helper with a different actual gas argument cannot satisfy the caller's receipt.
 let grow_case=cases.iter().find(|v|v["mode"]=="grow").unwrap();let mut grow=Trace::new(&sources);let built=build_case(&mut grow,grow_case,1002);let(c,f,n)=grow.finish();let i=c.iter().position(|s|s.source().name=="memory_grow").unwrap();let gas_column=c[i].layout().iter().find(|w|w.name.as_deref()==Some("gas")).unwrap().column as usize;let mut bad=f.clone();bad[i][0]=frame_change(&c[i],&bad[i][0],"gas",bad[i][0][gas_column]+1);assert!(reject(&link::program(&c,&n,&built.boundary)?,&bad));controls+=1;
 // Complete checked bucket/namespace/address admission, rather than trusted advice labels.
 for(source_name,field,value)in [("keccak_be_begin_nonempty","source_space",1),("keccak_be_begin_nonempty","source_space",3),("keccak_be_begin_nonempty","source_space",u64::MAX),("keccak_be_begin_nonempty","source_address",u64::MAX)]{
  let source=small.source(source_name);let frame=&small.rows[source_name][0];let mut input=inputs_from_frame(source,frame);let i=source.source().inputs.iter().position(|x|x.name==field).unwrap();input[i]=value;assert!(source.generate(&input).is_err());guards+=1;
 }
 let geometry=sources.iter().filter(|s|s.source().name.starts_with("keccak_be_")||s.source().name.contains("SHA3_0x20")).map(|s|json!({"name":s.source().name,"primary_words":s.witness_words(),"arithmetic_images":s.images().unwrap().matrix.rows.len()})).collect::<Vec<_>>();
 let report=json!({"scope":"Actual SHA3 control/stack/code/RAM -> request32 -> begin -> BE cursor118 -> permutation -> completion34 -> reserved result -> ISZERO -> STOP, with real memory-expand/quote receipts. Initial/final resources and control authority are explicit boundaries; no signed-transaction, state-root or bytecode-authentication claim.","complete_valid_proofs":1,"connected_cases":reports,"source_bodies_visited":trace.rows.len(),"real_helper_visits":trace.call_visits,"proof_bytes":proof.len(),"fresh_false_proofs_rejected":controls,"native_guards_rejected":guards,"geometry":geometry});
 std::fs::write(&arguments[2],serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())
}
