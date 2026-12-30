extern crate rcs;
use rcs::{dsl::word,word_chiplets::protocol::WordProgram};
use serde_json::json;
fn less(a:[u64;4],b:[u64;4])->bool {for i in (0..4).rev(){if a[i]!=b[i]{return a[i]<b[i]}}false}
fn valid(block:bool,key:[u64;4],limit:[u64;4])->bool{
 if !less(key,limit){return false}if !block{return true}let mut distance=[0;4];let mut borrow=0u128;for i in 0..4{let rhs=key[i]as u128+borrow;distance[i]=(limit[i]as u128).wrapping_sub(rhs)as u64;borrow=if (limit[i]as u128)<rhs{1}else{0};}distance[1..].iter().all(|&x|x==0)&&distance[0]<=256
}
fn input(p:&word::Compiled,key:[u64;4],limit:[u64;4],gas:u64,height:u64,clock:u64,history_time:u64)->Vec<u64>{p.source().inputs.iter().map(|w|match w.name.as_str(){"run"=>3,"frame"=>5,"code"=>7,"clock"=>clock,"pc"=>17,"hot"=>gas|(height<<32)|(7<<43),"code_size"=>4096,"top_time"|"code_time"|"limit_time"=>0,"history_time"=>history_time,
 n if n.starts_with("code_word_")=>0x0102030405060708,
 n if n.starts_with("stack_top_")=>key[n.rsplit('_').next().unwrap().parse::<usize>().unwrap()],
 n if n.starts_with("environment_limit_")=>limit[n.rsplit('_').next().unwrap().parse::<usize>().unwrap()],
 n if n.starts_with("history_value_")=>20+n.rsplit('_').next().unwrap().parse::<u64>().unwrap(),_=>panic!("input {}",w.name)}).collect()}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let all=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-indexed-environment.json")?,&std::collections::BTreeMap::new())?;let mut report=Vec::new();
 for block in [true,false]{let p=all.iter().find(|p|p.source().name==if block{"opcode_BLOCKHASH_0x40_variant_1"}else{"opcode_BLOBHASH_0x49_variant_1"}).unwrap();let mut frames=Vec::new();
  for i in 0u64..65{let limit=[300,0,0,0];let key=[i*5,0,0,0];let active=valid(block,key,limit);let clock=i+1;let height=1+i%8;let e=p.generate(&input(p,key,limit,1000,height,clock,0))?;
   assert_eq!(e.outputs,if active{vec![20,21,22,23]}else{vec![0;4]});let mut before=vec![1,if block{18}else{19},0,0,0,3];before.extend(key);before.extend([0,20,21,22,23]);assert_eq!(e.receives[4],before);before[10]=if active{clock}else{0};assert_eq!(e.sends[4],before);
   assert_eq!(e.receives[3],vec![1,6,3,if block{0x43}else{0x49},0,300,0,0,0]);assert_eq!(e.sends[3],vec![1,6,3,if block{0x43}else{0x49},clock,300,0,0,0]);frames.push(e.frame);
  }
  let keys=[[0,0,0,0],[1,0,0,0],[255,0,0,0],[256,0,0,0],[257,0,0,0],[u64::MAX,0,0,0],[0,1,0,0],[0,0,0,u64::MAX],[u64::MAX;4]];
  let limits=[[0,0,0,0],[1,0,0,0],[257,0,0,0],[0,1,0,0],[u64::MAX;4]];let mut cases=0;
  for key in keys{for limit in limits{for gas in [0u64,2,3,19,20,u32::MAX as u64]{for height in [0u64,1,1024,1025]{for history_time in [0u64,2]{
   let active=valid(block,key,limit);let expected=gas>=if block{20}else{3}&&height>=1&&height<=1024&&(!active||history_time<1);let e=p.evaluate(&input(p,key,limit,gas,height,1,history_time))?;assert_eq!(e.admitted,expected,"block={block} key={key:?} limit={limit:?} gas={gas} height={height} time={history_time}");if e.admitted{assert_eq!(e.outputs,if active{vec![20,21,22,23]}else{vec![0;4]});}cases+=1;
  }}}}}
  let images=p.images()?;println!("{} words={} images={}",p.source().name,p.witness_words(),images.matrix.rows.len());let program=WordProgram::new(vec![images],vec![65])?;let proof=program.prove(&[frames.clone()])?;assert!(program.verify(&proof));let result=p.layout().iter().position(|w|w.name.as_deref()==Some("history_result_0")).unwrap();let mut changed=frames;changed[0][result]^=1;let rejected=match program.prove(&[changed]){Ok(p)=>!program.verify(&p),Err(_)=>true};assert!(rejected);
  report.push(json!({"source":p.source().name,"local_visits":65,"native_boundary_cases":cases,"physical_words":p.witness_words(),"raw_image_words":p.images()?.matrix.rows.len(),"proof_bytes":proof.len(),"malformed_result_rejected":rejected}));
 }
 std::fs::write(".local/indexed-environment-proof-report.json",serde_json::to_vec_pretty(&report)?)?;println!("{}",serde_json::to_string(&report)?);Ok(())
}
