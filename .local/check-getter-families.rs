extern crate rcs;
use rcs::{dsl::word,word_chiplets::protocol::WordProgram};
use serde_json::json;
const HOT:[u64;5]=[0x38,0x58,0x59,0x5a,0x5f];
const ENV:[u64;15]=[0x30,0x32,0x33,0x34,0x36,0x3a,0x3d,0x41,0x42,0x43,0x44,0x45,0x46,0x48,0x4a];
fn input(p:&word::Compiled,opcode:u64,gas:u64,height:u64,clock:u64,pc:u64)->Vec<u64>{
 p.source().inputs.iter().map(|w|match w.name.as_str(){"run"=>3,"frame"=>5,"code"=>7,"clock"=>clock,"pc"=>pc,"hot"=>gas|(height<<32)|(7<<43),"code_size"=>4096,"source_opcode"=>opcode,"destination_time"|"code_time"|"field_time"=>0,
 n if n.starts_with("code_word_")=>0x0102030405060708,
 n if n.starts_with("stack_destination_")=>100+n.rsplit('_').next().unwrap().parse::<u64>().unwrap(),
 n if n.starts_with("field_value_")=>20+n.rsplit('_').next().unwrap().parse::<u64>().unwrap(),_=>panic!("input {}",w.name)}).collect()
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let all=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-getters.json")?,&std::collections::BTreeMap::new())?;
 assert_eq!(all.len(),43);let mut report=Vec::new();
 for environment in [false,true]{
  let p=all.iter().find(|p|p.source().name.starts_with(if environment{"opcode_family_ADDRESS_"}else{"opcode_family_CODESIZE_"})).unwrap();
  let allowed:&[u64]=if environment{&ENV}else{&HOT};let mut frames=Vec::new();
  for i in 0u64..65{
   let opcode=allowed[i as usize%allowed.len()];let clock=i+1;let pc=i+1;let height=i%8;let gas=1000;
   let e=p.generate(&input(p,opcode,gas,height,clock,pc))?;
   let expected=if environment{vec![20,21,22,23]}else{vec![match opcode{0x38=>4096,0x58=>pc-1,0x59=>224,0x5a=>gas-2,0x5f=>0,_=>unreachable!()},0,0,0]};
   assert_eq!(e.outputs,expected,"opcode {opcode:x}");assert_eq!(e.source_trace,e.frame);
   let hot=gas|(height<<32)|(7<<43);let after=(gas-2)|((height+1)<<32)|(7<<43);
   assert_eq!(e.receives[0],vec![2,opcode,3,clock,5,7,pc,hot,4096]);
   let fetched=(0x0102030405060708u64>>(8*((31-(pc&31))%8)))&255;
   assert_eq!(e.sends[0],vec![2,fetched,3,clock+1,5,7,pc+1,after,4096]);
   let mut old=vec![1,3,5,height,0];old.extend([100,101,102,103]);assert_eq!(e.receives[1],old);
   let mut new=vec![1,3,5,height,clock];new.extend(&expected);assert_eq!(e.sends[1],new);
   if environment{let local=[0x30,0x33,0x34,0x36,0x3d].contains(&opcode);let mut field=vec![1,if local{4}else{6},if local{5}else{3},opcode,0,20,21,22,23];assert_eq!(e.receives[3],field);field[4]=clock;assert_eq!(e.sends[3],field);}
   frames.push(e.frame);
  }
  let mut membership=0;
  for opcode in (0u64..256).chain([1u64<<32,1u64<<63,u64::MAX]){assert_eq!(p.evaluate(&input(p,opcode,2,0,1,1))?.admitted,allowed.contains(&opcode),"membership {opcode}");membership+=1;}
  let mut boundaries=0;
  for &opcode in allowed{for gas in [0u64,1,2,u32::MAX as u64]{for height in [0u64,1023,1024,2047]{for pc in [0u64,1,u64::MAX]{
   let expected=gas>=2 && height<=1023 && pc<u64::MAX && (opcode!=0x58||pc>0);
   assert_eq!(p.evaluate(&input(p,opcode,gas,height,1,pc))?.admitted,expected,"bounds {opcode:x} gas={gas} height={height} pc={pc}");boundaries+=1;
  }}}}
  let images=p.images()?;println!("{} words={} images={}",p.source().name,p.witness_words(),images.matrix.rows.len());
  let program=WordProgram::new(vec![images],vec![65])?;let proof=program.prove(&[frames.clone()])?;assert!(program.verify(&proof));
  let mut changed=frames;let last=changed[0].len()-1;changed[0][last]^=1;let reject=match program.prove(&[changed]){Ok(p)=>!program.verify(&p),Err(_)=>true};assert!(reject);
  report.push(json!({"source":p.source().name,"local_visits":65,"opcode_membership_cases":membership,"gas_height_pc_cases":boundaries,"physical_words":p.witness_words(),"raw_image_words":p.images()?.matrix.rows.len(),"proof_bytes":proof.len(),"malformed_result_rejected":reject}));
 }
 std::fs::write(".local/getter-family-proof-report.json",serde_json::to_vec_pretty(&report)?)?;println!("{}",serde_json::to_string(&report)?);Ok(())
}
