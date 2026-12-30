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
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/boolean_gkr.rs"]pub mod boolean_gkr;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/narrow21.rs"]pub mod narrow21;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/relations.rs"]pub mod relations;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/add64.rs"]pub mod add64;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/bit_bridge.rs"]pub mod bit_bridge;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/and64.rs"]pub mod and64;
}

use primitives::transcript::ProverState;
use word_chiplets::narrow21;
fn step(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn accepts(count:usize,iv:Digest,domain:Digest,proof:&[u8],ports:[&[u64];3])->bool{
 let mut t=leanvm_verifier::transcript::Transcript::new(proof,iv,domain,true);
 let Ok(claim)=narrow21::read(count,&mut t)else{return false};
 t.finish().is_ok()&&claim.evaluate_ports(ports).unwrap()==claim.target
}
fn proof(ports:[&[u64];3],iv:Digest,domain:Digest)->Vec<u8>{
 let mut ps=ProverState::new(iv.words(),domain.words());
 narrow21::prove(ports,&mut ps).unwrap();ps.into_proof()
}
fn main(){
 parallel::set_num_threads(2);parallel::init();
 let mut seed=0x6e6172726f773231;
 let iv=Digest([29;32]);let domain=Digest([53;32]);
 let mut positives=0;let mut negatives=0;
 for count in [1usize,3,65,129,257]{
  let a:Vec<_>=(0..count).map(|_|step(&mut seed)&((1<<21)-1)).collect();
  let b:Vec<_>=(0..count).map(|_|step(&mut seed)&((1<<21)-1)).collect();
  let c:Vec<_>=a.iter().zip(&b).map(|(&a,&b)|a*b).collect();
  let ports=[a.as_slice(),b.as_slice(),c.as_slice()];
  let mut ps=ProverState::new(iv.words(),domain.words());
  let claim=narrow21::prove(ports,&mut ps).unwrap();
  assert_eq!(claim.evaluate_ports(ports).unwrap(),claim.target);
  let generated=ps.into_proof();
  assert!(accepts(count,iv,domain,&generated,ports));positives+=1;
  assert!(!accepts(count+1,iv,domain,&generated,ports));negatives+=1;
  let mut appended=generated.clone();appended.push(0);
  assert!(!accepts(count,iv,domain,&appended,ports));negatives+=1;
  for bit in [0,20,41]{
   let mut bad=c.clone();bad[count-1]^=1u64<<bit;
   let badports=[a.as_slice(),b.as_slice(),bad.as_slice()];
   let badproof=proof(badports,iv,domain);
   assert!(!accepts(count,iv,domain,&badproof,badports));negatives+=1;
  }
  let mut bad=a.clone();bad[count-1]|=1u64<<21;
  let badports=[bad.as_slice(),b.as_slice(),c.as_slice()];
  let badproof=proof(badports,iv,domain);
  assert!(!accepts(count,iv,domain,&badproof,badports));negatives+=1;
  let mut bad=c.clone();bad[count-1]|=1u64<<42;
  let badports=[a.as_slice(),b.as_slice(),bad.as_slice()];
  let badproof=proof(badports,iv,domain);
  assert!(!accepts(count,iv,domain,&badproof,badports));negatives+=1;
  println!("count {count}: valid dedicated narrow proof bytes {}",generated.len());
 }
 println!("{positives} dedicated nine-layer narrow RS64/GKR transcripts accepted with raw-word closure; {negatives} wrong products/ranges/count/trailing-data controls rejected");
}
