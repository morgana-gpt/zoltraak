use rcs::dsl::{Builder,Program,Subcircuit,Word};
use rcs::programs::evm::{hash_words,ripemd,validate};
use serde_json::json;
fn main()->Result<(),Box<dyn std::error::Error>> {
 let mut defs=hash_words::definitions(2);
 defs.extend(ripemd::definitions(4));
 defs.extend(hash_words::internal_definitions());
 defs.extend(ripemd::internal_definitions());
 let mut b=Builder::new(2); b.pack_wrapping_add32_results();
 let a=b.wrapping_add32(b.input(0),b.input(1));
 let reply=b.call(Word::constant(10),&[a],1)[0];
 let c=b.wrapping_add32(reply,b.input(0));
 let d=b.wrapping_add32(c,b.input(1));
 let native=b.mul64(d,Word::constant(7));
 let e=b.wrapping_add32(d,a);
 let boxed=b.subcircuit(&Subcircuit::word_and(),&[e,c])[0];
 let f=b.wrapping_add32(boxed,d);
 defs.push(("boundaries",b.finish(&[a,c,d,native,e,boxed,f])));
 let b=Builder::new(1);let input=b.input(0);defs.push(("identity",b.finish(&[input])));
 let names:Vec<_>=defs.iter().map(|(n,_)|*n).collect();
 let p=Program::compile(0,defs.into_iter().map(|(_,d)|d).collect())?;
 let mut cases=vec![(9,vec![0xffffffff,2]),(9,vec![0,0]),(9,vec![u64::MAX,u64::MAX]),(9,vec![0x123456789abcdef0,0xfedcba9876543210])];
 let mut sha=vec![0xbb67ae856a09e667,0xa54ff53a3c6ef372,0x9b05688c510e527f,0x5be0cd191f83d9ab];
 sha.extend([0x61626380,0,0,0,0,0,0,24u64<<32]); cases.push((0,sha));
 let mut rmd=vec![0xefcdab8967452301,0x1032547698badcfe,0xc3d2e1f0];
 rmd.extend([0x80636261,0,0,0,0,0,0,24]);cases.push((1,rmd));
 let mut results=vec![];
 for (id,args) in cases {
  let run=p.run(id,&args,|_,_,_,_|unreachable!())?;
  validate::local_frames(&p.source,&run.frames)?;
  let messages=validate::word_messages(&p.source,&run.frames)?;
  let mut balance=std::collections::BTreeMap::<Vec<u64>,i64>::new();
  for t in messages.sends{*balance.entry(t).or_default()+=1;}
  for t in messages.receives{*balance.entry(t).or_default()-=1;}
  let mut receipt=vec![0,u64::from(id)];receipt.extend(&args);receipt.extend(&run.outputs);*balance.entry(receipt).or_default()+=1;
  assert!(balance.values().all(|&m|m==0));
  results.push(json!({"id":id,"arguments":args,"outputs":run.outputs,"frames":run.frames}));
 }
 std::fs::write(".local/u32-packing/expected.json",serde_json::to_vec_pretty(&results)?)?;
 std::fs::write(".local/u32-packing/generated.rs",p.rust_witness(0,&names)?)?;
 std::fs::write(".local/u32-packing/generated_cached.rs",p.kernel(9)?.rust_cached_witness()?)?;
 let sizes:Vec<_>=p.source.components.iter().map(|c|c.witness_words).collect();
 println!("{}",json!({"cases":results.len(),"sizes":sizes,"local_matrices":true,"complete_receipts":true}));
 Ok(())
}
