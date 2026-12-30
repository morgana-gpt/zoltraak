extern crate rcs;
pub use rcs::{E,K,Error,ErrorPath,ErrorType,Result,word_chiplets};
#[allow(dead_code)]
#[path="/home/codex/work/lean-agents/word-netlist-importer/src/dsl/word.rs"] mod word;
fn main()->std::result::Result<(),Box<dyn std::error::Error>> {
 let sources=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-single-add.json")?,&std::collections::BTreeMap::new())?;
 let records:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(".local/single-add-baseline.json")?)?;
 let mut cases=0;let mut admitted=0;let mut semantic_rejections=0;let mut carry_rejections=0;let mut high_bit_acceptances=0;let mut projection_length_rejections=0;
 for r in records.as_array().unwrap() {
  let p=sources.iter().find(|p|p.source().name==r["name"]).unwrap();
  let input:Vec<u64>=serde_json::from_value(r["inputs"].clone())?;
  let trace:Vec<u64>=serde_json::from_value(r["source_trace"].clone())?;
  let e=p.evaluate(&input)?;
  assert_eq!(e.source_trace,trace,"source trace {}",p.source().name);
  assert_eq!(e.outputs,serde_json::from_value::<Vec<u64>>(r["outputs"].clone())?);
  assert_eq!(e.sends,serde_json::from_value::<Vec<Vec<u64>>>(r["sends"].clone())?);
  assert_eq!(e.receives,serde_json::from_value::<Vec<Vec<u64>>>(r["receives"].clone())?);
  assert_eq!(e.admitted,r["admitted"].as_bool().unwrap());
  let internal:Vec<usize>=p.layout().iter().filter(|w|w.name.is_none()).map(|w|w.column as usize).collect();
  let arithmetic=p.source().name.contains("ADD_")||p.source().name.contains("SUB_");
  assert_eq!(internal.len(),usize::from(arithmetic));
  assert_eq!(p.witness_words(),trace.len()+internal.len());
  assert_eq!(p.images()?.matrix.rows.len(),if arithmetic{73}else if p.source().name.contains("XOR_"){53}else{65});
  assert!(p.source_trace(&e.frame[..e.frame.len()-1]).is_err());
  let mut longer=e.frame.clone();longer.push(0);assert!(p.source_trace(&longer).is_err());projection_length_rejections+=2;
  if e.admitted {
   assert_eq!(p.generate(&input)?.source_trace,trace);admitted+=1;
   for column in input.len()..e.frame.len() {
    let mut changed=e.frame.clone();changed[column]^=1;assert!(!p.check_native_relations(&changed)?);
    if internal.contains(&column) {carry_rejections+=1;}else{semantic_rejections+=1;}
   }
   for &column in &internal {
    assert!(e.frame[column]<=1);
    let mut changed=e.frame.clone();changed[column]^=(1u64<<63)|2;
    assert!(p.check_native_relations(&changed)?);assert_eq!(p.source_trace(&changed)?,trace);high_bit_acceptances+=1;
   }
  }
  cases+=1;
 }
 let mut unknown=sources[0].source().clone();
 unknown.outputs[0].value=word::Expr {constant:0,terms:vec![word::Term{register:"discarded_modular_carry".to_string(),coefficient:1}]};
 assert!(unknown.compile().is_err());
 println!("canonical_cases={cases} admitted={admitted} semantic_rejections={semantic_rejections} carry_low_bit_rejections={carry_rejections} carry_high_bit_acceptances={high_bit_acceptances} projection_length_rejections={projection_length_rejections} unknown_carry_name_rejections=1");
 let transforms=word::compile_library(&std::fs::read_to_string(".local/word-dsl-transform-sources.json")?,&std::collections::BTreeMap::new())?;
 let mut shift_cases=0; let mut mask_cases=0;let mut aux_rejections=0;let mut amount_rejections=0;
 for t in transforms {
  let is_shift=t.source().name.starts_with("shift_");let is_left=t.source().name.ends_with("left");let low=t.source().name=="mask_low";
  assert_eq!(t.witness_words(),if is_shift{5}else{2});
  assert_eq!(t.images()?.matrix.rows.len(),if is_shift{8}else{2});
  for amount in 0u64..64 {
   if is_shift {
    for value in [0,1,u64::MAX,1u64<<63,0x0123456789abcdef,0xfedcba9876543210] {
     let e=t.generate(&[value,amount])?;assert_eq!(e.outputs,vec![if is_left{value<<amount}else{value>>amount}]);
     for index in 2..5 {let mut f=e.frame.clone();f[index]^=1;assert!(!t.check_native_relations(&f)?);aux_rejections+=1;}
     shift_cases+=1;
    }
   } else {
    let expected=if low {if amount==0{0}else{(1u64<<amount)-1}}else{u64::MAX>>amount};
    let e=t.generate(&[amount])?;assert_eq!(e.outputs,vec![expected]);
    let mut f=e.frame.clone();f[1]^=1;assert!(!t.check_native_relations(&f)?);aux_rejections+=1;mask_cases+=1;
   }
  }
  for amount in [64,65,u64::MAX] {let args=if is_shift{vec![123,amount]}else{vec![amount]};assert!(t.generate(&args).is_err());amount_rejections+=1;}
 }
 println!("shift_cases={shift_cases} mask_cases={mask_cases} aux_rejections={aux_rejections} amount_rejections={amount_rejections}");

 let expr=|name:&str|serde_json::json!({"constant":0,"terms":[{"register":name,"coefficient":1}]});
 let named=|name:&str|serde_json::json!({"name":name,"role":"Native diagnostic source register"});
 let description=serde_json::json!({"schemaVersion":2,"name":"modular_sequence","inputs":[named("a"),named("b"),named("c")],
  "instructions":[
   {"results":[named("x")],"operation":{"add64":{"left":expr("a"),"right":expr("b"),"carryOut":null}}},
   {"results":[named("y")],"operation":{"sub64":{"left":expr("x"),"right":expr("c"),"borrowOut":null}}},
   {"results":[named("low"),named("high")],"operation":{"addChain":{"left":[expr("y"),expr("a")],"right":[expr("b"),expr("c")],"subtract":false}}}],
  "assertions":[],"outputs":[{"name":"x","role":"First result","value":expr("x")},{"name":"y","role":"Second result","value":expr("y")},{"name":"low","role":"Chain low limb","value":expr("low")},{"name":"high","role":"Chain high limb","value":expr("high")}],
  "sends":[],"receives":[],"calls":[],"returns":[]});
 let modular:word::Source=serde_json::from_value(description)?;let modular=modular.compile()?;
 assert_eq!(modular.witness_words(),10);assert_eq!(modular.images()?.matrix.rows.len(),20);
 let mut sequences=0;let mut sequence_high_acceptances=0;
 for [a,b,c] in [[0,0,0],[u64::MAX,1,0],[0,1,u64::MAX],[u64::MAX,u64::MAX,u64::MAX],[1,0,1],[1u64<<63,1u64<<63,1]] {
  let x=a.wrapping_add(b);let y=x.wrapping_sub(c);let sum=u128::from(y)+u128::from(b);let low=sum as u64;let high=(u128::from(a)+u128::from(c)+(sum>>64)) as u64;
  let e=modular.generate(&[a,b,c])?;assert_eq!(e.source_trace,vec![a,b,c,x,y,low,high]);assert_eq!(e.outputs,vec![x,y,low,high]);
  for column in modular.layout().iter().filter(|w|w.name.is_none()).map(|w|w.column as usize) {
   let mut changed=e.frame.clone();changed[column]^=2;assert!(modular.check_native_relations(&changed)?);assert_eq!(modular.source_trace(&changed)?,e.source_trace);sequence_high_acceptances+=1;
  }
  sequences+=1;
 }
 println!("modular_sequences={sequences} sequence_high_bit_acceptances={sequence_high_acceptances}");
 Ok(())
}
