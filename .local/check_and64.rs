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
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/bit_bridge.rs"]pub mod bit_bridge;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/and64.rs"]pub mod and64;
}

use primitives::transcript::ProverState;
use word_chiplets::and64;
fn step(seed:&mut u64)->u64{*seed^=*seed<<13;*seed^=*seed>>7;*seed^=*seed<<17;*seed}
fn accepts(count:usize,iv:Digest,domain:Digest,proof:&[u8],ports:[&[u64];3])->bool{
 let mut t=leanvm_verifier::transcript::Transcript::new(proof,iv,domain,true);
 let Ok(claim)=and64::read(count,&mut t) else{return false};
 t.finish().is_ok()&&claim.evaluate_ports(ports).unwrap()==claim.target
}
fn main(){
 parallel::set_num_threads(2);parallel::init();
 let mut seed=0x616e6436345f7631;
 let iv=Digest([13;32]);let domain=Digest([37;32]);
 let mut positives=0;let mut negatives=0;
 for count in [1usize,3,63,64,65,127,128,129,257,1000,1025,4097,8193]{
  let a:Vec<_>=(0..count).map(|_|step(&mut seed)).collect();
  let b:Vec<_>=(0..count).map(|_|step(&mut seed)).collect();
  let c:Vec<_>=a.iter().zip(&b).map(|(&a,&b)|a&b).collect();
  let mut ps=ProverState::new(iv.words(),domain.words());
  let claim=and64::prove([&a,&b,&c],&mut ps).unwrap();
  assert_eq!(claim.evaluate_ports([&a,&b,&c]).unwrap(),claim.target);
  let proof=ps.into_proof();
  let phase=std::env::var("AND_PHASE").unwrap_or("before".into());
  let dir=format!(".local/and64-{phase}-proofs");std::fs::create_dir_all(&dir).unwrap();
  std::fs::write(format!("{dir}/{count}.proof"),&proof).unwrap();
  let mut t=leanvm_verifier::transcript::Transcript::new(&proof,iv,domain,true);
  let read=and64::read(count,&mut t).unwrap();
  assert_eq!(read,claim);t.finish().unwrap();
  assert!(accepts(count,iv,domain,&proof,[&a,&b,&c]));positives+=1;
  assert!(!accepts(count+1,iv,domain,&proof,[&a,&b,&c]));negatives+=1;
  assert!(!accepts(count,iv,Digest([38;32]),&proof,[&a,&b,&c]));negatives+=1;
  let mut extra=proof.clone();extra.push(0);
  assert!(!accepts(count,iv,domain,&extra,[&a,&b,&c]));negatives+=1;
  let mut tampered=proof.clone();tampered[0]^=1;
  assert!(!accepts(count,iv,domain,&tampered,[&a,&b,&c]));negatives+=1;
  for index in [0,63,64,127,128,count-1].into_iter().filter(|&i|i<count){
   let mut bad=c.clone();bad[index]^=1u64<<(index%64);
   let mut ps=ProverState::new(iv.words(),domain.words());
   and64::prove([&a,&b,&bad],&mut ps).unwrap();
   let badproof=ps.into_proof();
   assert!(!accepts(count,iv,domain,&badproof,[&a,&b,&bad]));negatives+=1;
  }
 }
 println!("{positives} actual RS64 local AND transcripts accepted with exact word-claim closure; {negatives} wrong products/domain/count/header/trailing-data controls rejected");
}
