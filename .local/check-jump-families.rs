extern crate rcs;
use rcs::{dsl::word,word_chiplets::protocol::WordProgram};
use serde_json::json;
#[derive(Clone,Copy)]
struct Case { gas:u64,height:u64,clock:u64,pc:u64,target:[u64;4],condition:[u64;4],size:u64,bitmap:bool }
fn taken(conditional:bool,c:Case)->bool { !conditional || c.condition.iter().any(|&x|x!=0) }
fn input(p:&word::Compiled,conditional:bool,c:Case)->Vec<u64>{
 let bitmap=if c.bitmap{1u64<<(c.target[0]&31)}else{0};
 p.source().inputs.iter().map(|w|match w.name.as_str(){
  "run"=>3,"frame"=>5,"code"=>7,"clock"=>c.clock,"pc"=>c.pc,"hot"=>c.gas|(c.height<<32)|(7<<43),"code_size"=>c.size,
  "top_time"|"code_time"|"condition_time"=>0,"bitmap_word"=>bitmap,
  n if n.starts_with("code_word_")=>if taken(conditional,c){if n.ends_with("_0"){bitmap}else{0}}else{0x0102030405060708},
  n if n.starts_with("stack_target_")=>c.target[n.rsplit('_').next().unwrap().parse::<usize>().unwrap()],
  n if n.starts_with("stack_condition_")=>c.condition[n.rsplit('_').next().unwrap().parse::<usize>().unwrap()],
  _=>panic!("input {}",w.name)}).collect()
}
fn expected(conditional:bool,c:Case)->bool{
 let branch=taken(conditional,c);let chosen=if branch{c.target[0]}else{c.pc};
 c.gas>=if conditional{10}else{8} && c.height>=if conditional{2}else{1} && c.height<=1024 && c.clock>0 && c.clock<u64::MAX && chosen<u64::MAX && (!branch||(c.target[1..].iter().all(|&x|x==0)&&c.target[0]<c.size&&c.bitmap))
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let all=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-jump.json")?,&std::collections::BTreeMap::new())?;assert_eq!(all.len(),49);let mut report=Vec::new();
 for conditional in [false,true]{
  let p=all.iter().find(|p|p.source().name==if conditional{"opcode_JUMPI_0x57_variant_1"}else{"opcode_JUMP_0x56_variant_1"}).unwrap();
  let mut frames=Vec::new();
  for i in 0u64..65{
   let condition=if i%2==0{[0,0,0,1]}else{[0;4]};let mut c=Case{gas:1000,height:3+i%8,clock:i+1,pc:300+i,target:[33+i,0,0,0],condition,size:4096,bitmap:true};
   if conditional&&!taken(conditional,c){c.target=[u64::MAX;4];}
   let e=p.generate(&input(p,conditional,c))?;assert!(e.outputs.is_empty());let branch=taken(conditional,c);let query=if branch{c.target[0]}else{c.pc};
   let dispatch=if branch{0x5b}else{(0x0102030405060708u64>>(8*((31-(query&31))%8)))&255};let after=(c.gas-if conditional{10}else{8})|((c.height-if conditional{2}else{1})<<32)|(7<<43);
   assert_eq!(e.receives[0],vec![2,if conditional{0x57}else{0x56},3,c.clock,5,7,c.pc,c.gas|(c.height<<32)|(7<<43),c.size]);
   assert_eq!(e.sends[0],vec![2,dispatch,3,c.clock+1,5,7,query+1,after,c.size]);
   let mut top=vec![1,3,5,c.height-1,0];top.extend(c.target);assert_eq!(e.receives[1],top);top[4]=c.clock;assert_eq!(e.sends[1],top);
   let mut code=vec![1,if branch{1}else{5},7,query>>5,0];if branch{code.extend([1u64<<(c.target[0]&31),0,0,0]);}else{code.extend([0x0102030405060708;4]);}assert_eq!(e.receives[2],code);code[4]=c.clock;assert_eq!(e.sends[2],code);
   if conditional{let mut cond=vec![1,3,5,c.height-2,0];cond.extend(c.condition);assert_eq!(e.receives[3],cond);cond[4]=c.clock;assert_eq!(e.sends[3],cond);}
   frames.push(e.frame);
  }
  let mut boundaries=0;
  for gas in [0,7,8,9,10,u32::MAX as u64]{for height in [0,1,2,1024,1025,2047]{for branch in [false,true]{for target in [[0,0,0,0],[63,0,0,0],[64,0,0,0],[u64::MAX,0,0,0],[1,1,0,0],[0,0,0,u64::MAX]]{for bitmap in [false,true]{for pc in [0,u64::MAX]{
   let c=Case{gas,height,clock:1,pc,target,condition:if branch{[0,0,1,0]}else{[0;4]},size:64,bitmap};
   assert_eq!(p.evaluate(&input(p,conditional,c))?.admitted,expected(conditional,c),"conditional={conditional} gas={gas} height={height} branch={branch} target={target:?} bitmap={bitmap} pc={pc}");boundaries+=1;
  }}}}}}
  for clock in [0,u64::MAX]{let c=Case{gas:10,height:2,clock,pc:0,target:[0;4],condition:[0;4],size:1,bitmap:true};assert!(!p.evaluate(&input(p,conditional,c))?.admitted);boundaries+=1;}
  let image=p.images()?;println!("{} words={} images={}",p.source().name,p.witness_words(),image.matrix.rows.len());let program=WordProgram::new(vec![image],vec![65])?;let proof=program.prove(&[frames.clone()])?;assert!(program.verify(&proof));
  let position=p.layout().iter().position(|w|w.name.as_deref()==Some("destination_bit")).unwrap();let mut changed=frames;changed[0][position]^=1;let rejected=match program.prove(&[changed]){Ok(p)=>!program.verify(&p),Err(_)=>true};assert!(rejected);
  report.push(json!({"source":p.source().name,"local_visits":65,"native_boundary_cases":boundaries,"physical_words":p.witness_words(),"raw_image_words":p.images()?.matrix.rows.len(),"proof_bytes":proof.len(),"malformed_bitmap_bit_rejected":rejected}));
 }
 std::fs::write(".local/jump-family-proof-report.json",serde_json::to_vec_pretty(&report)?)?;println!("{}",serde_json::to_string(&report)?);Ok(())
}
