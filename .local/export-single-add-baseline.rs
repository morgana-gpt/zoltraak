extern crate rcs;
pub use rcs::{E,K,Error,ErrorPath,ErrorType,Result,word_chiplets};
#[allow(dead_code)]
#[path="/home/codex/work/lean-agents/word-netlist-importer/.local/source-four-boundary.rs"] mod word;
fn main()->std::result::Result<(),Box<dyn std::error::Error>> {
 let sources=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-four-boundary.json")?,&std::collections::BTreeMap::new())?;
 let corpus:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(".local/legacy-cases-375.json")?)?;
 let mut records=Vec::new();
 for p in sources.iter().filter(|p|p.source().name.starts_with("opcode_")) {
  let name=&p.source().name;
  let case_name=if name.contains("ADD_")||name.contains("SUB_"){name.as_str()}else{"opcode_ADD_0x01_variant_1"};
  for case in corpus["cases"].as_array().unwrap().iter().filter(|c|c["name"]==case_name) {
   let mut raw:Vec<u64>=serde_json::from_value(case["inputs"].clone())?;
   raw[5]&=u32::MAX as u64;raw[6]&=2047;raw[24]&=(1<<21)-1;
   let mut input=raw[..5].to_vec();input.push(raw[5]|(raw[6]<<32)|(raw[24]<<43));input.push(raw[7]);input.extend_from_slice(&raw[8..23]);
   let e=p.evaluate(&input)?;
   records.push(serde_json::json!({"name":name,"inputs":input,"source_trace":e.frame,"outputs":e.outputs,"sends":e.sends,"receives":e.receives,"admitted":e.admitted}));
  }
 }
 std::fs::write(".local/single-add-baseline.json",serde_json::to_vec(&records)?)?;
 println!("baseline records={}",records.len());Ok(())
}
