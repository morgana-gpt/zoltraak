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
enum Mode{Success,AccessFault,SourceFault}
#[derive(Clone)]
struct Step{opcode:u64,target:usize,mode:Mode}
#[derive(Clone)]
struct Scenario{name:&'static str,scope:u64,clock:u64,frame:u64,gas:u64,height:u64,is_static:bool,steps:Vec<Step>}
fn step(opcode:u64,target:usize)->Step{Step{opcode,target,mode:Mode::Success}}
fn scenarios()->Vec<Scenario>{
 let make=|name,clock,steps,gas|Scenario{name,scope:FIRST_SCOPE,clock,frame:100+clock,gas,height:1,is_static:true,steps};
 let mut result=vec![
  make("cold_then_warm_balance_equal_limbs",10,vec![step(0x31,FUNDED),step(0x31,FUNDED)],2700),
  make("cold_then_warm_code_size",20,vec![step(0x3b,CODE),step(0x3b,CODE)],2700),
  make("existing_empty_hash_zero_cold",30,vec![step(0x3f,EMPTY)],2600),
  make("existing_empty_hash_zero_warm",40,vec![step(0x3f,EMPTY)],100),
  make("absent_hash_zero",50,vec![step(0x3f,ABSENT)],2600),
  make("nonce_only_empty_code_hash",60,vec![step(0x3f,NONCE)],2600),
  make("nonempty_code_hash",70,vec![step(0x3f,CODE)],100),
  make("funded_empty_code_hash_exact_or",75,vec![step(0x3f,FUNDED)],100),
  make("initially_warm_max_balance",80,vec![step(0x31,MAX_BALANCE)],100),
  make("maximum_code_size",85,vec![step(0x3b,CURRENT)],100),
  make("self_balance_storage_owner",90,vec![step(0x47,CURRENT)],5),
  make("warm_access_gas_fault",95,vec![Step{opcode:0x3b,target:CODE,mode:Mode::AccessFault}],99),
 ];
 result[10].height=1023;
 for(name,clock,opcode,mode,gas,height)in[
  ("cold_access_gas_fault",110,0x3f,Mode::AccessFault,2599,1),
  ("cold_after_failed_access",120,0x31,Mode::Success,2600,1),
  ("pooled_source_underflow",130,0x31,Mode::SourceFault,2600,0),
  ("self_base_gas_fault",140,0x47,Mode::SourceFault,4,0),
 ]{result.push(Scenario{name,scope:SECOND_SCOPE,clock,frame:100+clock,gas,height,is_static:true,steps:vec![Step{opcode,target:ABSENT,mode}]});}
 result
}
fn component_name(step:&Step,warm:u64)->String {
 if step.mode==Mode::AccessFault{return "opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_access_gas_fault".into();}
 if step.mode==Mode::SourceFault{return if step.opcode==0x47{"opcode_SELFBALANCE_0x47_source_fault"}else{"opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_source_fault"}.into();}
 let label=match step.opcode{0x31=>"BALANCE_0x31",0x3b=>"EXTCODESIZE_0x3B",0x3f=>"EXTCODEHASH_0x3F",0x47=>"SELFBALANCE_0x47",_=>unreachable!()};
 format!("opcode_{label}_{}",if step.opcode==0x47{"variant_1"}else if warm==0{"cold"}else{"warm"})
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
 let mut code_bytes=scenario.steps.iter().map(|step|step.opcode as u8).collect::<Vec<_>>();code_bytes.push(0);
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
  let name=component_name(step,warm);let execution=append(all,visits,&name,inputs,scenario.name)?;
  if step.mode==Mode::Success{
   assert_eq!(execution.outputs,expected_result(step));assert!(gas>=price);gas-=price;if self_balance{height+=1;}
   let expected_control=vec![2,code_bytes[index+1] as u64,RUN,clock+1,scenario.frame,9000+scenario.frame,2+index as u64,gas|(height<<32)|(7<<43),code_bytes.len() as u64];assert!(execution.sends.contains(&expected_control));
   world.apply(&execution,if !self_balance&&warm==0{Some((step.target,scenario.scope,clock))}else{None})?;
   if self_balance{assert!(!execution.receives.iter().any(|tuple|tuple[0]==1&&tuple.len()==15&&tuple[1]==14));}
   previous_result=Some(expected_result(step));context_time=clock;code_time=clock;stack_time=clock;
  }else{
   assert!(execution.outputs.is_empty());assert!(gas<price||step.mode==Mode::SourceFault);world.apply(&execution,None)?;gas=0;
   if step.mode==Mode::AccessFault{assert!(!execution.receives.iter().any(|tuple|tuple[0]==1&&tuple.len()==15&&tuple[1]==16));}else{assert_eq!(execution.receives.len(),1);assert_eq!(execution.sends.len(),1);}
  }
 }
 let stop_clock=scenario.clock+scenario.steps.len() as u64;let final_step=scenario.steps.last().unwrap();let failed=final_step.mode!=Mode::Success;
 let stop_inputs=Inputs::from_iter([("run",RUN),("frame",scenario.frame),("code",9000+scenario.frame),("clock",stop_clock),("pc",if failed{1}else{1+scenario.steps.len() as u64}),("hot",gas|(height<<32)|(7<<43)),("code_size",code_bytes.len() as u64)].map(|(name,value)|(name.into(),value)));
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
 let arguments=std::env::args().collect::<Vec<_>>();let client_path=arguments.get(1).map(String::as_str).unwrap_or("/home/codex/work/evm-message-proof-artifacts/word-chiplets/account-reads-v1/sources.json");
 let mut source:Vec<Source>=serde_json::from_str(&std::fs::read_to_string(client_path)?)?;assert_eq!(source.len(),10);
 for file in [
  "/home/codex/work/evm-message-proof-artifacts/word-chiplets/account-declarations-v1/account-profile-sources.json",
  "/home/codex/work/evm-message-proof-artifacts/word-chiplets/journal-declarations-v1/journal-declaration-sources.json",
 ]{source.extend(serde_json::from_str::<Vec<Source>>(&std::fs::read_to_string(file)?)?);}
 let terminals:Vec<Source>=serde_json::from_str(&std::fs::read_to_string("/home/codex/work/evm-message-proof-artifacts/word-chiplets/root-message-v1/root-message-program-sources.json")?)?;
 source.extend(terminals.into_iter().filter(|source|matches!(source.name.as_str(),"opcode_STOP_0x00_variant_1"|"shared_fault")));assert_eq!(source.len(),22);
 std::fs::write(".local/account-reads-provider-sources.json",serde_json::to_string_pretty(&source)?)?;
 let all=word::compile_library(&serde_json::to_string(&source)?,&BTreeMap::new())?;let admitted=admitted_accounts()?;let mut world=World::initial()?;let mut visits=vec![];
 for scenario in scenarios(){run_scenario(&all,&mut visits,&mut world,&scenario)?;}
 assert_eq!(world.rows.len(),6);assert_eq!(world.frontier,120);
 append_providers(&all,&mut visits,&world,&admitted)?;let boundary=boundary(&visits,&world,&admitted)?;
 let frames=frames(&all,&visits);assert!(frames[..10].iter().all(|frames|!frames.is_empty()));
 let program=link::program(&all,&frames.iter().map(|frames|frames.len() as u32).collect::<Vec<_>>(),&boundary)?;let proof=program.prove(&frames)?;assert!(program.verify(&proof));std::fs::write(".local/account-reads-provider.proof",&proof)?;
 let mut negatives=0;let mut generated=0;
 for family in [16,14]{let mut missing=boundary.clone();let index=missing.resources.sends.iter().position(|tuple|tuple[0]==101&&tuple[1]==4&&tuple[2]==family).unwrap();missing.resources.sends.remove(index);generated+=usize::from(reject(&all,&visits,&missing)?);negatives+=1;}
 let mut missing=boundary.clone();missing.resources.sends.retain(|tuple|tuple[0]!=108);generated+=usize::from(reject(&all,&visits,&missing)?);negatives+=1;
 let hash_forgery=mutate(&all,&visits,|visit|visit.scenario=="nonempty_code_hash"&&all[visit.component].source().name=="opcode_EXTCODEHASH_0x3F_warm","account_code_hash_0",999)?;generated+=usize::from(reject(&all,&hash_forgery,&boundary)?);negatives+=1;
 let balance_forgery=mutate(&all,&visits,|visit|visit.scenario=="initially_warm_max_balance"&&all[visit.component].source().name=="opcode_BALANCE_0x31_warm","account_balance_3",0)?;generated+=usize::from(reject(&all,&balance_forgery,&boundary)?);negatives+=1;
 let scope_forgery=mutate(&all,&visits,|visit|visit.scenario=="cold_after_failed_access"&&all[visit.component].source().name=="opcode_BALANCE_0x31_cold","storage_owner_scope_flags",owner(CURRENT).high|(1<<32)|(FIRST_SCOPE<<33))?;generated+=usize::from(reject(&all,&scope_forgery,&boundary)?);negatives+=1;
 let epoch_forgery=mutate(&all,&visits,|visit|visit.scenario=="maximum_code_size"&&all[visit.component].source().name=="opcode_EXTCODESIZE_0x3B_warm","account_persistent_epoch",FIRST_SCOPE)?;generated+=usize::from(reject(&all,&epoch_forgery,&boundary)?);negatives+=1;
 let header_forgery=mutate(&all,&visits,|visit|all[visit.component].source().name=="declare_journal_1","final_header_0_3",SECOND_SCOPE)?;generated+=usize::from(reject(&all,&header_forgery,&boundary)?);negatives+=1;
 let timestamp_forgery=mutate(&all,&visits,|visit|all[visit.component].source().name=="declare_journal_1","final_time_0",11)?;generated+=usize::from(reject(&all,&timestamp_forgery,&boundary)?);negatives+=1;
 let provider_forgery=mutate(&all,&visits,|visit|all[visit.component].source().name=="declare_account_fields_1"&&visit.inputs["owner_low_0"]==71,"final_balance_0_0",0)?;generated+=usize::from(reject(&all,&provider_forgery,&boundary)?);negatives+=1;
 let mut duplicate=visits.clone();duplicate.push(visits.iter().find(|visit|all[visit.component].source().name=="declare_account_fields_1").unwrap().clone());generated+=usize::from(reject(&all,&duplicate,&boundary)?);negatives+=1;
 let mut wrong_initial=boundary.clone();let fact=wrong_initial.resources.sends.iter_mut().find(|tuple|tuple[0]==101&&tuple[1]==4&&tuple[2]==14&&tuple[4..7]==owner(MAX_BALANCE).limbs()&&tuple[7]==FIRST_SCOPE).unwrap();fact[10]=0;generated+=usize::from(reject(&all,&visits,&wrong_initial)?);negatives+=1;
 let mut native=0;
 for(scenario,component,field,value)in[
  ("cold_then_warm_balance_equal_limbs","opcode_BALANCE_0x31_cold","account_balance_time",10),
  ("cold_then_warm_balance_equal_limbs","opcode_BALANCE_0x31_cold","account_warm_time",10),
  ("cold_then_warm_balance_equal_limbs","opcode_BALANCE_0x31_cold","storage_context_time",10),
  ("cold_then_warm_balance_equal_limbs","opcode_BALANCE_0x31_cold","journal_time",10),
  ("cold_then_warm_balance_equal_limbs","opcode_BALANCE_0x31_cold","journal_frontier",11),
  ("cold_then_warm_balance_equal_limbs","opcode_BALANCE_0x31_cold","journal_top",u64::MAX),
  ("cold_then_warm_code_size","opcode_EXTCODESIZE_0x3B_cold","account_code_size_exists",1<<33),
  ("warm_access_gas_fault","opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_access_gas_fault","account_warm",2),
  ("warm_access_gas_fault","opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_access_gas_fault","hot",100|(1<<32)|(7<<43)),
  ("cold_access_gas_fault","opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_access_gas_fault","hot",2600|(1<<32)|(7<<43)),
  ("self_balance_storage_owner","opcode_SELFBALANCE_0x47_variant_1","hot",5|(1024<<32)|(7<<43)),
  ("self_base_gas_fault","opcode_SELFBALANCE_0x47_source_fault","source_opcode",0x31),
 ]{let visit=visits.iter().find(|visit|visit.scenario==scenario&&all[visit.component].source().name==component).unwrap();let mut inputs=visit.inputs.clone();put(&mut inputs,field,value);assert!(!evaluate(&all[visit.component],&inputs)?.admitted,"{scenario} {field}");native+=1;}
 let counts=all.iter().enumerate().map(|(index,component)|serde_json::json!({"name":component.source().name,"visits":frames[index].len()})).collect::<Vec<_>>();
 let summary=serde_json::json!({"source_count":all.len(),"account_read_bodies":10,"all_ten_client_bodies_visited":true,"scenarios":scenarios().len(),"client_visits":frames[..10].iter().map(Vec::len).sum::<usize>(),"account_owners":7,"transaction_scopes":2,"journal_rows_closed":world.rows.len(),"single_journal_head_authority":true,"proof_bytes":proof.len(),"full_conditional_provider_proofs_accepted":1,"fresh_false_proofs_generated_and_rejected":generated,"negative_controls":negatives,"native_guards_rejected":native,"counts":counts,"scope":"Actual account-read clients with account/current/warmth and one journal provider chain closed. Exact admitted account/warm facts and108; control, stack, code and context snapshots explicit. No transaction/frame admission, MPT/state-root authentication, completed-next-fault or EXTCODECOPY coverage."});
 std::fs::write(".local/account-reads-provider-validation.json",serde_json::to_string_pretty(&summary)?)?;println!("{}",serde_json::to_string_pretty(&summary)?);Ok(())
}
