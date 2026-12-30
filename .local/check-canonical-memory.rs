extern crate rcs;
pub use rcs::{E,K,Error,ErrorPath,ErrorType,Result,word_chiplets};
#[allow(dead_code)]
#[path="/home/codex/work/lean-agents/word-netlist-importer/src/dsl/word.rs"] mod word;
#[allow(dead_code)]
#[path="/home/codex/work/lean-agents/word-netlist-importer/src/programs/evm/word_circuit.rs"] mod baseline;
fn main()->std::result::Result<(),Box<dyn std::error::Error>> {
 let text=std::fs::read_to_string(".local/word-dsl-v2-memory.json")?;
 let programs=word::compile_library(&text,&std::collections::BTreeMap::new())?;
 let p=programs.iter().find(|p|p.source().name=="memory_grow").unwrap();
 assert_eq!(p.witness_words(),25); assert_eq!(p.chiplets().len(),24);
 let images=p.images()?; assert_eq!(images.matrix.rows.len(),82);
 let old=baseline::compile(&std::fs::read_to_string("/home/codex/work/lean-agents/word-chiplet-dsl/.local/word-arithmetic.json")?)?;
 let reference=old.iter().find(|p|p.source.name=="memory_grow").unwrap();
 let corpus:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(".local/legacy-cases-375.json")?)?;
 let mut baseline_cases=0;
 for case in corpus["cases"].as_array().unwrap().iter().filter(|c|c["name"]=="memory_grow") {
  let inputs:Vec<u64>=serde_json::from_value(case["inputs"].clone())?;
  let actual=p.evaluate(&inputs)?;let expected=reference.evaluate(&inputs)?;
  assert_eq!(actual.admitted,expected.admitted,"baseline admission");
  if actual.admitted {assert_eq!(actual.outputs,expected.outputs[..2]);}
  baseline_cases+=1;
 }
 let mut cases=0;let mut accepted=0;let mut mutations=0;
 for gas in [0,1,3,4,1000,(1u64<<32)-1,1u64<<32] {
  for old in [0,1,2,1024,1_482_142,(1<<21)-1,1<<21] {
   for offset in [0,1,31,32,33,(1<<26)-1,1<<26] {
    for count in [0,1,31,32,33,(1<<26)-1,1<<26] {
     let inputs=vec![gas,old,offset,0,0,0,count,0,0,0];
     let required=(offset+count+31)/32;
     let cost=|w:u64|->u128{3*u128::from(w)+u128::from(w)*u128::from(w)/512};
     let expected=gas<1<<32 && old<1<<21 && offset<1<<26 && count<1<<26 && count>0 && required<1<<21 && required>old && cost(required)-cost(old)<=u128::from(gas);
     let actual=p.evaluate(&inputs)?;assert_eq!(actual.admitted,expected,"gas={gas} old={old} offset={offset} count={count}");
     assert_eq!(p.generate(&inputs).is_ok(),expected);
     if expected {accepted+=1; assert_eq!(actual.outputs,vec![gas-(cost(required)-cost(old)) as u64,required]);
      for index in 10..25 {let mut f=actual.frame.clone();f[index]^=1;assert!(!p.check_native_relations(&f)?);mutations+=1;}
     }
     cases+=1;
    }
   }
  }
 }
 for limb in [3,4,5,7,8,9] {let mut inputs=vec![1000,0,0,0,0,0,1,0,0,0]; inputs[limb]=1;assert!(!p.evaluate(&inputs)?.admitted);}
 println!("baseline_cases={baseline_cases} structured_cases={cases} admitted={accepted} changed_result_rejections={mutations} high_limb_rejections=6 words={} calls={} images={}",p.witness_words(),p.chiplets().len(),images.matrix.rows.len());
 Ok(())
}
