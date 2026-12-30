pub use rcs::{Error,ErrorPath,ErrorType,Result,K};
pub use rcs::word_chiplets;
#[path="/home/codex/work/lean-agents/word-arithmetic-migration/src/dsl/word.rs"]mod word;
use word::*;
use word_chiplets::protocol::WordProgram;
use std::collections::BTreeMap;
fn next(seed:&mut u64)->u64{*seed^=*seed<<13;*seed^=*seed>>7;*seed^=*seed<<17;*seed}
fn random_word(seed:&mut u64)->[u64;4]{std::array::from_fn(|_|next(seed))}
fn bit(a:[u64;4],index:usize)->bool{a[index/64]>>(index%64)&1!=0}
fn put(a:&mut[u64;4],index:usize,value:bool){let mask=1u64<<(index%64);a[index/64]=(a[index/64]&!mask)|if value{mask}else{0};}
fn less(a:[u64;4],b:[u64;4],signed:bool)->bool{if signed&&bit(a,255)!=bit(b,255){return bit(a,255)}for i in(0..4).rev(){if a[i]!=b[i]{return a[i]<b[i]}}false}
fn reference(op:u8,a:[u64;4],b:[u64;4])->[u64;4]{
 let flag=|p:bool|[u64::from(p),0,0,0];
 match op{
  1|3=>{let sub=op==3;let mut carry=sub;let mut out=[0;4];for i in 0..256{let x=bit(a,i);let y=bit(b,i)^sub;put(&mut out,i,x^y^carry);carry=(x&&y)||(x&&carry)||(y&&carry);}out},
  0x10=>flag(less(a,b,false)),0x11=>flag(less(b,a,false)),0x12=>flag(less(a,b,true)),0x13=>flag(less(b,a,true)),0x14=>flag(a==b),0x15=>flag(a==[0;4]),
  0x16=>std::array::from_fn(|i|a[i]&b[i]),0x17=>std::array::from_fn(|i|a[i]|b[i]),0x18=>std::array::from_fn(|i|a[i]^b[i]),0x19=>a.map(|x|!x),
  0x1a=>{if a[1..].iter().any(|&x|x!=0)||a[0]>=32{[0;4]}else{let k=a[0]as usize;[(b[3-k/8]>>(8*(7-k%8)))&255,0,0,0]}},
  0x0b=>{if a[1..].iter().any(|&x|x!=0)||a[0]>=32{return b}let high=a[0]as usize*8+7;let sign=bit(b,high);let mut out=b;for i in high+1..256{put(&mut out,i,sign)}out},
  0x1b..=0x1d=>{let sign=op==0x1d&&bit(b,255);if a[1..].iter().any(|&x|x!=0)||a[0]>=256{return[if sign{u64::MAX}else{0};4]}let amount=a[0]as usize;let mut out=[0;4];for i in 0..256{let value=if op==0x1b{if i>=amount{bit(b,i-amount)}else{false}}else{if i+amount<256{bit(b,i+amount)}else{sign}};put(&mut out,i,value)}out},
  _=>panic!("unexpected opcode {op}"),
 }
}
fn opcode(name:&str)->u8{let at=name.find("_0x").unwrap()+3;u8::from_str_radix(&name[at..at+2],16).unwrap()}
fn inputs(source:&Source,a:[u64;4],b:[u64;4])->Vec<u64>{source.inputs.iter().map(|v|{
 let name=v.name.as_str();if let Some(i)=name.strip_prefix("stack_top_"){return a[i.parse::<usize>().unwrap()]}
 if let Some(i)=name.strip_prefix("stack_lower_"){return b[i.parse::<usize>().unwrap()]}
 if let Some(i)=name.strip_prefix("code_word_"){return if i=="3"{0x5b<<56}else{0}}
 match name{"run"=>11,"frame"=>12,"code"=>13,"clock"=>100,"pc"=>0,"hot"=>(4u64<<32)|1_000_000,"code_size"=>32,"top_time"=>1,"lower_time"=>2,"code_time"=>3,_=>panic!("unexpected input {name}")}
}).collect()}
fn main()->std::result::Result<(),Box<dyn std::error::Error>>{
 parallel::set_num_threads(4);parallel::init();let mut seed=0x6d69677261746564;
 let json=std::fs::read_to_string(".local/arithmetic-sources.json")?;
 let compiled=compile_library(&json,&BTreeMap::new())?;assert_eq!(compiled.len(),34);
 let mut groups:BTreeMap<u8,Vec<usize>>=BTreeMap::new();for(i,c)in compiled.iter().enumerate(){groups.entry(opcode(&c.source().name)).or_default().push(i);}
 assert_eq!(groups.len(),17);let mut frames=vec![vec![];compiled.len()];let(mut admitted,mut rejected)=(0,0);
 for(&op,indices)in&groups{
  let count=match op{0x1b..=0x1d=>260,0x0b|0x1a=>36,_=>64};
  for k in 0..count{
   let mut a=random_word(&mut seed);let mut b=random_word(&mut seed);
   if matches!(op,0x0b|0x1a|0x1b..=0x1d){let limit=if matches!(op,0x1b..=0x1d){258}else{34};a=if k<limit{[k as u64,0,0,0]}else if k==limit{[u64::MAX,0,0,0]}else{[0,1,0,0]};}
   else{match k{0=>{a=[0;4];b=[0;4]},1=>{a=[u64::MAX;4];b=[0;4]},2=>{a=[0;4];b=[u64::MAX;4]},3=>{a=[0,0,0,1<<63];b=[0;4]},4=>{a=[0;4];b=[0,0,0,1<<63]},_=>()}}
   let expected=reference(op,a,b);let mut selected=0;
   for &i in indices{let c=&compiled[i];let execution=c.evaluate(&inputs(c.source(),a,b))?;if execution.admitted{assert_eq!(execution.outputs,expected,"{} case {k}",c.source().name);frames[i].push(execution.frame);admitted+=1;selected+=1}else{rejected+=1}}
   assert_eq!(selected,1,"opcode {op:#x} case {k} has wrong conformation coverage");
  }
 }
 assert!(frames.iter().all(|v|!v.is_empty()));
 let images=compiled.iter().map(Compiled::images).collect::<Result<Vec<_>>>()?;
 let counts=frames.iter().map(|v|v.len()as u32).collect();let program=WordProgram::new(images,counts)?;
 let proof=program.prove(&frames)?;assert!(program.verify(&proof));std::fs::write(".local/arithmetic-library.proof",&proof)?;
 let mut invalid_proofs=0;
 for(op,name)in[(0x10,"comparison_flag"),(0x14,"comparison_flag"),(0x1b,"shift_result_0"),(0x0b,"extension_retained")]{
  let ci=*groups[&op].first().unwrap();let column=compiled[ci].layout().iter().find(|w|w.name.as_deref()==Some(name)).unwrap().column as usize;
  let mut bad=frames.clone();bad[ci][0][column]^=1;assert!(!compiled[ci].check_native_relations(&bad[ci][0])?);
  match program.prove(&bad){Ok(p)=>assert!(!program.verify(&p)),Err(_)=>()};invalid_proofs+=1;
 }
 let windows=compile_library(&std::fs::read_to_string(".local/window-sources.json")?,&BTreeMap::new())?;assert_eq!(windows.len(),4);let mut window_frames=vec![vec![];4];
 for offset in 0..32{
  let first=random_word(&mut seed);let second=random_word(&mut seed);let mut bytes=vec![];
  for value in[first,second]{for limb in value.into_iter().rev(){bytes.extend(limb.to_be_bytes());}}
  let mut expected=[0;4];for i in 0..32{expected[3-i/8]|=(bytes[offset+i]as u64)<<(8*(7-i%8));}
  let input:Vec<_>=first.into_iter().chain(second).chain([offset as u64]).collect();let mut selected=0;
  for(i,c)in windows.iter().enumerate(){let result=c.evaluate(&input)?;if result.admitted{assert_eq!(result.outputs,expected,"window offset {offset}");window_frames[i].push(result.frame);selected+=1;}}
  assert_eq!(selected,1);
 }
 let window_program=WordProgram::new(windows.iter().map(Compiled::images).collect::<Result<Vec<_>>>()?,vec![8;4])?;
 let window_proof=window_program.prove(&window_frames)?;assert!(window_program.verify(&window_proof));std::fs::write(".local/word-window.proof",&window_proof)?;
 let summary=serde_json::json!({"opcodeBodies":34,"distinctOpcodes":17,"admittedReferenceCases":admitted,"rejectedOtherConformations":rejected,"completeWhirProofsAccepted":2,"forgedCompleteProofsRejected":invalid_proofs,"byteWindowOffsetsChecked":32,"byteWindowConformations":4,"arithmeticProofBytes":proof.len(),"windowProofBytes":window_proof.len(),"scope":"opcode result/reference and local chiplet proof validation; resource multiset linking/full EVM execution is separate"});
 std::fs::write(".local/arithmetic-validation.json",serde_json::to_vec_pretty(&summary)?)?;println!("{summary}");Ok(())
}
