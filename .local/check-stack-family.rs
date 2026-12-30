extern crate rcs;
use rcs::{dsl::word,word_chiplets::protocol::WordProgram};
use serde_json::json;
fn inputs(p:&word::Compiled,opcode:u64,gas:u64,height:u64,clock:u64,pc:u64)->Vec<u64>{
 p.source().inputs.iter().map(|w|match w.name.as_str(){
  "run"=>3,"frame"=>5,"code"=>7,"clock"=>clock,"pc"=>pc,"hot"=>gas|(height<<32)|(7<<43),"code_size"=>4096,
  "top_time"|"selected_time"|"destination_time"|"code_time"=>0,"source_opcode"=>opcode,
  n if n.starts_with("code_word_")=>0x0102030405060708,
  n if n.starts_with("stack_top_")=>1+n.rsplit('_').next().unwrap().parse::<u64>().unwrap(),
  n if n.starts_with("stack_selected_")=>10+n.rsplit('_').next().unwrap().parse::<u64>().unwrap(),
  n if n.starts_with("stack_destination_")=>100+n.rsplit('_').next().unwrap().parse::<u64>().unwrap(),
  _=>panic!("unrecognized input {}",w.name)
 }).collect()
}
fn cell(index:u64,time:u64,values:[u64;4])->Vec<u64>{let mut v=vec![1,3,5,index,time];v.extend(values);v}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let all=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-stack.json")?,&std::collections::BTreeMap::new())?;
 let mut rows=Vec::new();
 for swap in [false,true]{
  let prefix=if swap{"opcode_family_SWAP1_"}else{"opcode_family_DUP1_"};let p=all.iter().find(|p|p.source().name.starts_with(prefix)).unwrap();let base=if swap{0x90}else{0x80};
  let mut frames=Vec::new();
  for i in 0u64..65{
   let opcode=base+(i&15);let depth=(i&15)+1;let height=17+i%5;let clock=i+1;let pc=i;
   let input=inputs(p,opcode,1000,height,clock,pc);let e=p.generate(&input)?;assert_eq!(e.source_trace,e.frame);
   let first=if swap{[1,2,3,4]}else{[10,11,12,13]};let second=if swap{[10,11,12,13]}else{[100,101,102,103]};
   let first_index=if swap{height-1}else{height-depth};let second_index=if swap{height-1-depth}else{height};
   assert_eq!(e.receives[1],cell(first_index,0,first));assert_eq!(e.receives[2],cell(second_index,0,second));
   assert_eq!(e.sends[1],cell(first_index,clock,if swap{second}else{first}));assert_eq!(e.sends[2],cell(second_index,clock,first));
   let hot=1000|(height<<32)|(7<<43);let after=997|((if swap{height}else{height+1})<<32)|(7<<43);
   let byte=31-(pc&31);let fetched=(0x0102030405060708u64>>(8*(byte%8)))&255;
   assert_eq!(e.receives[0],vec![2,opcode,3,clock,5,7,pc,hot,4096]);assert_eq!(e.sends[0],vec![2,fetched,3,clock+1,5,7,pc+1,after,4096]);
   frames.push(e.frame);
  }
  let mut boundaries=0;
  for gas in [0u64,2,3,u32::MAX as u64]{for height in [0u64,1,2,15,16,17,1023,1024,1025,2047]{for opcode in [base-1,base,base+15,base+16,u64::MAX]{
   let input=inputs(p,opcode,gas,height,1,0);let valid_opcode=(base..base+16).contains(&opcode);
   let enough=valid_opcode && height>=opcode-base+if swap{2}else{1};
   let expected=valid_opcode && gas>=3 && enough && height<=if swap{1024}else{1023};
   assert_eq!(p.evaluate(&input)?.admitted,expected,"swap={swap} gas={gas} height={height} opcode={opcode}");boundaries+=1;
  }}}
  let images=p.images()?;assert_eq!((p.witness_words(),images.matrix.rows.len()),if swap{(36,71)}else{(35,66)});
  let program=WordProgram::new(vec![images],vec![65])?;let proof=program.prove(&[frames.clone()])?;assert!(program.verify(&proof));
  let mut changed=frames;let last=changed[0].len()-1;changed[0][last]^=1;let rejected=match program.prove(&[changed]){Ok(proof)=>!program.verify(&proof),Err(_)=>true};assert!(rejected);
  rows.push(json!({"source":p.source().name,"visits":65,"native_boundary_cases":boundaries,"physical_words":p.witness_words(),"raw_image_words":p.images()?.matrix.rows.len(),"proof_bytes":proof.len(),"malformed_result_rejected":rejected}));
 }
 std::fs::write(".local/stack-family-proof-report.json",serde_json::to_vec_pretty(&rows)?)?;println!("{}",serde_json::to_string(&rows)?);Ok(())
}
