extern crate rcs;
pub use rcs::{E,K,Error,ErrorPath,ErrorType,Result,word_chiplets};
#[allow(dead_code)]
#[path="/home/codex/work/lean-agents/word-netlist-importer/src/dsl/word.rs"] mod word;
fn main()->std::result::Result<(),Box<dyn std::error::Error>> {
 let programs=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-binary.json")?,&std::collections::BTreeMap::new())?;
 let retained=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-memory.json")?,&std::collections::BTreeMap::new())?;
 let add=retained.iter().find(|p|p.source().name=="opcode_ADD_0x01_variant_1").unwrap();
 let corpus:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(".local/legacy-cases-375.json")?)?;
 let mut old_cases=0;let mut logic_cases=0;let mut logic_admitted=0;let mut changed_result_rejections=0;
 for p in programs.iter().filter(|p|p.source().name.starts_with("opcode_")) {
  let name=p.source().name.as_str();
  let arithmetic=name.contains("ADD_")||name.contains("SUB_");
  let xor=name.contains("XOR_");
  let opcode=if name.contains("AND_"){0x16}else if name.contains("OR_")&&!xor{0x17}else{0x18};
  let images=p.images()?;
  assert_eq!(p.witness_words(),if xor{32}else{36});
  assert_eq!(images.matrix.rows.len(),if arithmetic{62}else if xor{46}else{58});
  let c_name=if arithmetic{name}else{"opcode_ADD_0x01_variant_1"};
  for case in corpus["cases"].as_array().unwrap().iter().filter(|c|c["name"]==c_name) {
   let mut original:Vec<u64>=serde_json::from_value(case["inputs"].clone())?;
   original[5]&=u32::MAX as u64;original[6]&=2047;original[24]&=(1<<21)-1;
   let mut inputs=original[..5].to_vec();inputs.push(original[5]|(original[6]<<32)|(original[24]<<43));inputs.push(original[7]);inputs.extend_from_slice(&original[8..23]);
   let actual=p.evaluate(&inputs)?;
   let reference=if arithmetic {retained.iter().find(|r|r.source().name==name).unwrap()}else{add};
   let expected=reference.evaluate(&inputs)?;
   assert_eq!(actual.admitted,expected.admitted,"admission {name}");
   assert_eq!(p.generate(&inputs).is_ok(),expected.admitted);
   if arithmetic {
    assert_eq!(actual.frame,expected.frame);assert_eq!(actual.outputs,expected.outputs);assert_eq!(actual.sends,expected.sends);assert_eq!(actual.receives,expected.receives);old_cases+=1;
   } else {
    let result:Vec<u64>=(0..4).map(|i|if opcode==0x16 {inputs[11+i]&inputs[15+i]}else if opcode==0x17 {inputs[11+i]|inputs[15+i]}else{inputs[11+i]^inputs[15+i]}).collect();
    assert_eq!(actual.outputs,result,"output {name}");
    let common_start=if xor{22}else{26};assert_eq!(actual.frame[common_start..],expected.frame[26..],"common witness {name}");
    let mut expected_receives=expected.receives.clone();expected_receives[0][1]=opcode;
    assert_eq!(actual.receives,expected_receives,"resource input {name}");
    let mut expected_sends=expected.sends.clone();expected_sends[2][5..9].copy_from_slice(&result);
    assert_eq!(actual.sends,expected_sends,"resource output {name}");
    if expected.admitted {logic_admitted+=1;for index in 22..actual.frame.len() {let mut f=actual.frame.clone();f[index]^=1;assert!(!p.check_native_relations(&f)?);changed_result_rejections+=1;}}
    logic_cases+=1;
   }
  }
  println!("{name}: primary={} calls={} images={}",p.witness_words(),p.chiplets().len(),images.matrix.rows.len());
 }
 println!("retained_arithmetic_cases={old_cases} logic_cases={logic_cases} admitted_logic={logic_admitted} changed_result_rejections={changed_result_rejections}");
 Ok(())
}
