use rcs::{Component,description::{Relation,WordSource},programs::evm::{circuit,message_plan,trie_nodes,trie_leaf}};
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
fn hash(value:&impl serde::Serialize)->String {keccak256::hash(&serde_json::to_vec(value).unwrap()).iter().map(|byte|format!("{byte:02x}")).collect()}
fn columns(component:&Component)->BTreeSet<u32>{
 let mut used=BTreeSet::new();
 if let Some(rows)=component.local_r1cs(){for form in rows.left.iter().chain(&rows.right).chain(&rows.add){used.extend(form.terms.iter().map(|bit|bit/64));}}
 let field=match &component.relation{Relation::FieldR1cs{rows}=>Some((rows,0)),Relation::MixedR1cs{rows,boolean_words,..}=>Some((rows,*boolean_words)),_=>None};
 if let Some((rows,prefix))=field{for form in rows.iter().flatten(){for &(col,_)in &form.terms{used.insert(if col<prefix*64{col/64}else{prefix+col-prefix*64});}}}
 for block in &component.subcircuits{used.extend(block.first_word..block.first_word+(1<<block.log_words));}
 for word in component.left.iter().chain(&component.right).flatten(){match word{WordSource::Witness(col)=>{used.insert(*col);},WordSource::Affine(bits)=>{for bit in bits{used.extend(bit.terms.iter().map(|wire|wire/64));}},_=>()}}
 used
}
fn projected(mut component:Component)->(Component,Vec<u32>,usize){
 let before=columns(&component);let left=std::mem::take(&mut component.left);let mut words=0;
 component.left=left.into_iter().filter(|tuple|{
  if tuple.len()==9&&matches!(tuple.first(),Some(WordSource::Constant(1))){if let Some(index)=component.right.iter().position(|other|other==tuple){component.right.remove(index);words+=18;return false;}}
  true
 }).collect();
 let after=columns(&component);let free:Vec<_>=before.difference(&after).copied().collect();
 if !free.is_empty(){
  assert!(component.subcircuits.is_empty());
  let map=|col:u32|col-free.partition_point(|&removed|removed<col)as u32;
  let bit=|index:u32|64*map(index/64)+index%64;
  let Relation::R1cs{constraints}= &mut component.relation else{panic!("unexpected changed nonboolean component")};
  for form in constraints.left.iter_mut().chain(&mut constraints.right).chain(&mut constraints.add){for index in &mut form.terms{*index=bit(*index);}}
  for word in component.left.iter_mut().chain(&mut component.right).flatten(){match word{WordSource::Witness(col)=>*col=map(*col),WordSource::Affine(bits)=>for form in bits{for index in &mut form.terms{*index=bit(*index)}},_=>()}}
  component.witness_words-=free.len()as u32;
 }
 (component,free,words)
}
fn metric(component:&Component)->Value{
 let(rows,terms)=component.local_r1cs().map_or((0,0),|rows|(rows.left.len(),rows.left.iter().chain(&rows.right).chain(&rows.add).map(|form|form.terms.len()+usize::from(form.constant)).sum::<usize>()));
 let native=match &component.relation{Relation::FieldR1cs{rows}|Relation::MixedR1cs{rows,..}=>rows.len(),_=>0};
 json!({"words":component.witness_words,"rows":rows,"terms":terms,"native_rows":native,"port_words":component.left.iter().chain(&component.right).map(Vec::len).sum::<usize>(),"sends":component.left.len(),"receives":component.right.len()})
}
fn projected_frames(frames:Vec<Vec<Vec<u64>>>,free:&[Vec<u32>])->Vec<Vec<Vec<u64>>>{
 frames.into_iter().zip(free).map(|(frames,removed)|frames.into_iter().map(|frame|frame.into_iter().enumerate().filter(|(index,_)|removed.binary_search(&(*index as u32)).is_err()).map(|(_,word)|word).collect()).collect()).collect()
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let args:Vec<_>=std::env::args().skip(1).collect();let baseline=args[0]=="baseline";
 let source=std::fs::read_to_string(&args[1])?;let(program,names)=circuit::compile(&source,0)?;drop(source);
 let mut free=vec![vec![];names.len()];let mut saved_ports=vec![0;names.len()];let mut components=Vec::new();
 for(id,component)in program.source.components.iter().enumerate(){
  let(expected,removed,ports)=if baseline{projected(component.clone())}else{(component.clone(),vec![],0)};
  components.push(json!({"id":id,"name":names[id],"actual":metric(component),"expected":metric(&expected),"expected_hash":hash(&expected)}));free[id]=removed;saved_ports[id]=ports;
 }
 let mut cases=Vec::new();let mut nodes=BTreeMap::<[u64;4],Vec<u8>>::new();
 for path in &args[2..4]{
  let text=std::fs::read_to_string(path)?;let plan:Value=serde_json::from_str(&text)?;
  for step in plan["steps"].as_array().unwrap(){if step["operation"]["kind"]=="trie_accounts"{for node in step["operation"]["job"]["nodes"].as_array().unwrap(){nodes.insert(serde_json::from_value(node["digest"].clone())?,serde_json::from_value(node["bytes"].clone())?);}}}
  let run=message_plan::execute(&program,&names,serde_json::from_str(&text)?)?;
  let visits:Vec<_>=run.witness.frames.iter().map(Vec::len).collect();let frames=projected_frames(run.witness.frames,&free);
  let mut report=serde_json::to_value(run.report)?;
  report["witness_words"]=json!(frames.iter().flatten().map(Vec::len).sum::<usize>());
  report["port_words"]=json!(report["port_words"].as_u64().unwrap()as usize-visits.iter().zip(&saved_ports).map(|(count,words)|count*words).sum::<usize>());
  cases.push(json!({"path":path,"expected_report":report,"claim_hash":hash(&run.witness.claim),"projected_frames_hash":hash(&frames),"counts":visits}));
 }
 let mut node_cases=Vec::new();
 for(index,(digest,bytes))in nodes.into_iter().enumerate(){
  let job=json!({"run":20000+index,"ticket":1,"next_owner":30000+index,"source":{"kind":"hash","bytes":bytes,"expected_digest":digest}});
  let node=trie_nodes::execute_json(&program,&names,&serde_json::to_string(&job)?)?;
  let leaf=node.report.summary[7]==3;let account=node.report.summary[14]>33;
  let frame=projected_frames(node.frames,&free);
  node_cases.push(json!({"index":index,"kind":"node","expected_report":node.report,"projected_frames_hash":hash(&frame)}));
  if leaf{
   let job=json!({"node":job,"role":if account{"account"}else{"storage"}});
   let leaf=trie_leaf::execute_json(&program,&names,&serde_json::to_string(&job)?)?;
   let frame=projected_frames(leaf.frames,&free);
   node_cases.push(json!({"index":index,"kind":"leaf","expected_report":leaf.report,"projected_frames_hash":hash(&frame)}));
  }
 }
 let output=json!({"mode":args[0],"components":components,"cases":cases,"node_cases":node_cases,"removed_words":free.iter().map(Vec::len).sum::<usize>(),"removed_port_words":saved_ports.iter().sum::<usize>()});
 std::fs::write(&args[4],serde_json::to_vec_pretty(&output)?)?;
 println!("{}",json!({"mode":args[0],"components":names.len(),"message_cases":cases.len(),"node_leaf_cases":node_cases.len(),"removed_columns":free.iter().map(Vec::len).sum::<usize>(),"removed_port_words":saved_ports.iter().sum::<usize>()}));
 Ok(())
}
