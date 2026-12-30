extern crate rcs;
pub use rcs::{E,K,Error,ErrorPath,ErrorType,Result,word_chiplets};
#[allow(dead_code)]
#[path="/home/codex/work/lean-agents/word-netlist-importer/src/dsl/word.rs"]
mod word;
#[allow(dead_code)]
#[path="/home/codex/work/lean-agents/word-netlist-importer/src/programs/evm/word_circuit.rs"]
mod baseline;
fn main()->std::result::Result<(),Box<dyn std::error::Error>>{
 let text=std::fs::read_to_string(".local/word-dsl-v2.json")?;
 let programs=word::compile_library(&text,&std::collections::BTreeMap::new())?;

 let legacy=baseline::compile(&std::fs::read_to_string("/home/codex/work/lean-agents/word-chiplet-dsl/.local/word-arithmetic.json")?)?;
 let corpus:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(".local/legacy-cases-375.json")?)?;
 let mut cases=0; let mut admitted=0; let mut mutations=0;
 for p in programs {
  let old=legacy.iter().find(|p0|p0.source.name==p.source().name).unwrap();
  let reference=baseline::packed::PackedArithmetic::compile(&old.source)?;
  let images=p.images()?;assert_eq!(images.invocations.len(),16);
  for case in corpus["cases"].as_array().unwrap().iter().filter(|c|c["name"]==p.source().name) {
   let mut original:Vec<u64>=serde_json::from_value(case["inputs"].clone())?;
   original[5]&=u32::MAX as u64; original[6]&=2047; original[24]&=(1<<21)-1;
   let expected=reference.evaluate(&original)?;
   let mut input=original[..5].to_vec();
   input.push(original[5]|(original[6]<<32)|(original[24]<<43)); input.push(original[7]);
   input.extend_from_slice(&original[8..23]);
   let actual=p.evaluate(&input)?;
   if expected.admitted {assert_eq!(actual.frame,expected.frame,"frame {}",p.source().name);}
   assert_eq!(actual.outputs,expected.source_outputs[..4],"outputs");
   if expected.admitted {assert_eq!(actual.sends,expected.sends,"sends");assert_eq!(actual.receives,expected.receives,"receives");}
   assert_eq!(actual.admitted,expected.admitted,"admission");
   assert_eq!(p.generate(&input).is_ok(),expected.admitted);
   cases+=1;
   if actual.admitted {admitted+=1;
    for j in input.len()..actual.frame.len() {let mut changed=actual.frame.clone();changed[j]^=1;assert!(!p.check_native_relations(&changed)?);mutations+=1;}
   }
  }
  println!("{} {} {}",p.source().name,p.witness_words(),p.chiplets().len());
 }
 println!("cases={cases} admitted={admitted} changed-result-rejections={mutations}");
 Ok(())
}
