use rcs::dsl::word::{self, accounts, kv::Owner160, link::{self,Boundary},Compiled,Execution,Source};
use rcs::Result;
use std::collections::BTreeMap;
type Inputs=BTreeMap<String,u64>;
type Word=[u64;4];
type Outcome<T>=std::result::Result<T,Box<dyn std::error::Error>>;
#[path="external_code_copy_engine.rs"] mod engine_driver;
const RUN:u64=77;
const SCOPE:u64=(1<<31)-1;
const FINAL_CLOCK:u64=10_000;
fn put(m:&mut Inputs,n:&str,v:u64){m.insert(n.into(),v);}
fn assign(m:&mut Inputs,p:&str,a:Word){for(i,v)in a.into_iter().enumerate(){put(m,&format!("{p}_{i}"),v);}}
fn bytes(a:Word)->Vec<u8>{a.into_iter().rev().flat_map(u64::to_be_bytes).collect()}
fn packed(data:&[u8])->Word{let mut out=[0;4];for(i,&byte)in data.iter().enumerate(){out[3-i/8]|=(byte as u64)<<(8*(7-i%8));}out}
fn evaluate(c:&Compiled,m:&Inputs)->Result<Execution>{c.evaluate(&c.source().inputs.iter().map(|v|*m.get(&v.name).unwrap_or_else(||panic!("{} missing {}",c.source().name,v.name))).collect::<Vec<_>>())}
fn find(all:&[Compiled],n:&str)->usize{all.iter().position(|c|c.source().name==n).unwrap_or_else(||panic!("Missing {n}"))}
fn cost(n:u64)->u64{3*n+n*n/512}
fn quote(a:&[u64])->Vec<u64>{
 let(g,old)=(a[0],a[1]);if a[6..10].iter().all(|&x|x==0){return vec![g,old,0]}
 let mask=(1<<26)-1;let n=((a[2]&mask)+(a[6]&mask)+31)/32;
 let out=if old<n{n&((1<<21)-1)}else{old};
 if a[2]>mask||a[3..6].iter().any(|&x|x!=0)||a[6]>mask||a[7..10].iter().any(|&x|x!=0)||n>=1<<21{return vec![0,out,1]}
 let delta=if n>old{cost(n)-cost(old)}else{0};if g<delta{vec![0,out,1]}else{vec![g-delta,out,0]}
}
fn defined(x:u64)->bool{matches!(x,0..=11|0x10..=0x1e|0x20|0x30..=0x4a|0x50..=0x9f|0xa0..=0xa4|0xf0..=0xf5|0xfa|0xfd|0xff)}
#[derive(Clone)]
struct Case{name:&'static str,form:&'static str,warm:bool,gas:u64,height:u64,old:u64,destination:Word,source:Word,length:Word,size:u64,next:u64,delegation:bool,absent:bool}
fn cases()->Vec<Case>{
 let make=|name,form,warm,old,size|Case{name,form,warm,old,size,gas:100_000,height:4,destination:[29,0,0,0],source:[3,0,0,0],length:[75,0,0,0],next:0,delegation:false,absent:false};
 let mut out=vec![
  make("empty_warm_arbitrary_offsets","empty",true,8,23),
  make("empty_cold_arbitrary_offsets","empty",false,8,64),
  make("within_warm_aligned","within",true,8,96),
  make("within_cold_partial_zero_tail","within",false,8,23),
  make("grow_warm_unaligned","grow",true,0,96),
  make("grow_cold_absent_zero_bulk","grow",false,0,0),
  make("rare_cold_original_delegation_indicator","pessimistic",false,8,23),
  make("rare_warm_offset_equal_size","pessimistic",true,8,64),
  make("rare_warm_full_width_source","pessimistic",true,8,64),
  make("rare_stack_underflow","pessimistic",false,8,64),
  make("rare_cold_access_gas","pessimistic",false,8,64),
  make("rare_warm_copy_word_gas","pessimistic",true,8,64),
  make("rare_memory_cost","pessimistic",false,0,64),
  make("rare_full_width_destination","pessimistic",true,0,64),
  make("rare_full_width_length","pessimistic",true,0,64),
  make("rare_cold_empty_next_fault","pessimistic",false,8,64),
  make("rare_minimum_gas","pessimistic",false,8,64),
 ];
 for i in [0,1]{out[i].length=[0;4];out[i].destination=[u64::MAX;4];out[i].source=[u64::MAX;4];out[i].gas=if out[i].warm{100}else{2600};}
 out[2].destination=[0;4];out[2].source=[0;4];out[2].length=[64,0,0,0];
 out[4].destination=[31,0,0,0];out[4].source=[7,0,0,0];out[4].length=[66,0,0,0];
 out[5].destination=[0;4];out[5].source=[u64::MAX;4];out[5].length=[64,0,0,0];out[5].absent=true;
 for item in &mut out[6..9]{item.next=0xfe;item.length=[32,0,0,0];}
 out[6].destination=[13,0,0,0];out[6].source=[0;4];out[6].delegation=true;
 out[7].destination=[0;4];out[7].source=[64,0,0,0];
 out[8].source=[0,1,0,0];out[8].length=[8,0,0,0];
 out[9].height=3;
 out[10].gas=2599;out[10].length=[0,1,0,0];
 out[11].gas=101;out[11].length=[32,0,0,0];
 out[12].gas=2604;out[12].next=0xfe;out[12].destination=[0;4];out[12].length=[1,0,0,0];
 out[13].destination=[0,1,0,0];out[13].length=[1,0,0,0];
 out[14].length=[0,1,0,0];
 out[15].length=[0;4];out[15].destination=[u64::MAX;4];out[15].source=[u64::MAX;4];out[15].next=0x0c;out[15].gas=2600;
 out[16].gas=99;
 out
}
fn owner(i:usize)->Owner160{Owner160{low:10_000+i as u64,middle:u64::MAX,high:100+i as u64}}
fn state(i:usize,c:&Case)->accounts::RawAccountState{accounts::RawAccountState{
 account:accounts::RealAccountFields{balance:[0;4],nonce:0,exists:!c.absent,code_hash:if c.absent{[0;4]}else if c.size==0{accounts::EMPTY_CODE_HASH}else{[i as u64+11,0,99,2]}},
 vm:accounts::VmBindings{code_owner:if c.size==0{0}else{50_000+i as u64},full_code_size:c.size,persistent_epoch:u64::MAX-i as u64}
}}
fn original_bytes(i:usize,c:&Case)->Vec<u8>{if c.delegation{let mut result=vec![0xef,1,0];result.extend([0x99;20]);result}else{(0..c.size).map(|j|(j as u8).wrapping_mul(17).wrapping_add(i as u8)).collect()}}
fn source_name(c:&Case)->String{if c.form=="pessimistic"{"opcode_EXTCODECOPY_0x3C_pessimistic".into()}else{format!("opcode_EXTCODECOPY_0x3C_{}_{}",c.form,if c.warm{"warm"}else{"cold"})}}
#[derive(Clone)]struct Visit{component:usize,inputs:Inputs,case:usize}
fn add(all:&[Compiled],visits:&mut Vec<Visit>,frames:&mut[Vec<Vec<u64>>],name:&str,inputs:Inputs,case:usize)->Outcome<Execution>{let component=find(all,name);let e=evaluate(&all[component],&inputs)?;assert!(e.admitted,"{name} case {case}: {inputs:?}");frames[component].push(e.frame.clone());visits.push(Visit{component,inputs,case});Ok(e)}
fn tally(e:&Execution,global:&mut engine_driver::Global){for t in &e.receives{*global.entry(t.clone()).or_default()-=1;}for t in &e.sends{*global.entry(t.clone()).or_default()+=1;}}
fn append_providers(all:&[Compiled],visits:&mut Vec<Visit>,frames:&mut[Vec<Vec<u64>>],global:&mut engine_driver::Global,cases:&[Case],finals:&[(u64,u64,u64)],rows:&[(u64,Word)])->Outcome<accounts::PublicAccountBoundary>{
 let records=cases.iter().enumerate().map(|(i,c)|accounts::RawAccountBoundary{owner:owner(i),initial:state(i,c),final_state:state(i,c)}).collect::<Vec<_>>();let owners=(0..cases.len()).map(owner).collect::<Vec<_>>();let mut warms=cases.iter().enumerate().filter(|(_,c)|c.warm).map(|(i,_)|owner(i)).collect::<Vec<_>>();for address in(1..=17).chain([256]){warms.push(Owner160{low:address,middle:0,high:0});}
 let admitted=accounts::from_admitted(accounts::ExecutionBoundary{run:RUN,initial_clock:0,final_clock:FINAL_CLOCK,accounts:&records},&[accounts::TransactionBoundary{transaction_scope:SCOPE,start_clock:1,final_clock:FINAL_CLOCK,warmth_owners:&owners,lifecycle_owners:&[],admitted_warm_accounts:&warms}])?;
 for(i,c)in cases.iter().enumerate(){let a=state(i,c);let o=owner(i);let mut m=Inputs::from_iter([("run",RUN),("initial_clock",0),("final_clock",FINAL_CLOCK),("owner_low_0",o.low),("owner_middle_0",o.middle),("owner_high_0",o.high),("balance_final_time_0",0),("hash_final_time_0",0),("metadata_final_time_0",finals[i].0)].map(|(k,v)|(k.into(),v)));
  for side in["initial","final"]{assign(&mut m,&format!("{side}_balance_0"),a.account.balance);assign(&mut m,&format!("{side}_code_hash_0"),a.account.code_hash);for(key,value)in[("nonce",a.account.nonce),("code_owner",a.vm.code_owner),("full_code_size",a.vm.full_code_size),("exists",u64::from(a.account.exists)),("persistent_epoch",a.vm.persistent_epoch)]{put(&mut m,&format!("{side}_{key}_0"),value);}}
  let e=add(all,visits,frames,"declare_account_fields_1",m,i)?;tally(&e,global);
  let m=Inputs::from_iter([("run",RUN),("initial_clock",1),("final_clock",FINAL_CLOCK),("transaction_scope",SCOPE),("owner_low_0",o.low),("owner_middle_0",o.middle),("owner_high_0",o.high),("initial_warm_0",u64::from(c.warm)),("final_warm_0",finals[i].2),("warm_final_time_0",finals[i].1)].map(|(k,v)|(k.into(),v)));
  let e=add(all,visits,frames,"declare_account_warmth_1",m,i)?;tally(&e,global);
 }
 let count=rows.len()as u64;let frontier=rows.last().map_or(0,|row|row.0);
 for(name,m)in[("declare_journal_head_anchor",Inputs::from_iter([("run",RUN),("initial_frontier",0),("final_frontier",frontier),("final_top",count),("capacity",count),("final_clock",FINAL_CLOCK)].map(|(k,v)|(k.into(),v)))),("declare_journal_anchor",Inputs::from_iter([("run",RUN),("final_cursor",count),("capacity",count),("final_clock",FINAL_CLOCK)].map(|(k,v)|(k.into(),v))))]{let e=add(all,visits,frames,name,m,usize::MAX)?;tally(&e,global);}
 for(i,(clock,header))in rows.iter().enumerate(){let mut m=Inputs::from_iter([("run",RUN),("cursor",i as u64),("capacity",count),("final_clock",FINAL_CLOCK),("key_0",i as u64),("final_time_0",*clock)].map(|(k,v)|(k.into(),v)));assign(&mut m,"final_header_0",*header);assign(&mut m,"final_key_0",[0;4]);assign(&mut m,"final_previous_0",[0;4]);let e=add(all,visits,frames,"declare_journal_1",m,usize::MAX)?;tally(&e,global);}
 Ok(admitted)
}
fn rejected(all:&[Compiled],frames:&[Vec<Vec<u64>>],boundary:&Boundary)->Outcome<bool>{let program=link::program(all,&frames.iter().map(|f|f.len()as u32).collect::<Vec<_>>(),boundary)?;if let Ok(proof)=program.prove(frames){assert!(!program.verify(&proof));Ok(true)}else{Ok(false)}}
fn main()->Outcome<()>{
 parallel::set_num_threads(4);parallel::init();let args=std::env::args().collect::<Vec<_>>();
 let clients:Vec<Source>=serde_json::from_str(&std::fs::read_to_string(args.get(1).map(String::as_str).unwrap_or(".local/external-code-copy-client-sources.json"))?)?;assert_eq!(clients.len(),7);
 let mut sources=clients;
 let support:Vec<Source>=serde_json::from_str(&std::fs::read_to_string("/home/codex/work/evm-message-proof-artifacts/word-chiplets/memory-resources-terminals-v3/copy-program-sources.json")?)?;sources.extend(support.into_iter().take(81));
 for path in["/home/codex/work/evm-message-proof-artifacts/word-chiplets/account-declarations-v1/account-profile-sources.json","/home/codex/work/evm-message-proof-artifacts/word-chiplets/journal-declarations-v1/journal-declaration-sources.json"]{sources.extend(serde_json::from_str::<Vec<Source>>(&std::fs::read_to_string(path)?)?);}
 let terminal:Vec<Source>=serde_json::from_str(&std::fs::read_to_string("/home/codex/work/evm-message-proof-artifacts/word-chiplets/root-message-v1/root-message-program-sources.json")?)?;sources.extend(terminal.into_iter().filter(|s|matches!(s.name.as_str(),"opcode_STOP_0x00_variant_1"|"shared_fault")));assert_eq!(sources.len(),100);
 std::fs::write(".local/external-code-copy-program-sources.json",serde_json::to_string_pretty(&sources)?)?;
 let all=word::compile_library(&serde_json::to_string(&sources)?,&BTreeMap::new())?;let cases=cases();let mut frames=vec![vec![];all.len()];let mut visits=vec![];let mut global=engine_driver::Global::new();let mut rows=vec![];let mut finals=vec![];let mut total_engine_visits=0;
 for(i,c)in cases.iter().enumerate(){
  let clock=100+i as u64*100;let frame=1000+i as u64;let executing=60_000+i as u64;let current=state(i,c);let metadata=current.metadata_payload()?;let target=owner(i);
  let base=c.gas>=100&&(4..=1024).contains(&c.height);let access=if base&&c.warm{100}else{2600};let length_active=base&&c.gas>=access;let p=access+3*(((c.length[0]&((1<<26)-1))+31)/32);
  let price_active=length_active&&c.gas>=p;let nonempty=c.length!=[0;4];let qargs=[vec![if price_active{c.gas-p}else{0},c.old],if price_active&&nonempty{c.destination.to_vec()}else{vec![0;4]},if price_active{c.length.to_vec()}else{vec![0;4]}].concat();let q=quote(&qargs);let performed=price_active&&q[2]==0;let launched=performed&&nonempty;
  assert!(c.form=="pessimistic"||performed);
  let mut m=Inputs::from_iter([("run",RUN),("frame",frame),("code",executing),("clock",clock),("pc",1),("hot",c.gas|(c.height<<32)|(c.old<<43)),("code_size",2),("address_time",0),("destination_time",0),("source_time",0),("length_time",0),("code_time",0),("storage_owner_low",333),("storage_owner_middle",444),("storage_owner_scope_flags",555|(1<<32)|(SCOPE<<33)),("storage_persistent_epoch",999),("storage_context_time",0),("account_warm_time",1),("account_warm",if base{u64::from(c.warm)}else{u64::MAX}),("account_nonce",metadata[0]),("account_code_owner",metadata[1]),("account_code_size_exists",metadata[2]),("account_persistent_epoch",metadata[3]),("account_metadata_time",0),("journal_top",rows.len()as u64),("journal_frontier",rows.last().map_or(0,|r:&(u64,Word)|r.0)),("journal_time",0),("expanded_gas",q[0]),("quote_gas_next",q[0]),("quote_extent",q[1]),("quote_failed",q[2])].map(|(k,v)|(k.into(),v)));
  if c.warm||!performed{for n in["journal_top","journal_frontier","journal_time"]{put(&mut m,n,u64::MAX);}}
  let code_word=packed(&[0x3c,c.next as u8]);assign(&mut m,"code_word",code_word);assign(&mut m,"address",[target.low,target.middle,target.high|(0xdeadbeefu64<<32),u64::MAX]);assign(&mut m,"destination",c.destination);assign(&mut m,"source",c.source);assign(&mut m,"length",c.length);
  let name=source_name(c);let component=find(&all,&name);let e=add(&all,&mut visits,&mut frames,&name,m.clone(),i)?;
  let cold=performed&&!c.warm;
  assert_eq!(e.receives.iter().filter(|t|t[0]==21).count(),usize::from(cold));
  if cold{let header=[target.low,target.middle,target.high^(14<<32),SCOPE];assert!(e.sends.contains(&vec![21,RUN,clock,rows.len()as u64+1]));rows.push((clock,header));}
  for t in e.receives.iter().chain(&e.sends).filter(|t|t[0]==0){assert!(t.iter().all(|&v|v==0));}
  let metadata_reads=e.receives.iter().filter(|t|t.len()==15&&t[0]==1&&t[1]==16).count();assert_eq!(metadata_reads,usize::from(launched));
  for t in e.receives.iter().filter(|t|t.len()==15&&t[0]==1){if t[1]==16{assert_eq!(&t[2..5],&target.limbs());assert_eq!(t[5],0);assert_eq!(t[6],2);assert_eq!(&t[11..15],&metadata);}else if t[1]==14{assert_eq!(t[5],SCOPE);assert_eq!(t[11],u64::from(c.warm));}else{panic!("unexpected KV record {t:?}")}}
  let warmth_time=e.sends.iter().find(|t|t.len()==15&&t[0]==1&&t[1]==14).map_or(1,|t|{assert_eq!(t[11],u64::from(c.warm||performed));t[10]});
  finals.push((if launched{clock}else{0},warmth_time,u64::from(c.warm||performed)));
  let mut state=engine_driver::State::new();for index in 0..8{state.insert((0,frame,index),(0,[0xabababababababab^index;4]));}
  let original=original_bytes(i,c);for(index,chunk)in original.chunks(32).enumerate(){state.insert((5,current.vm.code_owner,index as u64),(0,packed(chunk)));}
  state.insert((5,executing,0),(0,code_word));
  for t in &e.receives{if t.len()==9&&t[0]==1{state.entry((t[1],t[2],t[3])).or_insert((t[4],t[5..9].try_into().unwrap()));}}
  let mut expected=(0..8).flat_map(|index|bytes(state[&(0,frame,index)].1)).collect::<Vec<_>>();
  let valid=if launched&&c.source[1..].iter().all(|&x|x==0)&&c.source[0]<c.size{c.length[0].min(c.size-c.source[0])}else{0};
  if launched{for j in 0..c.length[0]as usize{expected[c.destination[0]as usize+j]=if j<valid as usize{original[c.source[0]as usize+j]}else{0};}}
  for call in &e.calls{let mut selected=0;for helper in 7..17{if all[helper].source().callable.as_ref().is_some_and(|x|x.name==call.callee){let h=all[helper].evaluate(&call.arguments)?;if h.admitted{assert_eq!(h.returns,call.results);frames[helper].push(h.frame);selected+=1;}}}assert_eq!(selected,1,"{} helper {}",c.name,call.callee);}
  engine_driver::apply(&e,&mut state,&mut global);
  let saved=e.sends.iter().find(|t|t[0]==7).cloned();let cursor=e.sends.iter().find(|t|t[0]==17).cloned();
  let control=if let Some(saved)=saved{let cursor=cursor.unwrap();assert_eq!(cursor[4],5);assert_eq!(cursor[9],if launched{c.length[0]}else{0});assert_eq!(cursor[10],valid);if launched{assert_eq!(cursor[5],current.vm.code_owner);assert_eq!(cursor[6],if valid>0{c.source[0]}else{c.size});}let(out,count)=engine_driver::drive(i,&all,&mut state,&mut frames,&mut global,saved,cursor)?;total_engine_visits+=count;out}else{assert!(!nonempty);e.sends.iter().find(|t|t[0]==2).unwrap().clone()};
  let rare=c.form=="pessimistic";let expected_hot=(if rare{0}else{q[0]})|((if performed{c.height-4}else{c.height})<<32)|((if performed{q[1]}else{c.old})<<43);
  assert_eq!(control[1],if rare{65536}else{c.next});assert_eq!(control[6],if performed{2}else{1});assert_eq!(control[7],expected_hot);assert_eq!((0..8).flat_map(|index|bytes(state[&(0,frame,index)].1)).collect::<Vec<_>>(),expected,"{} bytes",c.name);
  let terminal=if rare{"shared_fault"}else{"opcode_STOP_0x00_variant_1"};let input=Inputs::from_iter([("run",RUN),("frame",frame),("code",executing),("clock",control[3]),("pc",control[6]),("hot",control[7]),("code_size",2)].map(|(k,v)|(k.into(),v)));let halt=add(&all,&mut visits,&mut frames,terminal,input,i)?;tally(&halt,&mut global);
  assert_eq!(halt.sends[0][4],if rare{2}else{0});assert_eq!(halt.sends[0][5],if rare{0}else{q[0]});
  assert_eq!(component,visits.iter().find(|v|v.case==i&&all[v.component].source().name==name).unwrap().component);
 }
 let admitted=append_providers(&all,&mut visits,&mut frames,&mut global,&cases,&finals,&rows)?;
 let frontier=rows.last().unwrap().0;let count=rows.len()as u64;let mut boundary=Boundary::default();
 for(tuple,n)in &global{if *n==0||matches!(tuple[0],101|108){continue}assert!(!matches!(tuple[0],3|6|7|17|18|19|20|21|23|24),"unclosed internal copy/journal {tuple:?} {n}");assert!(!(tuple[0]==1&&((tuple.len()==15&&matches!(tuple[1],14|16))||(tuple.len()==9&&matches!(tuple[1],8|9|10)))),"unclosed account/journal {tuple:?}");assert!(matches!(tuple[0],2|16)||(tuple[0]==1&&matches!(tuple[1],0|3|4|5)),"unexpected boundary {tuple:?}");for _ in 0..n.unsigned_abs(){if *n<0{boundary.resources.sends.push(tuple.clone())}else{boundary.resources.receives.push(tuple.clone())}}}
 boundary.resources.sends.extend(admitted.resources.sends.iter().cloned());boundary.resources.sends.push(vec![108,RUN,0,frontier,count,count,FINAL_CLOCK]);
 let mut closure=global.clone();for t in &boundary.resources.sends{*closure.entry(t.clone()).or_default()+=1;}for t in &boundary.resources.receives{*closure.entry(t.clone()).or_default()-=1;}assert!(closure.values().all(|&n|n==0));
 assert!(frames[..7].iter().all(|f|!f.is_empty()));let program=link::program(&all,&frames.iter().map(|f|f.len()as u32).collect::<Vec<_>>(),&boundary)?;let proof=program.prove(&frames)?;assert!(program.verify(&proof));std::fs::write(".local/external-code-copy.proof",&proof)?;
 let mut negatives=0;let mut generated=0;
 for family in[16,14]{let mut bad=boundary.clone();let i=bad.resources.sends.iter().position(|t|t[0]==101&&t[1]==4&&t[2]==family).unwrap();bad.resources.sends.remove(i);generated+=usize::from(rejected(&all,&frames,&bad)?);negatives+=1;}
 let mut bad=boundary.clone();bad.resources.sends.retain(|t|t[0]!=108);generated+=usize::from(rejected(&all,&frames,&bad)?);negatives+=1;
 for(case,field,value)in[(6,"account_code_owner",99_999),(6,"account_code_size_exists",(1<<32)|22),(7,"source_1",1),(12,"quote_failed",0)]{let visit=visits.iter().find(|v|v.case==case&&all[v.component].source().name==source_name(&cases[case])).unwrap();let mut m=visit.inputs.clone();put(&mut m,field,value);if case==12{put(&mut m,"quote_gas_next",0);put(&mut m,"journal_top",4);put(&mut m,"journal_frontier",700);put(&mut m,"journal_time",0);}let e=evaluate(&all[visit.component],&m)?;assert!(e.admitted,"locally valid forgery {case} {field}");let mut bad=frames.clone();let index=visits.iter().filter(|v|v.component==visit.component).position(|v|v.case==case).unwrap();bad[visit.component][index]=e.frame;generated+=usize::from(rejected(&all,&bad,&boundary)?);negatives+=1;}
 for(case,field)in[(6,"launch_valid"),(6,"launch_owner"),(6,"journal_top_next"),(7,"active_journal_run"),(7,"launch_length"),(13,"performed")]{let visit=visits.iter().find(|v|v.case==case&&all[v.component].source().name==source_name(&cases[case])).unwrap();let column=all[visit.component].layout().iter().find(|w|w.name.as_deref()==Some(field)).unwrap().column as usize;let mut bad=frames.clone();let index=visits.iter().filter(|v|v.component==visit.component).position(|v|v.case==case).unwrap();bad[visit.component][index][column]^=1;generated+=usize::from(rejected(&all,&bad,&boundary)?);negatives+=1;}
 // A missing whole-copy completion and a changed completion clock must
 // not be replaced by an external/private receipt.
 {let component=find(&all,"copy_resource_slice_done");let mut bad=frames.clone();bad[component].remove(0);generated+=usize::from(rejected(&all,&bad,&boundary)?);negatives+=1;}
 {let component=find(&all,"copy_resource_resume");let column=all[component].layout().iter().find(|w|w.name.as_deref()==Some("completed_clock")).unwrap().column as usize;let mut bad=frames.clone();bad[component][0][column]^=1;generated+=usize::from(rejected(&all,&bad,&boundary)?);negatives+=1;}
 let mut guards=0;
 for(case,field,value)in[(0,"hot",99|(4<<32)|(8<<43)),(1,"hot",2600|(3<<32)|(8<<43)),(2,"length_1",1),(2,"destination_1",1),(3,"journal_time",400),(3,"journal_frontier",401),(3,"journal_top",u64::MAX),(4,"expanded_gas",u64::MAX)]{let visit=visits.iter().find(|v|v.case==case&&all[v.component].source().name==source_name(&cases[case])).unwrap();let mut m=visit.inputs.clone();put(&mut m,field,value);assert!(!evaluate(&all[visit.component],&m)?.admitted,"guard {case} {field}");guards+=1;}
 let visit=visits.iter().find(|v|v.case==6&&all[v.component].source().name.ends_with("pessimistic")).unwrap();for byte in[0,2,0xfd,0xff]{assert!(defined(byte));let mut m=visit.inputs.clone();assign(&mut m,"code_word",packed(&[0x3c,byte as u8]));assert!(!evaluate(&all[visit.component],&m)?.admitted,"defined successor {byte:#x}");guards+=1;}
 let layouts=all[..7].iter().map(Compiled::public_description).collect::<Vec<_>>();std::fs::write(".local/external-code-copy-layouts.json",serde_json::to_string_pretty(&layouts)?)?;
 let summary=serde_json::json!({"clientBodies":7,"allClientBodiesVisited":true,"connectedCases":cases.len(),"engineVisits":total_engine_visits,"actualColdUndoRowsClosed":rows.len(),"sourceCount":all.len(),"proofBytes":proof.len(),"completeProviderCopyHelperProofsAccepted":1,"freshFalseProofsGeneratedAndRejected":generated,"negativeControls":negatives,"nativeGuardsRejected":guards,"scope":"Original target metadata and warmth are actual provider-backed histories; one real journal head/triple provider chain closes; actual memory helper and copy completion/resume receipts close. Exact account/warmth facts101 and authorization108 plus initial/final control/stack/RAM/context/ROM histories remain explicit. No world/MPT or code-hash authentication, transaction admission, rollback or settlement claim."});std::fs::write(".local/external-code-copy-validation.json",serde_json::to_string_pretty(&summary)?)?;println!("{}",serde_json::to_string_pretty(&summary)?);Ok(())
}
