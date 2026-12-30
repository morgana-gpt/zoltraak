pub use rcs::{Error,ErrorPath,ErrorType,Result,K};
pub use rcs::word_chiplets;
#[path="/home/codex/work/lean-agents/word-arithmetic-migration/src/dsl/word.rs"]mod word;
use word::*;
use word_chiplets::protocol::WordProgram;
fn named(name:&str)->NamedWord{NamedWord{name:name.into(),role:name.into()}}
fn w(name:&str)->Expr{Expr{constant:0,terms:vec![Term{register:name.into(),coefficient:1}]}}
fn source(name:&str,inputs:Vec<NamedWord>,operation:Operation)->Source{Source{schema_version:2,name:name.into(),inputs,instructions:vec![Instruction{results:vec![named("flag")],operation}],assertions:vec![],outputs:vec![NamedOutput{name:"flag".into(),role:"Canonical Boolean result".into(),value:w("flag")}],sends:vec![],receives:vec![],calls:vec![],returns:vec![]}}
fn comparison(limbs:usize)->Source{source(&format!("less_{limbs}"),(0..limbs).map(|i|named(&format!("left_{i}"))).chain((0..limbs).map(|i|named(&format!("right_{i}")))).collect(),Operation::LessThan{left:(0..limbs).map(|i|w(&format!("left_{i}"))).collect(),right:(0..limbs).map(|i|w(&format!("right_{i}"))).collect()})}
fn step(seed:&mut u64)->u64{*seed^=*seed<<13;*seed^=*seed>>7;*seed^=*seed<<17;*seed}
fn main()->std::result::Result<(),Box<dyn std::error::Error>>{
 parallel::set_num_threads(4);parallel::init();let mut seed=0x7363616c61725f32;
 let sources=[source("is_zero",vec![named("value")],Operation::IsZero64{value:w("value")}),comparison(1),comparison(4)];
 let compiled=sources.iter().map(Source::compile).collect::<Result<Vec<_>>>()?;
 assert_eq!(compiled[0].chiplets().len(),2);assert_eq!(compiled[0].witness_words(),3);
 assert_eq!(compiled[1].chiplets().len(),2);assert_eq!(compiled[1].witness_words(),4);
 assert_eq!(compiled[2].chiplets().len(),5);assert_eq!(compiled[2].witness_words(),13);
 let mut positive=0;let mut negative=0;
 for count in [1usize,3,64,65]{
  let mut frames=vec![vec![];3];
  for (ci,component)in compiled.iter().enumerate(){for i in 0..count{
   let inputs=if ci==0{vec![if i%3==0{0}else{step(&mut seed)}]}else{let limbs=if ci==1{1}else{4};let mut input:Vec<_>=(0..2*limbs).map(|_|step(&mut seed)).collect();if i%3==0{for j in 0..limbs{input[limbs+j]=input[j];}}input};
   let execution=component.generate(&inputs)?;
   let expected=if ci==0{u64::from(inputs[0]==0)}else{let n=inputs.len()/2;let mut relation=0;for j in(0..n).rev(){if inputs[j]!=inputs[n+j]{relation=u64::from(inputs[j]<inputs[n+j]);break;}}relation};
   assert_eq!(execution.outputs,vec![expected]);assert_eq!(execution.source_trace.len(),inputs.len()+1);
   let mut forged=execution.frame.clone();forged[inputs.len()]^=1u64<<40;
   assert!(!component.check_native_relations(&forged)?);negative+=1;
   frames[ci].push(execution.frame);
  }}
  let images=compiled.iter().map(Compiled::images).collect::<Result<Vec<_>>>()?;
  let program=WordProgram::new(images,vec![count as u32;3])?;
  let proof=program.prove(&frames)?;assert!(program.verify(&proof));positive+=1;
  for(ci,component)in compiled.iter().enumerate(){
   let mut forged=frames.clone();let column=component.source().inputs.len();forged[ci][0][column]^=1;
   match program.prove(&forged){Ok(proof)=>assert!(!program.verify(&proof)),Err(_)=>()};negative+=1;
  }
 }
 println!("{positive} complete WHIR proofs accepted; {negative} canonical-flag/native and full-proof forgery controls rejected. IsZero64 uses two FieldMul calls and one hidden inverse; four-limb comparison uses four Add calls, one Boolean FieldMul and four hidden differences.");
 std::fs::write(".local/scalar-sources.json",serde_json::to_vec_pretty(&sources)?)?;
 Ok(())
}
