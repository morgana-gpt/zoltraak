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
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/mask64.rs"]pub mod mask64;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/relations.rs"]pub mod relations;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/add64.rs"]pub mod add64;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/bit_bridge.rs"]pub mod bit_bridge;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/and64.rs"]pub mod and64;
}

use primitives::transcript::ProverState;
use word_chiplets::mask64::{self,MaskMode};
fn step(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn expected(a:u64,mode:MaskMode)->u64{match mode{MaskMode::LowPrefix=>((1u128<<a)-1)as u64,MaskMode::LeftRetained=>((1u128<<(64-a))-1)as u64}}
fn accepts(n:usize,mode:MaskMode,iv:Digest,domain:Digest,proof:&[u8],ports:[&[u64];2])->bool{
 let mut t=leanvm_verifier::transcript::Transcript::new(proof,iv,domain,true);
 let Ok(claim)=mask64::read(n,mode,&mut t)else{return false};
 t.finish().is_ok()&&claim.evaluate_ports(ports).unwrap()==claim.target
}
fn proof(ports:[&[u64];2],mode:MaskMode,iv:Digest,domain:Digest)->Vec<u8>{
 let mut ps=ProverState::new(iv.words(),domain.words());
 let claim=mask64::prove(ports,mode,&mut ps).unwrap();
 assert_eq!(claim.evaluate_ports(ports).unwrap(),claim.target);
 ps.into_proof()
}
fn main(){
 parallel::set_num_threads(2);parallel::init();
 let iv=Digest([31;32]);let domain=Digest([59;32]);
 let mut positive=0;let mut negative=0;let mut geometry=0;
 let mut seed=0x6d61736b36345f31;
 for mode in [MaskMode::LowPrefix,MaskMode::LeftRetained]{
  for a in 0..64{
   let amount=[a];let mask=[expected(a,mode)];let ports=[amount.as_slice(),mask.as_slice()];
   let p=proof(ports,mode,iv,domain);assert!(accepts(1,mode,iv,domain,&p,ports));positive+=1;
   let wrong=[mask[0]^(1u64<<a)];let badports=[amount.as_slice(),wrong.as_slice()];
   let bad=proof(badports,mode,iv,domain);assert!(!accepts(1,mode,iv,domain,&bad,badports));negative+=1;
   let other=if mode==MaskMode::LowPrefix{MaskMode::LeftRetained}else{MaskMode::LowPrefix};
   assert!(!accepts(1,other,iv,domain,&p,ports));negative+=1;
   for _ in 0..10{
    let v=step(&mut seed);let low=step(&mut seed);let high=step(&mut seed);
    let m=expected(a,mode);let power=K(1)+K(3)*K(m);
    match mode{
     MaskMode::LowPrefix=>{
      assert_eq!(power,K(1u64<<a));
      assert_eq!(power*K(v>>a),K(v&!m));
      let funnel=if a==0{low}else{(low>>a)|(high<<(64-a))};
      assert_eq!(power*K(funnel),K(low&!m)+K(0x1b)*K(high&m));geometry+=3;
     }
     MaskMode::LeftRetained=>{
      assert_eq!(power,if a==0{K(0x1b)}else{K(1u64<<(64-a))});
      assert_eq!(power*K(v<<a),K(0x1b)*K(v&m));geometry+=2;
     }
    }
   }
  }
  for n in [3usize,64,65,129]{
   let amount:Vec<_>=(0..n).map(|i|(i%64)as u64).collect();
   let mask:Vec<_>=amount.iter().map(|&a|expected(a,mode)).collect();
   let ports=[amount.as_slice(),mask.as_slice()];let p=proof(ports,mode,iv,domain);
   assert!(accepts(n,mode,iv,domain,&p,ports));positive+=1;
   assert!(!accepts(n+1,mode,iv,domain,&p,ports));negative+=1;
   let mut extra=p.clone();extra.push(0);assert!(!accepts(n,mode,iv,domain,&extra,ports));negative+=1;
   for bit in [0,1,31,32,62,63]{
    let mut wrong=mask.clone();wrong[n-1]^=1u64<<bit;
    let badports=[amount.as_slice(),wrong.as_slice()];let bad=proof(badports,mode,iv,domain);
    assert!(!accepts(n,mode,iv,domain,&bad,badports));negative+=1;
   }
  }
  for high in [64u64,1u64<<63]{
   let amount=[high];let mask=[expected(0,mode)];let ports=[amount.as_slice(),mask.as_slice()];
   let p=proof(ports,mode,iv,domain);assert!(!accepts(1,mode,iv,domain,&p,ports));negative+=1;
  }
 }
 println!("{positive} valid mask protocol cases accepted across both modes and all 64 amounts; {negative} mask/mode/count/range/trailing-data controls rejected; {geometry} field shift/funnel/geometric identities passed");
}
