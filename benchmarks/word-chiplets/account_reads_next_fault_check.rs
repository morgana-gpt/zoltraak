use rcs::dsl::word::{self, accounts, kv::Owner160, link::{self,Boundary}, Compiled,Execution,Source};
use std::collections::BTreeMap;
type Outcome<T> = Result<T,Box<dyn std::error::Error>>;
type Inputs = BTreeMap<String,u64>;
type Word = [u64;4];
const RUN:u64=77;
const FIRST_SCOPE:u64=(1<<31)-2;
const SECOND_SCOPE:u64=(1<<31)-1;
const FINAL_CLOCK:u64=200;
const ABSENT:usize=0;
const EMPTY:usize=1;
const FUNDED:usize=2;
const CODE:usize=3;
const NONCE:usize=4;
const MAX_BALANCE:usize=5;
const CURRENT:usize=6;

fn put(inputs:&mut Inputs,name:&str,value:u64){inputs.insert(name.into(),value);}
fn limbs(inputs:&mut Inputs,prefix:&str,value:Word){for(index,limb)in value.into_iter().enumerate(){put(inputs,&format!("{prefix}_{index}"),limb);}}
fn owner(index:usize)->Owner160{let words=match index{ABSENT=>[0,0,0],EMPTY=>[258,0,0],FUNDED=>[9,9,0],CODE=>[64,0,0],NONCE=>[u64::MAX,u64::MAX,u32::MAX as u64],MAX_BALANCE=>[71,72,73],CURRENT=>[7777,8888,999],_=>unreachable!()};Owner160{low:words[0],middle:words[1],high:words[2]}}
fn account(index:usize)->accounts::RawAccountState {
 let exists=index!=ABSENT;let code_size=match index{CODE=>64,CURRENT=>24576,_=>0};
 let balance=match index{FUNDED=>[9,9,0,0],MAX_BALANCE=>[u64::MAX;4],CURRENT=>[0x1111,0x2222,0x3333,0x4444],_=>[0;4]};
 accounts::RawAccountState{
  account:accounts::RealAccountFields{balance,nonce:u64::from(index==NONCE),exists,code_hash:if !exists{[0;4]}else if code_size==0{accounts::EMPTY_CODE_HASH}else{[index as u64,2,3,u64::MAX]}},
  vm:accounts::VmBindings{code_owner:match index{CODE=>1000,CURRENT=>2000,_=>0},full_code_size:code_size,persistent_epoch:u64::MAX-index as u64}
 }
}
fn prefix(kind:u64,account:Owner160,scope:u64,key:u64)->Vec<u64>{let mut prefix=vec![1,kind];prefix.extend(account.limbs());prefix.extend([scope,key,0,0,0]);prefix}
#[derive(Clone)]
struct Cell{time:u64,value:Word}
#[derive(Clone)]
struct JournalRow{time:u64,header:Word}
#[derive(Clone)]
struct World{cells:BTreeMap<Vec<u64>,Cell>,frontier:u64,rows:Vec<JournalRow>}
impl World {
 fn initial()->Outcome<Self>{
  let mut cells=BTreeMap::new();
  for index in 0..7 {let state=account(index);for(key,value)in[(0,state.account.balance),(1,state.account.code_hash),(2,state.metadata_payload()?)]{cells.insert(prefix(16,owner(index),0,key),Cell{time:0,value});}
   for(scope,time)in[(FIRST_SCOPE,1),(SECOND_SCOPE,101)]{let warm=index==CURRENT||(scope==FIRST_SCOPE&&index==MAX_BALANCE);cells.insert(prefix(14,owner(index),scope,0),Cell{time,value:[u64::from(warm),0,0,0]});}
  }
  Ok(Self{cells,frontier:0,rows:vec![]})
 }
 fn get(&self,kind:u64,index:usize,scope:u64,key:u64)->&Cell{&self.cells[&prefix(kind,owner(index),scope,key)]}
 fn apply(&mut self,execution:&Execution,expected_cold:Option<(usize,u64,u64)>)->Outcome<()>{
  for tuple in &execution.receives {
   if tuple.len()==15&&tuple[0]==1&&matches!(tuple[1],14|16){let actual=&self.cells[&tuple[..10]];let payload:Word=tuple[11..15].try_into()?;assert_eq!(actual.time,tuple[10]);assert_eq!(actual.value,payload);}
  }
  for tuple in &execution.sends {
   if tuple.len()==15&&tuple[0]==1&&matches!(tuple[1],14|16){let actual=self.cells.get_mut(&tuple[..10]).unwrap();let payload:Word=tuple[11..15].try_into()?;assert!(actual.time<tuple[10]);let changes_warm=expected_cold.is_some_and(|(index,scope,_)|tuple[..10]==prefix(14,owner(index),scope,0));assert_eq!(payload,if changes_warm{[1,0,0,0]}else{actual.value});actual.time=tuple[10];actual.value=payload;}
  }
  let old_heads=execution.receives.iter().filter(|tuple|tuple[0]==21).collect::<Vec<_>>();
  let new_heads=execution.sends.iter().filter(|tuple|tuple[0]==21).collect::<Vec<_>>();
  if let Some((index,scope,clock))=expected_cold {
   assert_eq!(old_heads.len(),1);assert_eq!(*old_heads[0],vec![21,RUN,self.frontier,self.rows.len() as u64]);
   assert_eq!(new_heads.len(),1);assert_eq!(*new_heads[0],vec![21,RUN,clock,self.rows.len() as u64+1]);
   let target=owner(index);let header=[target.low,target.middle,target.high^(14<<32),scope];
   for kind in 8..=10{let before=vec![1,kind,RUN,self.rows.len() as u64,0,0,0,0,0];assert!(execution.receives.contains(&before));let mut after=vec![1,kind,RUN,self.rows.len() as u64,clock];after.extend(if kind==8{header}else{[0;4]});assert!(execution.sends.contains(&after));}
   self.rows.push(JournalRow{time:clock,header});self.frontier=clock;
  }else{assert!(old_heads.is_empty()&&new_heads.is_empty());assert!(!execution.sends.iter().any(|tuple|tuple[0]==1&&matches!(tuple[1],8|9|10)));}
  Ok(())
 }
}
#[derive(Clone,Copy,PartialEq)]
enum Mode{Success,CompletedNextFault,AccessFault,SourceFault}
#[derive(Clone)]
struct Step{opcode:u64,target:usize,mode:Mode}
#[derive(Clone)]
struct Scenario{name:&'static str,scope:u64,clock:u64,frame:u64,gas:u64,height:u64,is_static:bool,steps:Vec<Step>}
fn scenarios()->Vec<Scenario>{
 let make=|name,clock,opcode,target,gas|Scenario{name,scope:FIRST_SCOPE,clock,frame:100+clock,gas,height:1,is_static:true,steps:vec![Step{opcode,target,mode:Mode::CompletedNextFault}]};
 let mut result=vec![
  make("rare_cold_balance",10,0x31,FUNDED,2600),
  make("rare_warm_balance",20,0x31,FUNDED,100),
  make("rare_cold_code_size",30,0x3b,CODE,2600),
  make("rare_warm_code_size",40,0x3b,CODE,100),
  make("rare_cold_empty_hash",50,0x3f,EMPTY,2600),
  make("rare_warm_empty_hash",60,0x3f,EMPTY,100),
  make("rare_cold_nonce_hash",70,0x3f,NONCE,2600),
  make("rare_warm_exact_or_hash",80,0x3f,FUNDED,100),
  make("rare_self_balance",90,0x47,CURRENT,5),
 ];
 result.last_mut().unwrap().height=1023;
 result
}
fn component_name(step:&Step,warm:u64)->String {
 if step.mode==Mode::AccessFault{return "opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_access_gas_fault".into();}
 if step.mode==Mode::SourceFault{return if step.opcode==0x47{"opcode_SELFBALANCE_0x47_source_fault"}else{"opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_source_fault"}.into();}
 let label=match step.opcode{0x31=>"BALANCE_0x31",0x3b=>"EXTCODESIZE_0x3B",0x3f=>"EXTCODEHASH_0x3F",0x47=>"SELFBALANCE_0x47",_=>unreachable!()};
 format!("opcode_{label}_{}",if step.mode==Mode::CompletedNextFault{"completed_next_fault"}else if step.opcode==0x47{"variant_1"}else if warm==0{"cold"}else{"warm"})
}
fn expected_result(step:&Step)->Word{
 let state=account(if step.opcode==0x47{CURRENT}else{step.target});
 match step.opcode{0x31|0x47=>state.account.balance,0x3b=>[state.vm.full_code_size,0,0,0],0x3f=>if state.account.balance==[0;4]&&state.account.nonce==0&&state.vm.full_code_size==0{[0;4]}else{state.account.code_hash},_=>unreachable!()}
}
fn find(all:&[Compiled],name:&str)->usize{all.iter().position(|component|component.source().name==name).unwrap()}
fn evaluate(component:&Compiled,inputs:&Inputs)->rcs::Result<Execution>{component.evaluate(&component.source().inputs.iter().map(|word|*inputs.get(&word.name).unwrap_or_else(||panic!("{} missing {}",component.source().name,word.name))).collect::<Vec<_>>())}
#[derive(Clone)]
struct Visit{component:usize,inputs:Inputs,execution:Execution,scenario:String}
fn append(all:&[Compiled],visits:&mut Vec<Visit>,name:&str,inputs:Inputs,scenario:&str)->Outcome<Execution>{
 let component=find(all,name);let execution=evaluate(&all[component],&inputs)?;assert!(execution.admitted,"{name}: {inputs:?}");
 visits.push(Visit{component,inputs,execution:execution.clone(),scenario:scenario.into()});Ok(execution)
}
fn run_scenario(all:&[Compiled],visits:&mut Vec<Visit>,world:&mut World,scenario:&Scenario)->Outcome<()>{
 let mut code_bytes=scenario.steps.iter().map(|step|step.opcode as u8).collect::<Vec<_>>();code_bytes.push(0xfe);
 let mut code_word=[0u64;4];for(index,byte)in code_bytes.iter().enumerate(){code_word[3-index/8]|=(*byte as u64)<<(8*(7-index%8));}
 let mut gas=scenario.gas;let mut height=scenario.height;let mut context_time=0;let mut code_time=0;let mut stack_time=0;let mut previous_result=None;
 for(index,step)in scenario.steps.iter().enumerate(){
  let clock=scenario.clock+index as u64;let self_balance=step.opcode==0x47;
  let warm=world.get(14,step.target,scenario.scope,0).value[0];
  let price=if self_balance{5}else if warm==0{2600}else{100};
  let target=owner(step.target);let mut operand=[target.low,target.middle,target.high|(0xdeadbeefu64<<32),u64::MAX];
  if let Some(result)=previous_result{operand=result;assert_eq!([operand[0],operand[1],operand[2]&u32::MAX as u64],target.limbs());}
  let actual=if self_balance{CURRENT}else{step.target};let metadata=account(actual).metadata_payload()?;
  let mut inputs=Inputs::from_iter([
   ("run",RUN),("frame",scenario.frame),("code",9000+scenario.frame),("clock",clock),("pc",1+index as u64),("hot",gas|(height<<32)|(7<<43)),("code_size",code_bytes.len() as u64),
   ("top_time",stack_time),("code_time",code_time),("destination_time",stack_time),("source_opcode",step.opcode),
   ("storage_owner_low",owner(CURRENT).low),("storage_owner_middle",owner(CURRENT).middle),("storage_owner_scope_flags",owner(CURRENT).high|(u64::from(scenario.is_static)<<32)|(scenario.scope<<33)),
   ("storage_persistent_epoch",account(CURRENT).vm.persistent_epoch),("storage_context_time",context_time),
   ("account_balance_time",world.get(16,actual,0,0).time),("account_metadata_time",world.get(16,actual,0,2).time),("account_code_hash_time",world.get(16,actual,0,1).time),
   ("account_nonce",metadata[0]),("account_code_owner",metadata[1]),("account_code_size_exists",metadata[2]),("account_persistent_epoch",metadata[3]),
   ("account_warm_time",world.get(14,step.target,scenario.scope,0).time),("account_warm",warm),
   ("journal_top",world.rows.len() as u64),("journal_frontier",world.frontier),("journal_time",0),
  ].map(|(name,value)|(name.into(),value)));
  for(prefix,value)in[("stack_top",operand),("stack_destination",[55,66,77,88]),("code_word",code_word),("account_balance",account(actual).account.balance),("account_code_hash",account(actual).account.code_hash)]{limbs(&mut inputs,prefix,value);}
  if step.mode==Mode::CompletedNextFault && warm==1 {
   // Raw journal advice is deliberately unconstrained when inactive.
   for field in ["journal_top","journal_frontier","journal_time"]{put(&mut inputs,field,u64::MAX);}
  }
  let name=component_name(step,warm);let execution=append(all,visits,&name,inputs,scenario.name)?;
  if matches!(step.mode,Mode::Success|Mode::CompletedNextFault){
   assert_eq!(execution.outputs,expected_result(step));assert!(gas>=price);gas-=price;if self_balance{height+=1;}
   let completed_fault=step.mode==Mode::CompletedNextFault;
   let expected_control=vec![2,if completed_fault{65536}else{code_bytes[index+1] as u64},RUN,clock+1,scenario.frame,9000+scenario.frame,2+index as u64,(if completed_fault{0}else{gas})|(height<<32)|(7<<43),code_bytes.len() as u64];assert!(execution.sends.contains(&expected_control));
   world.apply(&execution,if !self_balance&&warm==0{Some((step.target,scenario.scope,clock))}else{None})?;
   if self_balance{assert!(!execution.receives.iter().any(|tuple|tuple[0]==1&&tuple.len()==15&&tuple[1]==14));}
   if warm==1 && !self_balance {
    let inactive=execution.receives.iter().chain(&execution.sends).filter(|tuple|tuple[0]==0).collect::<Vec<_>>();
    assert_eq!(inactive.len(),8);assert!(inactive.iter().all(|tuple|tuple.iter().all(|field|*field==0)));
   }
   if step.mode==Mode::CompletedNextFault{gas=0;}
   previous_result=Some(expected_result(step));context_time=clock;code_time=clock;stack_time=clock;
  }else{
   assert!(execution.outputs.is_empty());assert!(gas<price||step.mode==Mode::SourceFault);world.apply(&execution,None)?;gas=0;
   if step.mode==Mode::AccessFault{assert!(!execution.receives.iter().any(|tuple|tuple[0]==1&&tuple.len()==15&&tuple[1]==16));}else{assert_eq!(execution.receives.len(),1);assert_eq!(execution.sends.len(),1);}
  }
 }
 let stop_clock=scenario.clock+scenario.steps.len() as u64;let final_step=scenario.steps.last().unwrap();let failed=final_step.mode!=Mode::Success;
 let stop_inputs=Inputs::from_iter([("run",RUN),("frame",scenario.frame),("code",9000+scenario.frame),("clock",stop_clock),("pc",if matches!(final_step.mode,Mode::AccessFault|Mode::SourceFault){1}else{1+scenario.steps.len() as u64}),("hot",gas|(height<<32)|(7<<43)),("code_size",code_bytes.len() as u64)].map(|(name,value)|(name.into(),value)));
 let halt=append(all,visits,if failed{"shared_fault"}else{"opcode_STOP_0x00_variant_1"},stop_inputs,scenario.name)?;
 assert_eq!(halt.sends,vec![vec![16,RUN,scenario.frame,stop_clock,if failed{2}else{0},gas,0,0,0]]);
 Ok(())
}

fn state_inputs(inputs:&mut Inputs,side:&str,index:usize){
 let state=account(index);limbs(inputs,&format!("{side}_balance_0"),state.account.balance);limbs(inputs,&format!("{side}_code_hash_0"),state.account.code_hash);
 for(field,value)in[("nonce",state.account.nonce),("code_owner",state.vm.code_owner),("full_code_size",state.vm.full_code_size),("exists",u64::from(state.account.exists)),("persistent_epoch",state.vm.persistent_epoch)]{put(inputs,&format!("{side}_{field}_0"),value);}
}
fn owner_inputs(inputs:&mut Inputs,index:usize){let actual=owner(index);for(field,value)in[("low",actual.low),("middle",actual.middle),("high",actual.high)]{put(inputs,&format!("owner_{field}_0"),value);}}
fn admitted_accounts()->Outcome<accounts::PublicAccountBoundary>{
 let records=(0..7).map(|index|accounts::RawAccountBoundary{owner:owner(index),initial:account(index),final_state:account(index)}).collect::<Vec<_>>();
 let owners=(0..7).map(owner).collect::<Vec<_>>();let mut first_warm=vec![owner(CURRENT),owner(MAX_BALANCE)];let mut second_warm=vec![owner(CURRENT)];
 // Unvisited mandatory members remain part of the complete admitted set.
 for address in (1..=17).chain([256]){let member=Owner160{low:address,middle:0,high:0};first_warm.push(member);second_warm.push(member);}
 Ok(accounts::from_admitted(accounts::ExecutionBoundary{run:RUN,initial_clock:0,final_clock:FINAL_CLOCK,accounts:&records},&[
  accounts::TransactionBoundary{transaction_scope:FIRST_SCOPE,start_clock:1,final_clock:100,warmth_owners:&owners,lifecycle_owners:&[],admitted_warm_accounts:&first_warm},
  accounts::TransactionBoundary{transaction_scope:SECOND_SCOPE,start_clock:101,final_clock:200,warmth_owners:&owners,lifecycle_owners:&[],admitted_warm_accounts:&second_warm},
 ])?)
}
fn append_providers(all:&[Compiled],visits:&mut Vec<Visit>,world:&World,admitted:&accounts::PublicAccountBoundary)->Outcome<()>{
 for index in 0..7{
  let mut inputs=Inputs::from_iter([("run",RUN),("initial_clock",0),("final_clock",FINAL_CLOCK)].map(|(name,value)|(name.into(),value)));
  owner_inputs(&mut inputs,index);state_inputs(&mut inputs,"initial",index);state_inputs(&mut inputs,"final",index);
  for(field,key)in[("balance",0),("hash",1),("metadata",2)]{put(&mut inputs,&format!("{field}_final_time_0"),world.get(16,index,0,key).time);}
  append(all,visits,"declare_account_fields_1",inputs,"account_provider")?;
 }
 for transaction in &admitted.transactions{
  for &(actual_owner,initial_warm) in &transaction.warmth{
   let index=(0..7).find(|&index|owner(index)==actual_owner).unwrap();let actual=world.get(14,index,transaction.transaction_scope,0);
   let mut inputs=Inputs::from_iter([("run",RUN),("initial_clock",transaction.start_clock),("final_clock",transaction.final_clock),("transaction_scope",transaction.transaction_scope),("initial_warm_0",u64::from(initial_warm)),("final_warm_0",actual.value[0]),("warm_final_time_0",actual.time)].map(|(name,value)|(name.into(),value)));
   owner_inputs(&mut inputs,index);append(all,visits,"declare_account_warmth_1",inputs,"warmth_provider")?;
  }
 }
 let count=world.rows.len() as u64;
 append(all,visits,"declare_journal_head_anchor",Inputs::from_iter([("run",RUN),("initial_frontier",0),("final_frontier",world.frontier),("final_top",count),("capacity",count),("final_clock",FINAL_CLOCK)].map(|(name,value)|(name.into(),value))),"journal_provider")?;
 append(all,visits,"declare_journal_anchor",Inputs::from_iter([("run",RUN),("final_cursor",count),("capacity",count),("final_clock",FINAL_CLOCK)].map(|(name,value)|(name.into(),value))),"journal_provider")?;
 for(index,row)in world.rows.iter().enumerate(){
  let mut inputs=Inputs::from_iter([("run",RUN),("cursor",index as u64),("capacity",count),("final_clock",FINAL_CLOCK),("key_0",index as u64),("final_time_0",row.time)].map(|(name,value)|(name.into(),value)));
  limbs(&mut inputs,"final_header_0",row.header);limbs(&mut inputs,"final_key_0",[0;4]);limbs(&mut inputs,"final_previous_0",[0;4]);
  append(all,visits,"declare_journal_1",inputs,"journal_provider")?;
 }
 Ok(())
}
fn boundary(visits:&[Visit],world:&World,admitted:&accounts::PublicAccountBoundary)->Outcome<Boundary>{
 let mut net=BTreeMap::<Vec<u64>,i64>::new();for visit in visits{for tuple in &visit.execution.receives{*net.entry(tuple.clone()).or_default()-=1;}for tuple in &visit.execution.sends{*net.entry(tuple.clone()).or_default()+=1;}}
 let mut boundary=Boundary::default();
 for(tuple,multiplicity)in &net{
  if *multiplicity==0||matches!(tuple[0],101|108){continue;}
  assert!(!matches!(tuple[0],21|23|24),"Journal control endpoint escaped: {tuple:?}");
  assert!(!(tuple[0]==1&&(matches!(tuple[1],8|9|10)||(tuple.len()==15&&matches!(tuple[1],14|16)))),"Account/warmth/journal endpoint escaped: {tuple:?} {multiplicity}");
  assert!(tuple[0]==2||tuple[0]==16||(tuple[0]==1&&matches!(tuple[1],3|4|5)),"Unexpected public boundary: {tuple:?}");
  for _ in 0..multiplicity.unsigned_abs(){if *multiplicity<0{boundary.resources.sends.push(tuple.clone());}else{boundary.resources.receives.push(tuple.clone());}}
 }
 boundary.resources.sends.extend(admitted.resources.sends.iter().cloned());
 boundary.resources.sends.push(vec![108,RUN,0,world.frontier,world.rows.len() as u64,world.rows.len() as u64,FINAL_CLOCK]);
 for tuple in &boundary.resources.sends{*net.entry(tuple.clone()).or_default()+=1;}for tuple in &boundary.resources.receives{*net.entry(tuple.clone()).or_default()-=1;}
 assert!(net.values().all(|value|*value==0),"Authority does not close exact provider endpoints");
 Ok(boundary)
}
fn frames(all:&[Compiled],visits:&[Visit])->Vec<Vec<Vec<u64>>>{let mut frames=vec![vec![];all.len()];for visit in visits{frames[visit.component].push(visit.execution.frame.clone());}frames}
fn reject(all:&[Compiled],visits:&[Visit],boundary:&Boundary)->Outcome<bool>{
 let frames=frames(all,visits);let program=link::program(all,&frames.iter().map(|frames|frames.len() as u32).collect::<Vec<_>>(),boundary)?;
 if let Ok(proof)=program.prove(&frames){assert!(!program.verify(&proof));Ok(true)}else{Ok(false)}
}
fn mutate(all:&[Compiled],visits:&[Visit],predicate:impl Fn(&Visit)->bool,field:&str,value:u64)->Outcome<Vec<Visit>>{
 let mut changed=visits.to_vec();let visit=changed.iter_mut().find(|visit|predicate(visit)).unwrap();put(&mut visit.inputs,field,value);
 visit.execution=evaluate(&all[visit.component],&visit.inputs)?;assert!(visit.execution.admitted,"Forgery must be locally valid");Ok(changed)
}
fn main()->Outcome<()>{
 parallel::set_num_threads(4);parallel::init();
 let arguments=std::env::args().collect::<Vec<_>>();let client_path=arguments.get(1).map(String::as_str).unwrap_or("/home/codex/work/evm-message-proof-artifacts/word-chiplets/account-reads-next-fault-v1/client-sources.json");
 let mut source:Vec<Source>=serde_json::from_str(&std::fs::read_to_string(client_path)?)?;assert_eq!(source.len(),14);
 for file in [
  "/home/codex/work/evm-message-proof-artifacts/word-chiplets/account-declarations-v1/account-profile-sources.json",
  "/home/codex/work/evm-message-proof-artifacts/word-chiplets/journal-declarations-v1/journal-declaration-sources.json",
 ]{source.extend(serde_json::from_str::<Vec<Source>>(&std::fs::read_to_string(file)?)?);}
 let terminals:Vec<Source>=serde_json::from_str(&std::fs::read_to_string("/home/codex/work/evm-message-proof-artifacts/word-chiplets/root-message-v1/root-message-program-sources.json")?)?;
 source.extend(terminals.into_iter().filter(|source|matches!(source.name.as_str(),"opcode_STOP_0x00_variant_1"|"shared_fault")));assert_eq!(source.len(),26);
 std::fs::write(".local/account-reads-next-fault-sources.json",serde_json::to_string_pretty(&source)?)?;
 let all=word::compile_library(&serde_json::to_string(&source)?,&BTreeMap::new())?;let admitted=admitted_accounts()?;let mut world=World::initial()?;let mut visits=vec![];
 for scenario in scenarios(){run_scenario(&all,&mut visits,&mut world,&scenario)?;}
 assert_eq!(world.rows.len(),4);assert_eq!(world.frontier,70);
 append_providers(&all,&mut visits,&world,&admitted)?;let boundary=boundary(&visits,&world,&admitted)?;
 let frames=frames(&all,&visits);assert!(frames[10..14].iter().all(|frames|!frames.is_empty()));
 let program=link::program(&all,&frames.iter().map(|frames|frames.len() as u32).collect::<Vec<_>>(),&boundary)?;let proof=program.prove(&frames)?;assert!(program.verify(&proof));std::fs::write(".local/account-reads-next-fault.proof",&proof)?;
 let mut negatives=0;let mut generated=0;
 for family in [16,14]{let mut missing=boundary.clone();let index=missing.resources.sends.iter().position(|tuple|tuple[0]==101&&tuple[1]==4&&tuple[2]==family).unwrap();missing.resources.sends.remove(index);generated+=usize::from(reject(&all,&visits,&missing)?);negatives+=1;}
 let mut missing=boundary.clone();missing.resources.sends.retain(|tuple|tuple[0]!=108);generated+=usize::from(reject(&all,&visits,&missing)?);negatives+=1;
 for(scenario,field,value)in[
  ("rare_warm_balance","account_balance_3",99),
  ("rare_warm_exact_or_hash","account_code_hash_0",999),
  ("rare_cold_balance","storage_owner_scope_flags",owner(CURRENT).high|(1<<32)|(SECOND_SCOPE<<33)),
 ]{let changed=mutate(&all,&visits,|visit|visit.scenario==scenario&&all[visit.component].source().name.ends_with("completed_next_fault"),field,value)?;generated+=usize::from(reject(&all,&changed,&boundary)?);negatives+=1;}
 for(field,value)in[("final_header_0_3",SECOND_SCOPE),("final_time_0",11)]{let changed=mutate(&all,&visits,|visit|all[visit.component].source().name=="declare_journal_1",field,value)?;generated+=usize::from(reject(&all,&changed,&boundary)?);negatives+=1;}
 let changed=mutate(&all,&visits,|visit|all[visit.component].source().name=="declare_account_fields_1"&&visit.inputs["owner_low_0"]==9,"final_balance_0_0",0)?;generated+=usize::from(reject(&all,&changed,&boundary)?);negatives+=1;
 let mut duplicate=visits.clone();duplicate.push(visits.iter().find(|visit|all[visit.component].source().name=="declare_account_fields_1").unwrap().clone());generated+=usize::from(reject(&all,&duplicate,&boundary)?);negatives+=1;
 let mut wrong_initial=boundary.clone();let fact=wrong_initial.resources.sends.iter_mut().find(|tuple|tuple[0]==101&&tuple[1]==4&&tuple[2]==14&&tuple[4..7]==owner(FUNDED).limbs()&&tuple[7]==FIRST_SCOPE).unwrap();fact[10]=1;generated+=usize::from(reject(&all,&visits,&wrong_initial)?);negatives+=1;
 let mut missing_row=visits.clone();let row=missing_row.iter().position(|visit|all[visit.component].source().name=="declare_journal_1").unwrap();missing_row.remove(row);generated+=usize::from(reject(&all,&missing_row,&boundary)?);negatives+=1;
 // Direct trace corruption checks bind the full zeroized tuple, actual
 // result, cleared gas and opcode-membership witness, not just admission.
 for(scenario,field)in[("rare_warm_balance","active_journal_run"),("rare_warm_balance","active_journal_header_0"),("rare_cold_balance","active_journal_top_next"),("rare_warm_balance","completed_remaining_gas"),("rare_cold_code_size","account_code_size"),("rare_warm_empty_hash","next_opcode_defined")]{
  let mut changed=visits.clone();let visit=changed.iter_mut().find(|visit|visit.scenario==scenario&&all[visit.component].source().name.ends_with("completed_next_fault")).unwrap();let column=all[visit.component].layout().iter().find(|word|word.name.as_deref()==Some(field)).unwrap().column as usize;visit.execution.frame[column]^=1;generated+=usize::from(reject(&all,&changed,&boundary)?);negatives+=1;
 }
 let mut native=0;
 for(scenario,field,value)in[
  ("rare_cold_balance","account_warm",2),
  ("rare_cold_balance","hot",2599|(1<<32)|(7<<43)),
  ("rare_warm_balance","hot",99|(1<<32)|(7<<43)),
  ("rare_cold_balance","account_balance_time",10),
  ("rare_cold_balance","account_warm_time",10),
  ("rare_cold_balance","storage_context_time",10),
  ("rare_cold_balance","journal_time",10),
  ("rare_cold_balance","journal_frontier",11),
  ("rare_cold_balance","journal_top",u64::MAX),
  ("rare_cold_code_size","account_code_size_exists",1<<33),
  ("rare_self_balance","hot",5|(1024<<32)|(7<<43)),
  ("rare_self_balance","hot",4|(1023<<32)|(7<<43)),
  ("rare_cold_balance","pc",u64::MAX),
  ("rare_cold_balance","clock",u64::MAX),
 ]{let visit=visits.iter().find(|visit|visit.scenario==scenario&&all[visit.component].source().name.ends_with("completed_next_fault")).unwrap();let mut inputs=visit.inputs.clone();put(&mut inputs,field,value);assert!(!evaluate(&all[visit.component],&inputs)?.admitted,"{scenario} {field}");native+=1;}
 // EOF is an admitted padded-code invariant, not a code_size selector in
 // StackStep: authentic EOF reads byte zero. Change both length and its
 // supplied padded word here; a nonzero out-of-range word is not admitted code.
 {
  let visit=visits.iter().find(|visit|visit.scenario=="rare_cold_balance"&&all[visit.component].source().name.ends_with("completed_next_fault")).unwrap();let mut inputs=visit.inputs.clone();put(&mut inputs,"code_size",1);let zero_padded=inputs["code_word_3"]&!(0xff<<48);put(&mut inputs,"code_word_3",zero_padded);assert!(!evaluate(&all[visit.component],&inputs)?.admitted,"padded EOF is STOP and cannot use completed-next-fault");native+=1;
 }
 let defined=|byte:u64| matches!(byte,0x00..=0x0b|0x10..=0x1e|0x20|0x30..=0x4a|0x50..=0x9f|0xa0..=0xa4|0xf0..=0xf5|0xfa|0xfd|0xff);
 for scenario in ["rare_warm_balance","rare_warm_code_size","rare_warm_empty_hash","rare_self_balance"]{
  let visit=visits.iter().find(|visit|visit.scenario==scenario&&all[visit.component].source().name.ends_with("completed_next_fault")).unwrap();
  for byte in 0..256{let mut inputs=visit.inputs.clone();let code=(inputs["code_word_3"]&!(0xff<<48))|(byte<<48);put(&mut inputs,"code_word_3",code);assert_eq!(evaluate(&all[visit.component],&inputs)?.admitted,!defined(byte),"{scenario} successor {byte:#x}");native+=1;}
 }
 let counts=all.iter().enumerate().map(|(index,component)|serde_json::json!({"name":component.source().name,"visits":frames[index].len()})).collect::<Vec<_>>();
 let summary=serde_json::json!({"source_count":all.len(),"account_read_bodies":14,"new_completed_next_fault_bodies":4,"all_four_new_bodies_visited":true,"scenarios":scenarios().len(),"client_visits":frames[10..14].iter().map(Vec::len).sum::<usize>(),"account_owners":7,"transaction_scopes":2,"journal_rows_closed":world.rows.len(),"single_journal_head_authority":true,"proof_bytes":proof.len(),"full_conditional_provider_proofs_accepted":1,"fresh_false_proofs_generated_and_rejected":generated,"negative_controls":negatives,"native_guards_or_membership_cases":native,"counts":counts,"scope":"Completed account reads followed by a genuinely undefined fetched byte. Exact admitted account/warm facts and channel 108 remain explicit; account/current/warmth and one journal provider chain close. Control, stack, code and context snapshots remain explicit. Warm journal tuples are zero and actual cold H14 undo records remain live. No transaction/frame admission, MPT/state-root authentication, EXTCODECOPY or rollback/settlement claim."});
 std::fs::write(".local/account-reads-next-fault-validation.json",serde_json::to_string_pretty(&summary)?)?;println!("{}",serde_json::to_string_pretty(&summary)?);Ok(())
}
