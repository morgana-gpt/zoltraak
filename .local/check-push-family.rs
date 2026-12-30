extern crate rcs;
use rcs::{dsl::word,word_chiplets::protocol::WordProgram};
use serde_json::json;
fn payload(bytes:&[u8])->[u64;4]{let mut result=[0;4];for i in 0..4{result[3-i]=u64::from_be_bytes(bytes[8*i..8*i+8].try_into().unwrap());}result}
fn input(p:&word::Compiled,opcode:u64,pc:u64,gas:u64,height:u64,clock:u64,second_time:u64,bytes:&[u8;64])->Vec<u64>{
 let first=payload(&bytes[..32]);let second=payload(&bytes[32..]);
 p.source().inputs.iter().map(|w|match w.name.as_str(){"run"=>3,"frame"=>5,"code"=>7,"clock"=>clock,"pc"=>pc,"hot"=>gas|(height<<32)|(7<<43),"code_size"=>4096,"source_opcode"=>opcode,"destination_time"|"first_time"=>0,"second_time"=>second_time,
 n if n.starts_with("code_first_")=>first[n.rsplit('_').next().unwrap().parse::<usize>().unwrap()],
 n if n.starts_with("code_second_")=>second[n.rsplit('_').next().unwrap().parse::<usize>().unwrap()],
 n if n.starts_with("stack_destination_")=>100+n.rsplit('_').next().unwrap().parse::<u64>().unwrap(),
 _=>panic!("input {}",w.name)}).collect()
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let all=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-push.json")?,&std::collections::BTreeMap::new())?;assert_eq!(all.len(),49);let mut report=Vec::new();
 for alignment in 0usize..4{
  let name=format!("opcode_family_PUSH1_0x60_to_PUSH32_0x7F_alignment_{alignment}");let p=all.iter().find(|p|p.source().name==name).unwrap();let mut frames=Vec::new();let mut semantic=0;
  for residue in 0usize..8{for width in 1usize..=32{for tail in [16usize,32,48,64]{
   let offset=alignment*8+residue;let mut bytes=[0u8;64];for i in 0..tail{bytes[i]=(i*7+3)as u8;}let pc=64+offset as u64;let clock=1+semantic as u64;let height=(semantic%8)as u64;
   let e=p.generate(&input(p,(0x5f+width)as u64,pc,1000,height,clock,0,&bytes))?;
   let mut expected=[0u8;32];expected[32-width..].copy_from_slice(&bytes[offset..offset+width]);assert_eq!(e.outputs,payload(&expected),"offset={offset} width={width} tail={tail}");
   let next=offset+width;let after=997|((height+1)<<32)|(7<<43);assert_eq!(e.sends[0],vec![2,bytes[next]as u64,3,clock+1,5,7,pc+width as u64+1,after,4096]);
   let mut old=vec![1,3,5,height,0];old.extend([100,101,102,103]);assert_eq!(e.receives[1],old);let mut new=vec![1,3,5,height,clock];new.extend(&e.outputs);assert_eq!(e.sends[1],new);
   let mut first=vec![1,5,7,2,0];first.extend(payload(&bytes[..32]));assert_eq!(e.receives[2],first);first[4]=clock;assert_eq!(e.sends[2],first);
   let mut second=vec![1,5,7,3,0];second.extend(payload(&bytes[32..]));assert_eq!(e.receives[3],second);second[4]=if next>=32{clock}else{0};assert_eq!(e.sends[3],second);
   if frames.len()<65{frames.push(e.frame);}semantic+=1;
  }}}
  let bytes=[0u8;64];let pc=(64+8*alignment)as u64;let mut membership=0;for opcode in (0u64..256).chain([1u64<<32,1u64<<63,u64::MAX]){assert_eq!(p.evaluate(&input(p,opcode,pc,3,0,1,0,&bytes))?.admitted,(0x60..=0x7f).contains(&opcode));membership+=1;}
  let mut boundaries=0;for opcode in [0x60u64,0x67,0x68,0x6f,0x70,0x77,0x78,0x7f]{for gas in [0u64,2,3,u32::MAX as u64]{for height in [0u64,1023,1024,2047]{for offset in [8*alignment,8*alignment+7]{for second_time in [0u64,2]{
   let width=opcode-0x5f;let cross=offset as u64+width>=32;let pc=64+offset as u64;let expected=gas>=3&&height<=1023&&(!cross||second_time<1);
   assert_eq!(p.evaluate(&input(p,opcode,pc,gas,height,1,second_time,&bytes))?.admitted,expected,"alignment={alignment} opcode={opcode:x} gas={gas} height={height} offset={offset} second_time={second_time}");boundaries+=1;
  }}}}}
  for offset in 0usize..32{let expected=offset/8==alignment;assert_eq!(p.evaluate(&input(p,0x60,(64+offset)as u64,3,0,1,0,&bytes))?.admitted,expected);boundaries+=1;}
  let image=p.images()?;println!("{} words={} images={}",p.source().name,p.witness_words(),image.matrix.rows.len());let program=WordProgram::new(vec![image],vec![65])?;let proof=program.prove(&[frames.clone()])?;assert!(program.verify(&proof));
  let position=p.layout().iter().position(|w|w.name.as_deref()==Some("prefix_two_word_difference_0")).unwrap();let mut changed=frames;changed[0][position]^=1;let rejected=match program.prove(&[changed]){Ok(p)=>!program.verify(&p),Err(_)=>true};assert!(rejected);
  report.push(json!({"source":p.source().name,"local_visits":65,"native_semantic_cases":semantic,"opcode_membership_cases":membership,"native_boundary_cases":boundaries,"physical_words":p.witness_words(),"raw_image_words":p.images()?.matrix.rows.len(),"proof_bytes":proof.len(),"malformed_prefix_rejected":rejected}));
 }
 std::fs::write(".local/push-family-proof-report.json",serde_json::to_vec_pretty(&report)?)?;println!("{}",serde_json::to_string(&report)?);Ok(())
}
