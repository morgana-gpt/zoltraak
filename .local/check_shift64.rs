pub(crate)mod kernels{#[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/kernels/sumcheck.rs"]pub mod sumcheck;}
pub use leanvm_verifier::{E,K,Digest};
#[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/error.rs"]pub mod error;
pub use error::{Error,ErrorPath,Result};
#[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/transcript.rs"]pub mod transcript;
pub mod verifier {
 pub(crate)type Verification<T=()>=std::ops::ControlFlow<(),T>;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/verifier/protocol.rs"]pub mod protocol;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/verifier/rs64.rs"]pub mod rs64;
 pub mod prover {
  use primitives::field::{F64,F128};
  use primitives::multilinear::eq_table;
  pub(crate) fn native(x:crate::E)->F128{F128::new(x.c0,x.c1)}
  pub(crate) fn scalar(x:F128)->crate::E{crate::E::new(x.c0,x.c1)}
  #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/verifier/prover/rs64.rs"]pub mod rs64;
  pub(crate) fn local_round_part(tables: &[[F128; 4]], kappa: F128) -> [F128; 4] {
    let mut h = [F128::ZERO; 4];
    for pair in tables.as_chunks::<2>().0 {
        let [w, a, b, c] = std::array::from_fn(|k| (pair[0][k], pair[0][k] + pair[1][k]));
        let p = [
            a.0 * b.0 + kappa * c.0,
            a.0 * b.1 + a.1 * b.0 + kappa * c.1,
            a.1 * b.1,
        ];
        h[0] += w.0 * p[0];
        h[1] += w.0 * p[1] + w.1 * p[0];
        h[2] += w.0 * p[2] + w.1 * p[1];
        h[3] += w.1 * p[2];
    }
    h
}

 }
}
pub mod word_chiplets{
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/raw_gkr.rs"]pub mod raw_gkr;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/shift64.rs"]pub mod shift64;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/boolean_gkr.rs"]pub mod boolean_gkr;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/narrow21.rs"]pub mod narrow21;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/relations.rs"]pub mod relations;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/add64.rs"]pub mod add64;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/bit_bridge.rs"]pub mod bit_bridge;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/and64.rs"]pub mod and64;
}

use primitives::transcript::ProverState;
use word_chiplets::{shift64::{self,ShiftMode},raw_gkr::RawBitSource};
fn step(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn expected(a:u64,v:u64,mode:ShiftMode)->u64{match mode{ShiftMode::Left=>v<<a,ShiftMode::Right=>v>>a}}
fn accepts(n:usize,mode:ShiftMode,iv:Digest,domain:Digest,proof:&[u8],ports:[&[u64];3])->bool{
 let mut t=leanvm_verifier::transcript::Transcript::new(proof,iv,domain,true);
 let Ok(claim)=shift64::read(n,mode,&mut t)else{return false};
 t.finish().is_ok()&&claim.evaluate_ports(&ports).unwrap()==claim.target
}
fn proof(ports:[&[u64];3],mode:ShiftMode,iv:Digest,domain:Digest)->Vec<u8>{
 let mut ps=ProverState::new(iv.words(),domain.words());
 let claim=shift64::prove(ports,mode,&mut ps).unwrap();
 assert_eq!(claim.evaluate_ports(&ports).unwrap(),claim.target);ps.into_proof()
}
fn main(){
 parallel::set_num_threads(2);parallel::init();
 let iv=Digest([37;32]);let domain=Digest([61;32]);
 let mut seed=0x736869667436345f;
 let mut positive=0;let mut negative=0;let mut packed_checks=0;
 for mode in [ShiftMode::Left,ShiftMode::Right]{
  let c=shift64::circuit(mode);for layer in &c{layer.validate().unwrap();}
  println!("mode {:?}: layers {:?}, products {}",mode,c.iter().map(|l|(l.inputs,l.gates.len())).collect::<Vec<_>>(),c.iter().map(|l|l.products()).sum::<usize>());
  for amount in 0..64u64{
   let a=[amount];let v=[step(&mut seed)];let r=[expected(amount,v[0],mode)];let ports=[a.as_slice(),v.as_slice(),r.as_slice()];
   let p=proof(ports,mode,iv,domain);assert!(accepts(1,mode,iv,domain,&p,ports));positive+=1;
   let wrong=[r[0]^1];let badports=[a.as_slice(),v.as_slice(),wrong.as_slice()];
   let bad=proof(badports,mode,iv,domain);assert!(!accepts(1,mode,iv,domain,&bad,badports));negative+=1;
  }
  for n in [3usize,64,65,129,257]{
   let a:Vec<_>=(0..n).map(|i|(i%64)as u64).collect();let v:Vec<_>=(0..n).map(|_|step(&mut seed)).collect();
   let r:Vec<_>=a.iter().zip(&v).map(|(&a,&v)|expected(a,v,mode)).collect();let ports=[a.as_slice(),v.as_slice(),r.as_slice()];
   let spec=shift64::raw_spec();let packed=spec.pack_input(&ports).unwrap();packed.validate().unwrap();
   for (wire,source) in spec.inputs.iter().enumerate(){for i in 0..n{
    let expected=match *source{RawBitSource::Port{port,bit}=>(ports[port as usize][i]>>bit)&1,RawBitSource::Active=>1};
    assert_eq!((packed.words[wire][i/64]>>(i%64))&1,expected);packed_checks+=1;
   }}
   let p=proof(ports,mode,iv,domain);assert!(accepts(n,mode,iv,domain,&p,ports));positive+=1;
   assert!(!accepts(n+1,mode,iv,domain,&p,ports));negative+=1;
   let other=if mode==ShiftMode::Left{ShiftMode::Right}else{ShiftMode::Left};assert!(!accepts(n,other,iv,domain,&p,ports));negative+=1;
   let mut extra=p.clone();extra.push(0);assert!(!accepts(n,mode,iv,domain,&extra,ports));negative+=1;
   for bit in [0,31,63]{let mut wrong=r.clone();wrong[n-1]^=1u64<<bit;let badports=[a.as_slice(),v.as_slice(),wrong.as_slice()];let bad=proof(badports,mode,iv,domain);assert!(!accepts(n,mode,iv,domain,&bad,badports));negative+=1;}
   println!("mode {:?}, count {n}, local proof bytes {}",mode,p.len());
  }
  for amount in [64u64,1u64<<63]{let a=[amount];let v=[step(&mut seed)];let r=[v[0]];let ports=[a.as_slice(),v.as_slice(),r.as_slice()];let p=proof(ports,mode,iv,domain);assert!(!accepts(1,mode,iv,domain,&p,ports));negative+=1;}
 }
 println!("{positive} valid Boolean shift transcripts accepted across both modes and all 64 amounts; {negative} result/mode/count/range/trailing-data controls rejected; {packed_checks} independent raw input packing coordinates matched");
}
