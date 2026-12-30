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
 let corpus:Value=serde_json::from_reader(std::fs::File::open(".local/legacy-cases-375.json")?)?;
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
 let mut packed_cases=0;
 let mut packed_admitted=0;
 let mut packed_changed=0;
 let mut packed_frames=Vec::new();
 for c in compiled.iter().filter(|c|c.source.name!="memory_grow") {
  let packed=word_circuit::packed::PackedArithmetic::compile(&c.source)?;
  let adds=packed.chiplets().iter().filter(|call|matches!(call.signature,S::AddCarry64(_))).count();
  let ands=packed.chiplets().iter().filter(|call|matches!(call.signature,S::And64)).count();
  assert_eq!((adds,ands),(11,4));
  assert!(packed.images(|_|panic!("pending Window must reject binding")).is_err());
  for case in corpus["cases"].as_array().unwrap().iter().filter(|case|case["name"]==c.source.name) {
   let original:Vec<u64>=serde_json::from_value(case["inputs"].clone())?;
   let raw=packed.evaluate(&original)?;
   assert_eq!(raw.source_outputs,serde_json::from_value::<Vec<u64>>(case["outputs"].clone())?);
   let mut input=original.clone();input[24]&=(1u64<<21)-1;
   let execution=packed.evaluate(&input)?;
   let baseline=c.evaluate(&input)?;
   assert_eq!(execution.source_outputs,baseline.outputs);
   assert_eq!(execution.source_admitted,baseline.admitted);
   assert!(execution.context_canonical);
   assert_eq!(execution.admitted,baseline.admitted);
   assert_eq!(packed.check_native_relations(&execution.frame)?,execution.admitted);
   packed_cases+=1;
   if execution.admitted {
    packed_admitted+=1;
    let generated=packed.generate(&input)?;
    assert_eq!(generated.frame.len(),36);
    let decoded=packed.decode(&generated.frame)?;
    for i in 0..25 {if i!=23 {assert_eq!(decoded.inputs[i],input[i]);}}
    assert_eq!(decoded.source_results,baseline.frame[25..50]);
    assert_eq!(decoded.outputs,baseline.outputs);
    let canonical=|tuples:&Vec<Vec<u64>>|->std::result::Result<Vec<Vec<u64>>,Box<dyn std::error::Error>>{
     tuples.iter().map(|tuple|if tuple[0]==2 {
      let control=rcs::programs::evm::control::ExecutionControl {dispatch:tuple[1],run:tuple[2],clock:tuple[3],frame:tuple[4],code:tuple[5],pc:tuple[6],gas:tuple[7].try_into()?,height:tuple[8].try_into()?,code_size:tuple[9],memory_words:tuple[10].try_into()?};
      Ok(control.to_tuple()?)
     }else{Ok(tuple.clone())}).collect()
    };
    assert_eq!(execution.sends,canonical(&baseline.sends)?);
    assert_eq!(execution.receives,canonical(&baseline.receives)?);
    for index in 22..36 {let mut altered=execution.frame.clone();altered[index]^=1;assert!(!packed.check_native_relations(&altered)?);packed_changed+=1;}
    let mut noncanonical=input.clone();noncanonical[24]=1u64<<21;
    assert!(!packed.evaluate(&noncanonical)?.context_canonical);
    assert!(packed.generate(&noncanonical).is_err());
   }
  }
  let mut changed=c.source.clone();changed.circuit.outputs.swap(0,1);
  assert!(word_circuit::packed::PackedArithmetic::compile(&changed).is_err());
  packed_frames.push(json!({"name":c.source.name,"words":36,"addCarry64":adds,"and64":ands,"pendingWindow":1,"image_words":packed.chiplets().iter().map(|call|call.ports.len()).sum::<usize>()}));
 }
 println!("{}",json!({"packed_canonical_cases":packed_cases,"packed_admitted_cases":packed_admitted,"packed_changed_result_rejections":packed_changed,"packed_components":packed_frames}));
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
