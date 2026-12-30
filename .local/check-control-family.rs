extern crate rcs;
use rcs::{dsl::word,word_chiplets::protocol::WordProgram};
use serde_json::json;
fn main()->Result<(),Box<dyn std::error::Error>> {
 let text=std::fs::read_to_string(".local/word-dsl-v2-control.json")?;
 let all=word::compile_library(&text,&std::collections::BTreeMap::new())?;
 let names=["opcode_POP_0x50_variant_1","opcode_JUMPDEST_0x5B_variant_1","opcode_STOP_0x00_variant_1","shared_fault"];
 let mut report=Vec::new();
 for name in names {
  let p=all.iter().find(|p|p.source().name==name).unwrap();
  let pop=name.contains("POP_");let sequential=pop||name.contains("JUMPDEST_");let fault=name=="shared_fault";
  let mut frames=Vec::new();
  for index in 0u64..65 {
   let clock=index+2;let pc=index;let height=1+index%8;let gas=1000;let hot=gas|(height<<32)|(7<<43);
   let code=[0x0102030405060708u64,0x1112131415161718,0x2122232425262728,0x3132333435363738];
   let inputs:Vec<u64>=p.source().inputs.iter().map(|w|match w.name.as_str(){
    "run"=>3,"frame"=>5,"code"=>7,"clock"=>clock,"pc"=>pc,"hot"=>hot,"code_size"=>4096,"code_time"=>1,
    n if n.starts_with("code_word_")=>code[n.rsplit('_').next().unwrap().parse::<usize>().unwrap()],_=>panic!("unexpected input")
   }).collect();
   let e=p.generate(&inputs)?;assert_eq!(e.frame,e.source_trace);
   let dispatch=if pop{0x50}else if sequential{0x5b}else if fault{65536}else{0};
   assert_eq!(e.receives[0],vec![2,dispatch,3,clock,5,7,pc,hot,4096]);
   if sequential {
    let byte=31-(pc&31);let fetched=(code[(byte/8) as usize]>>(8*(byte%8)))&255;
    let after=hot-if pop{2+(1<<32)}else{1};
    assert_eq!(e.sends[0],vec![2,fetched,3,clock+1,5,7,pc+1,after,4096]);
    let mut before=vec![1,5,7,pc>>5,1];before.extend(code);assert_eq!(e.receives[1],before);
    let mut after=vec![1,5,7,pc>>5,clock];after.extend(code);assert_eq!(e.sends[1],after);
   } else {assert_eq!(e.sends[0],vec![16,3,5,clock,if fault{2}else{0},if fault{0}else{gas},0,0,0]);}
   frames.push(e.frame);
  }
  let mut boundary_cases=0;
  if sequential {
   for gas in [0u64,1,2,3,u32::MAX as u64] {for height in [0u64,1,1023,1024,1025,2047] {for clock in [0u64,1,u64::MAX] {for pc in [0u64,u64::MAX] {
    let hot=gas|(height<<32)|(7<<43);
    let input:Vec<u64>=p.source().inputs.iter().map(|w|match w.name.as_str(){"run"=>3,"frame"=>5,"code"=>7,"clock"=>clock,"pc"=>pc,"hot"=>hot,"code_size"=>4096,"code_time"=>0,n if n.starts_with("code_word_")=>0,_=>panic!("unexpected boundary input")}).collect();
    let expected=gas>=if pop{2}else{1} && height<=1024 && (!pop||height>0) && clock>0 && clock<u64::MAX && pc<u64::MAX;
    assert_eq!(p.evaluate(&input)?.admitted,expected,"boundary {name} gas={gas} height={height} clock={clock} pc={pc}");boundary_cases+=1;
   }}}}
  }
  let images=p.images()?;
  assert_eq!((p.witness_words(),images.matrix.rows.len()),if pop{(19,38)}else if sequential{(20,40)}else if fault{(7,0)}else{(8,3)});
  let program=WordProgram::new(vec![images],vec![65])?;
  let proof=program.prove(&[frames.clone()])?;assert!(program.verify(&proof));
  let mut malformed_rejected=false;
  if !p.source().instructions.is_empty() {
   let mut changed=frames;let last=changed[0].len()-1;changed[0][last]^=1;
   malformed_rejected=match program.prove(&[changed]){Ok(proof)=>!program.verify(&proof),Err(_)=>true};assert!(malformed_rejected);
  }
  report.push(json!({"name":name,"visits":65,"native_boundary_cases":boundary_cases,"physical_words":p.witness_words(),"raw_image_words":p.images()?.matrix.rows.len(),"proof_bytes":proof.len(),"malformed_result_rejected":malformed_rejected,"metadata_only":p.source().instructions.is_empty()}));
 }
 std::fs::write(".local/control-family-proof-report.json",serde_json::to_vec_pretty(&report)?)?;
 println!("{}",serde_json::to_string(&report)?);
 Ok(())
}
