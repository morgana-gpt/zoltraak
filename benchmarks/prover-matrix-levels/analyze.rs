use rcs::{Statement, Verifier, programs::evm::{circuit,message_proof::MessageProofBridge}, recursive_tensor::Contents, verifier::Profile};
use serde_json::json;
use std::{collections::{BTreeMap,BTreeSet},time::Instant};
fn main() -> Result<(),Box<dyn std::error::Error>> {
 let args:Vec<_>=std::env::args().skip(1).collect();
 let start=Instant::now();let (source,names)=circuit::compile(&std::fs::read_to_string(&args[0])?,0)?;
 let bridge=MessageProofBridge::new(source.source)?;
 let key=Verifier::from_rcs(bridge.source(),Profile::default())?;
 let setup_ms=start.elapsed().as_secs_f64()*1000.;
 assert_eq!(format!("{:?}",key.program_id()),"Digest([64, 70, 39, 235, 30, 12, 163, 169, 210, 166, 45, 195, 253, 74, 23, 217, 21, 200, 190, 167, 78, 213, 232, 235, 181, 124, 221, 89, 138, 109, 145, 31])");
 let statement:Statement=serde_json::from_slice(&std::fs::read(&args[1])?)?;
 assert_eq!(statement.counts.len(),key.program().components.len());
 let (dag,root)=key.tensor_description();let nodes:Vec<_>=dag.definitions().map(|(_,node)|node).collect();
 let mut levels=vec![0usize;nodes.len()];
 for (id,node) in nodes.iter().enumerate() {if let Contents::Sum(patches)=&node.contents {
  levels[id]=patches.iter().map(|p|{assert!(p.tensor.index()<id);levels[p.tensor.index()]+1}).max().unwrap_or(0);
 }}
 let Contents::Sum(placements)=&dag.definition(root)?.contents else {panic!("top-level graph must be a sum");};
 let mut cases=Vec::new();
 for selected in [false,true] {for group in 0..3 {
  let roots:Vec<_>=placements.iter().filter(|p|{
   let channel=p.offsets[0];let g=if channel<3 {0} else if channel<6 {1} else {2};
   g==group && (!selected || statement.counts[p.offsets[4]]==0)
  }).map(|p|p.tensor.index()).collect();
  let mut reachable=vec![false;nodes.len()];for &id in &roots {reachable[id]=true;}
  for id in (0..nodes.len()).rev() {if reachable[id] {if let Contents::Sum(patches)=&nodes[id].contents {
   for patch in patches {reachable[patch.tensor.index()]=true;}
  }}}
  let mut histogram:BTreeMap<usize,(usize,usize)>=BTreeMap::new();let mut factors=BTreeSet::new();let mut maximum_patches=0;
  for (id,node) in nodes.iter().enumerate() {if !reachable[id] {continue;}
   let entry=histogram.entry(levels[id]).or_default();entry.0+=1;
   if let Contents::Sum(patches)=&node.contents {entry.1+=patches.len();maximum_patches=maximum_patches.max(patches.len());
    for p in patches {for (axis,(&high,&low)) in node.axis_bits.iter().zip(&nodes[p.tensor.index()].axis_bits).enumerate() {
     if high!=low {factors.insert((axis,low,high,p.offsets[axis]));}
    }}
   }
  }
  cases.push(json!({"selection":if selected {"inactive"} else {"all"},"group":group,"roots":roots.len(),"reachable_nodes":reachable.iter().filter(|&&x|x).count(),"maximum_level":histogram.keys().last(),"nonempty_levels":histogram.len(),"maximum_patches_in_one_node":maximum_patches,"unique_authored_suffixes":factors.len(),"levels":histogram.into_iter().map(|(level,(nodes,patch_edges))|json!({"level":level,"nodes":nodes,"authored_patch_edges":patch_edges})).collect::<Vec<_>>() }));
 }}
 let report=json!({"scope":"Read-only current-key dependency geometry from public immutable authored definitions. Native alias/split compilation preserves dependency levels and reachability; edge counts here are authored patches. No proofs or circuit/program change.","program_id":format!("{:?}",key.program_id()),"source_components":names.len(),"components":statement.counts.len(),"active_components":statement.counts.iter().filter(|&&n|n!=0).count(),"total_graph_nodes":nodes.len(),"setup_ms":setup_ms,"cases":cases});
 std::fs::write(&args[2],serde_json::to_vec_pretty(&report)?)?;println!("{}",json!({"setup_ms":setup_ms,"nodes":nodes.len(),"cases":report["cases"].as_array().unwrap().iter().map(|c|json!({"selection":c["selection"],"group":c["group"],"nodes":c["reachable_nodes"],"max_level":c["maximum_level"],"levels":c["nonempty_levels"],"max_patches":c["maximum_patches_in_one_node"],"suffixes":c["unique_authored_suffixes"]})).collect::<Vec<_>>() }));Ok(())
}
