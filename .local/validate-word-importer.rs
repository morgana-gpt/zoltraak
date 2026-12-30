extern crate rcs;
pub use rcs::{E,K,Error,ErrorPath,ErrorType,Result,word_chiplets};
#[allow(dead_code)]
#[path="/home/codex/work/lean-agents/word-netlist-importer/src/programs/evm/word_circuit.rs"]
mod word_circuit;
use serde_json::{Value,json};
use word_circuit::SignatureDescriptor as S;
fn pins(words:&[u64],v:&Value)->bool {v.as_array().unwrap().iter().all(|p| {let p=p.as_u64().unwrap() as usize; words[p/64]>>(p%64)&1==0})}
fn main()->std::result::Result<(),Box<dyn std::error::Error>> {
 let text=std::fs::read_to_string("/home/codex/work/lean-agents/word-chiplet-dsl/.local/word-arithmetic.json")?;
 let raw:Value=serde_json::from_str(&text)?;
 let compiled=word_circuit::compile(&text)?;
 let corpus:Value=serde_json::from_reader(std::fs::File::open(".local/legacy-cases.json")?)?;
 for c in &compiled {
  let old=corpus["abis"].as_array().unwrap().iter().find(|a|a["name"]==c.source.name).unwrap();
  let fresh=serde_json::to_value(&c.source)?;
  for field in ["name","zeroInputs","zeroOutputs","sends","receives","calls","returns"] {assert_eq!(old[field],fresh[field],"{} {}",c.source.name,field)}
  assert_eq!(old["circuit"]["inputBits"].as_u64().unwrap() as usize,c.source.circuit.input_words*64);
  assert_eq!(old["circuit"]["outputs"].as_array().unwrap().len(),c.source.circuit.outputs.len()*64);
 }
 let mut admitted=0;
 let mut damaged=0;
 for case in corpus["cases"].as_array().unwrap() {
  let name=case["name"].as_str().unwrap();
  let c=compiled.iter().find(|c|c.source.name==name).unwrap();
  let input:Vec<u64>=serde_json::from_value(case["inputs"].clone())?;
  let expected:Vec<u64>=serde_json::from_value(case["outputs"].clone())?;
  let execution=c.evaluate(&input)?;
  assert_eq!(execution.outputs,expected,"{name}");
  let old=corpus["abis"].as_array().unwrap().iter().find(|a|a["name"]==name).unwrap();
  let accepted=pins(&input,&old["zeroInputs"])&&pins(&expected,&old["zeroOutputs"]);
  assert_eq!(execution.admitted,accepted);
  assert_eq!(c.check_native_relations(&execution.frame)?,accepted,"relation oracle {name}");
  assert_eq!(c.generate(&input).is_ok(),accepted);
  if accepted {
   admitted+=1;
   let mut frame=execution.frame.clone();
   frame[c.source.circuit.input_words]^=1;
   assert!(!c.check_native_relations(&frame)?);
   damaged+=1;
  }
 }
 let mut negative=0;
 let mut reject=|value:Value| {assert!(word_circuit::compile(&value.to_string()).is_err(),"malformed value accepted: {value}");negative+=1;};
 let mut v=raw.clone();v[0]["unknown"]=json!(0);reject(v);
 let mut v=raw.clone();v[0]["schemaVersion"]=json!(2);reject(v);
 let mut v=raw.clone();v[0]["circuit"]["inputWords"]=json!(0);reject(v);
 let mut v=raw.clone();v[0]["circuit"]["instructions"][0]["resultStart"]=json!(1);reject(v);
 let mut v=raw.clone();v[0]["circuit"]["instructions"][0]["operation"]["addChain"]["left"][0]=json!({"result":{"word":0}});reject(v);
 let mut v=raw.clone();v[0]["circuit"]["instructions"][0]["operation"]["addChain"]["left"][0]=json!({"input":{"word":999}});reject(v);
 let mut v=raw.clone();v[0]["circuit"]["instructions"][0]["operation"]["addChain"]["left"][0]=json!({"constant":{"value":-1}});reject(v);
 let mut v=raw.clone();v[0]["circuit"]["instructions"][0]["operation"]["addChain"]["left"][0]=json!({"input":{"word":0,"unknown":0}});reject(v);
 let mut v=raw.clone();v[0]["circuit"]["instructions"][1]["operation"]["add"]["width"]=json!(0);reject(v);
 let mut v=raw.clone();v[0]["circuit"]["instructions"][0]["operation"]["addChain"]["right"].as_array_mut().unwrap().pop();reject(v);
 let mut v=raw.clone();v[0]["circuit"]["instructions"][0]["operation"]=json!({"notAWordOperation":{}});reject(v);
 let mut v=raw.clone();v[0]["zeroInputs"]=json!([5,5]);reject(v);
 let mut v=raw.clone();v[0]["zeroOutputs"]=json!([100000]);reject(v);
 let mut v=raw.clone();v[0]["calls"]=json!([{"callee":"missing","arguments":[],"results":[]}]);reject(v);
 let mut v=raw.clone();v[0]["receives"][0][0]=json!({"input":{"word":999}});reject(v);
 let mut v=raw.clone();v[0]["returns"]=json!(999);reject(v);
 let mut v=raw.clone();v[0]["circuit"]["outputs"][12]=json!({"constant":{"value":5}});reject(v);
 let mut v=raw.clone();v[0]["sends"][3][4]["select"]["selector"]=json!(999);reject(v);
 let report:Vec<_>=compiled.iter().map(|c|{
  let mut counts=std::collections::BTreeMap::<&str,usize>::new();
  for call in &c.chiplets {*counts.entry(match call.signature {S::And64=>"and64",S::FieldMul64=>"fieldMul64",S::AddCarry64(_)=>"addCarry64",S::NarrowMul21=>"narrowMul21",S::PendingWindow{..}=>"pendingWindow",S::PendingIntegerProduct{..}=>"pendingInteger"}).or_default()+=1;}
  let image=c.images(|s|Ok(word_chiplets::tiling::ChipletId(match s {S::FieldMul64=>0,S::And64=>1,S::AddCarry64(_)=>2,S::NarrowMul21=>3,_=>panic!("pending called binder")})));
  assert_eq!(image.is_ok(),!c.chiplets.iter().any(|x|x.signature.pending_proof_lowering()));
  json!({"name":c.source.name,"frame_words":c.witness_words,"calls":counts,"images_bindable":image.is_ok(),"public_description_words":c.public_description()["witnessWords"]})
 }).collect();
 println!("{}",json!({"legacy_output_comparisons":corpus["cases"].as_array().unwrap().len(),"admitted_cases":admitted,"changed_frame_rejections":damaged,"malformed_description_rejections":negative,"components":report}));
 Ok(())
}
