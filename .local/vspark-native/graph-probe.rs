use rcs::{E,verifier::{Program,Profile,View},recursive_tensor::{Contents,Patch}};
use serde_json::json;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let source=rcs::Program::from_json(&std::fs::read_to_string(".local/vspark-native/product-3/program.json")?)?;
 let key=Program::from_rcs(&source,Profile::default())?;
 let id=key.components.iter().position(|c|c.mul256).ok_or("missing Mul metadata")?;
 assert_eq!(key.components[id].view,View::Word);
 let (dag,root)=key.matrices.description();
 let genuine=Program::from_graph(key.shape.clone(),dag.clone(),root)?;
 let bits=Program::from_rcs_bits(&source,Profile::default())?;
 assert_eq!(bits.components[id].view,View::Word);
 assert!(bits.components[id].mul256&&bits.components[id].boolean_words.is_none());
 let mut results=vec![json!({"case":"genuine18-word-native-graph","accepted":true}),json!({"case":"bit-view-compiler-retains-native-words","accepted":true})];
 for mode in ["omit-operand-port","change-operand-wire","change-component-id"]{
  let mut d=dag.clone();let axes=d.axis_bits(root)?.to_vec();
  let Contents::Sum(mut patches)=d.definition(root)?.contents.clone()else{return Err("root not sum".into())};
  let word=if mode=="change-component-id"{1}else{2};
  let index=patches.iter().position(|p|p.offsets[0]==7&&p.offsets[1]==word&&p.offsets[4]==id).ok_or("missing canonical port patch")?;
  if mode=="omit-operand-port"{patches.remove(index);}else{
   let local=d.axis_bits(patches[index].tensor)?.to_vec();
   let one=d.scalar(if mode=="change-component-id"{E::new((id as u64)^3,0)}else{E::ONE});
   let source=if mode=="change-component-id"{1}else{2};
   patches[index].tensor=d.tensor(local,vec![Patch::new(one,vec![0,0,0,source,0])])?;
  }
  let changed=d.tensor(axes,patches)?;
  let err=Program::from_graph(key.shape.clone(),d,changed).err().ok_or("changed native graph accepted")?;
  results.push(json!({"case":mode,"accepted":false,"error":err.to_string()}));
 }
 std::fs::write(".local/vspark-native/graph-key.json",serde_json::to_vec(&genuine)?)?;
 std::fs::write(".local/vspark-native/graph-report.json",serde_json::to_vec_pretty(&results)?)?;
 println!("{}",serde_json::to_string_pretty(&results)?);Ok(())
}
