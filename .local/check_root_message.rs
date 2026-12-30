pub use rcs::word_chiplets;
pub use rcs::{Error, ErrorPath, ErrorType, K, Result};
#[path = "/home/codex/work/lean-agents/word-arithmetic-migration/.local/kv_word_current.rs"]
mod word;
use std::collections::BTreeMap;
use word::link::{self, Boundary};
use word::*;
type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Inputs = BTreeMap<String,u64>;
type Word = [u64;4];
const SCOPE:u64=(1<<31)-1;
const ROOT:u64=500;
#[derive(Clone,Copy)]
enum HaltKind {Stop,Return,Revert,Fault}
#[derive(Clone,Copy)]
struct Case {name:&'static str,kind:HaltKind,mark:u64,top:u64,nonempty:bool,refund:u64}
impl Case {
 fn success(self)->bool {matches!(self.kind,HaltKind::Stop|HaltKind::Return)}
 fn status(self)->u64 {match self.kind {HaltKind::Revert=>1,HaltKind::Fault=>2,_=>0}}
 fn gas(self)->u64 {if matches!(self.kind,HaltKind::Fault){0}else{1234}}
 fn halt_clock(self)->u64 {if matches!(self.kind,HaltKind::Return|HaltKind::Revert){11}else{10}}
 fn undo_count(self)->u64 {if self.success(){0}else{self.top-self.mark}}
 fn final_clock(self)->u64 {self.halt_clock()+if self.success(){1}else{self.undo_count()}}
 fn view(self)->[u64;3] {if self.nonempty {[ROOT,31,65]}else{[0;3]}}
}
fn limbs(m:&mut Inputs,prefix:&str,value:Word){for (i,v) in value.into_iter().enumerate(){m.insert(format!("{prefix}_{i}"),v);}}
fn base(case:Case)->Inputs {
 let mut m=Inputs::from_iter([
 ("run",3),("transaction_scope",SCOPE),("root_frame",ROOT),("transaction_start_clock",1),("transaction_final_clock",100),("block_final_clock",200),
 ("frame",ROOT),("code",800),("clock",10),("pc",0),("hot",1234|(2<<32)|(4<<43)),("code_size",1),
 ("rollback_mark",case.mark),("mark",case.mark),("halt_clock",case.halt_clock()),("previous_frontier",9),("trail_top",case.top),
 ("remaining_gas",case.gas()),("return_owner",case.view()[0]),("return_offset",case.view()[1]),("return_length",case.view()[2]),
 ("raw_refund",case.refund),("refund_time",2),("status",case.status()),("rollback_clock",case.final_clock()),("rollback_frame",ROOT),
 ("length_time",1),("offset_time",1),("source_opcode",if matches!(case.kind,HaltKind::Return){0xf3}else{0xfd}),
 ].map(|(k,v)|(k.into(),v)));
 limbs(&mut m,"stack_offset",[31,0,0,0]);limbs(&mut m,"stack_length",[65,0,0,0]);m
}
fn find(all:&[Compiled],name:&str)->usize {all.iter().position(|c|c.source().name==name).unwrap()}
fn evaluate(c:&Compiled,m:&Inputs)->Result<Execution>{c.evaluate(&c.source().inputs.iter().map(|w|*m.get(&w.name).unwrap_or_else(||panic!("{} missing {}",c.source().name,w.name))).collect::<Vec<_>>())}
#[derive(Clone)]
struct Visit {component:usize,inputs:Inputs,execution:Execution}
fn append(all:&[Compiled],visits:&mut Vec<Visit>,name:&str,m:Inputs)->Outcome<()> {let component=find(all,name);let execution=evaluate(&all[component],&m)?;assert!(execution.admitted,"{} {:?}",name,m);visits.push(Visit {component,inputs:m,execution});Ok(())}
fn frames(all:&[Compiled],visits:&[Visit])->Vec<Vec<Vec<u64>>>{let mut f=vec![vec![];all.len()];for v in visits {f[v.component].push(v.execution.frame.clone());}f}
fn lease(case:Case)->Vec<u64>{vec![114,3,SCOPE,ROOT,1,100,200,case.mark]}
fn expected_outcome(case:Case)->Vec<u64>{let mut t=vec![116,3,SCOPE,ROOT,1,100,200,case.final_clock(),case.status(),case.gas()];t.extend(case.view());t.extend([if case.success(){case.refund}else{0},if case.success(){case.top}else{case.mark}]);t}
fn fixture(all:&[Compiled],case:Case)->Outcome<(Vec<Visit>,Boundary)>{
 let mut v=vec![];let m=base(case);
 append(all,&mut v,match case.kind {HaltKind::Stop=>"opcode_STOP_0x00_variant_1",HaltKind::Fault=>"shared_fault",HaltKind::Return|HaltKind::Revert=>if case.nonempty {"opcode_family_RETURN_0xF3__REVERT_0xFD_within"}else{"opcode_family_RETURN_0xF3__REVERT_0xFD_empty"}},m.clone())?;
 if case.success(){append(all,&mut v,"root_message_success",m)?;}else{
  append(all,&mut v,"root_message_failure_begin",m.clone())?;
  for step in 0..case.undo_count(){
   assert!(case.undo_count()<=2);let mut r=m.clone();r.insert("clock".into(),case.halt_clock()+step);r.insert("trail_top".into(),case.top-step);
   limbs(&mut r,"journal_header",[5,6,(u32::MAX as u64)^(12<<32),SCOPE]);limbs(&mut r,"journal_key",[u64::MAX;4]);
   limbs(&mut r,"previous_value",[9-2*step,0,0,0]);limbs(&mut r,"current_value",[11-2*step,0,0,0]);
   r.insert("journal_time".into(),7-2*step);r.insert("current_time".into(),if step==0 {9}else{case.halt_clock()+step-1});
   append(all,&mut v,"revert_word",r)?;
  }
  let mut done=m.clone();done.insert("clock".into(),case.final_clock());done.insert("trail_top".into(),case.mark);
  append(all,&mut v,"revert_done",done)?;append(all,&mut v,"root_message_after_rollback",m)?;
 }
 let mut net=BTreeMap::<Vec<u64>,i64>::new();for x in &v{for t in &x.execution.receives{*net.entry(t.clone()).or_default()-=1;}for t in &x.execution.sends{*net.entry(t.clone()).or_default()+=1;}}
 let mut b=Boundary::default();
 for (t,n) in &net{
  if *n==0||matches!(t[0],114|116|21){continue;}
  assert!(matches!(t[0],1|2),"Private root/rollback endpoint leaked: {t:?} {n}");
  for _ in 0..n.unsigned_abs(){if *n<0{b.resources.sends.push(t.clone());}else{b.resources.receives.push(t.clone());}}
 }
 b.resources.sends.push(lease(case));b.resources.sends.push(vec![21,3,9,case.top]);b.resources.receives.push(expected_outcome(case));
 for t in &b.resources.sends{*net.entry(t.clone()).or_default()+=1;}for t in &b.resources.receives{*net.entry(t.clone()).or_default()-=1;}
 assert!(net.values().all(|n|*n==0),"Boundary differs from exact expected outcome: {net:?}");
 Ok((v,b))
}
fn prove(all:&[Compiled],v:&[Visit],b:&Boundary)->Outcome<Vec<u8>> {let f=frames(all,v);let p=link::program(all,&f.iter().map(|v|v.len() as u32).collect::<Vec<_>>(),b)?;let q=p.prove(&f)?;assert!(p.verify(&q));Ok(q)}
fn reject(all:&[Compiled],v:&[Visit],b:&Boundary)->Outcome<bool>{let f=frames(all,v);let p=link::program(all,&f.iter().map(|v|v.len() as u32).collect::<Vec<_>>(),b)?;if let Ok(q)=p.prove(&f){assert!(!p.verify(&q));Ok(true)}else{Ok(false)}}
fn alter(all:&[Compiled],v:&[Visit],name:&str,changes:&[(&str,u64)])->Outcome<Vec<Visit>> {let mut out=v.to_vec();let x=out.iter_mut().find(|x|all[x.component].source().name==name).unwrap();for &(k,value) in changes{x.inputs.insert(k.into(),value);}x.execution=evaluate(&all[x.component],&x.inputs)?;assert!(x.execution.admitted,"forgery must be locally valid");Ok(out)}
fn main()->Outcome<()>{
 parallel::set_num_threads(4);parallel::init();
 let source:Vec<Source>=serde_json::from_str(&std::fs::read_to_string(".local/root-message-program-sources.json")?)?;assert_eq!(source.len(),9);
 let all=compile_library(&serde_json::to_string(&source)?,&BTreeMap::new())?;
 let layouts=all.iter().take(3).map(|c|serde_json::json!({"name":c.source().name,"primary_words":c.layout().len(),"arithmetic_image_words":c.chiplets().iter().map(|x|x.ports.len()).sum::<usize>(),"source_inputs":c.source().inputs.len(),"receives":c.source().receives.len(),"sends":c.source().sends.len()})).collect::<Vec<_>>();
 std::fs::write(".local/root-message-layouts.json",serde_json::to_string_pretty(&layouts)?)?;
 for s in source.iter().take(3){assert!(!s.sends.iter().any(|t|t[0].constant==21));assert!(!s.sends.iter().any(|t|t[0].constant==114));assert!(s.calls.is_empty());}
 let cases=[
 Case{name:"stop_committed_prefix_signed_refund",kind:HaltKind::Stop,mark:2,top:5,nonempty:false,refund:u64::MAX-7},
 Case{name:"return_nonempty_view",kind:HaltKind::Return,mark:3,top:3,nonempty:true,refund:19},
 Case{name:"revert_nonzero_mark_two_entries",kind:HaltKind::Revert,mark:2,top:4,nonempty:true,refund:777},
 Case{name:"revert_zero_entries_nonzero_mark",kind:HaltKind::Revert,mark:5,top:5,nonempty:false,refund:777},
 Case{name:"fault_zero_entries_nonzero_mark",kind:HaltKind::Fault,mark:5,top:5,nonempty:false,refund:777},
 ];
 let mut accepted=vec![];let mut retained=vec![];
 for case in cases{let (v,b)=fixture(&all,case)?;let q=prove(&all,&v,&b)?;std::fs::write(format!(".local/root-message-{}.proof",case.name),&q)?;accepted.push(serde_json::json!({"name":case.name,"proof_bytes":q.len(),"leased_mark":case.mark,"incoming_top":case.top,"outcome_top":if case.success(){case.top}else{case.mark},"outcome_clock":case.final_clock(),"raw_refund":if case.success(){case.refund}else{0},"actual_rollback_visits":case.undo_count()}));retained.push((v,b));}
 let (success,sb)=&retained[0];let (failure,fb)=&retained[2];let (fault,faultb)=&retained[4];let mut negative=0;let mut generated=0;
 let mut missing=sb.clone();missing.resources.sends.retain(|t|t[0]!=114);generated+=usize::from(reject(&all,success,&missing)?);negative+=1;
 let mut wrong_scope=sb.clone();wrong_scope.resources.sends.iter_mut().find(|t|t[0]==114).unwrap()[2]-=1;generated+=usize::from(reject(&all,success,&wrong_scope)?);negative+=1;
 let mut wrong_root=sb.clone();wrong_root.resources.sends.iter_mut().find(|t|t[0]==114).unwrap()[3]+=1;generated+=usize::from(reject(&all,success,&wrong_root)?);negative+=1;
 let mut duplicate=success.clone();duplicate.push(success.iter().find(|x|all[x.component].source().name=="root_message_success").unwrap().clone());generated+=usize::from(reject(&all,&duplicate,sb)?);negative+=1;
 let forged_refund=alter(&all,success,"root_message_success",&[("raw_refund",99)])?;generated+=usize::from(reject(&all,&forged_refund,sb)?);negative+=1;
 let wrong_mark=alter(&all,failure,"root_message_after_rollback",&[("rollback_mark",0)])?;generated+=usize::from(reject(&all,&wrong_mark,fb)?);negative+=1;
 let wrong_clock=alter(&all,failure,"root_message_after_rollback",&[("rollback_clock",14)])?;generated+=usize::from(reject(&all,&wrong_clock,fb)?);negative+=1;
 let missing_done=failure.iter().filter(|x|all[x.component].source().name!="revert_done").cloned().collect::<Vec<_>>();generated+=usize::from(reject(&all,&missing_done,fb)?);negative+=1;
 let wrong_status=alter(&all,fault,"root_message_after_rollback",&[("status",1)])?;generated+=usize::from(reject(&all,&wrong_status,faultb)?);negative+=1;
 let wrong_frontier=alter(&all,success,"root_message_success",&[("previous_frontier",8)])?;generated+=usize::from(reject(&all,&wrong_frontier,sb)?);negative+=1;
 let failure_to_zero=alter(&all,failure,"root_message_failure_begin",&[("rollback_mark",0)])?;generated+=usize::from(reject(&all,&failure_to_zero,fb)?);negative+=1;
 let mut native=0;
 for (index,name,changes) in [
 (0,"root_message_success",vec![("transaction_scope",1<<31)]),
 (0,"root_message_success",vec![("transaction_start_clock",0)]),
 (0,"root_message_success",vec![("transaction_start_clock",11)]),
 (0,"root_message_success",vec![("transaction_final_clock",10)]),
 (0,"root_message_success",vec![("block_final_clock",99)]),
 (0,"root_message_success",vec![("previous_frontier",11)]),
 (0,"root_message_success",vec![("rollback_mark",6)]),
 (0,"root_message_success",vec![("refund_time",10)]),
 (0,"root_message_success",vec![("halt_clock",u64::MAX),("transaction_final_clock",u64::MAX),("block_final_clock",u64::MAX)]),
 (2,"root_message_failure_begin",vec![("status",0)]),
 (2,"root_message_failure_begin",vec![("status",3)]),
 (2,"root_message_failure_begin",vec![("transaction_final_clock",10)]),
 (2,"root_message_after_rollback",vec![("rollback_clock",101)]),
 (2,"root_message_after_rollback",vec![("rollback_clock",0)]),
 ] {let x=retained[index].0.iter().find(|x|all[x.component].source().name==name).unwrap();let mut m=x.inputs.clone();for (k,val) in changes{m.insert(k.into(),val);}assert!(!evaluate(&all[x.component],&m)?.admitted,"{name} {m:?}");native+=1;}
 let summary=serde_json::json!({"production_root_sources":3,"fixture_sources":9,"full_conditional_whir_proofs_accepted":accepted,"fresh_false_proofs_generated_and_rejected":generated,"negative_controls":negative,"native_guard_rejections":native,"lease_channel":114,"pending_channel":115,"outcome_channel":116,"lease_words":8,"pending_words":13,"outcome_words":15,"scope":"Actual STOP/RETURN/REVERT/shared fault, root-message join and actual rollback. Conditional on one owned root lease, incoming head and explicit prior resource snapshots; output is a suspended root-message outcome. No lease issuer, prepayment, irreversible accounting, cleanup, CREATE, signature/state-root authentication or block-wide journal closure claimed."});
 std::fs::write(".local/root-message-validation.json",serde_json::to_string_pretty(&summary)?)?;println!("{}",serde_json::to_string_pretty(&summary)?);Ok(())
}
