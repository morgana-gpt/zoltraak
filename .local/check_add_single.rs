pub use leanvm_verifier::{E,K,Digest};
#[path="/home/codex/work/lean-agents/word-add-single/src/error.rs"]pub mod error;
pub use error::{Error,ErrorPath,Result};
#[path="/home/codex/work/lean-agents/word-add-single/src/transcript.rs"]pub mod transcript;
pub mod verifier {
 pub(crate)type Verification<T=()>=std::ops::ControlFlow<(),T>;
 #[path="/home/codex/work/lean-agents/word-add-single/src/verifier/protocol.rs"]pub mod protocol;
 #[path="/home/codex/work/lean-agents/word-add-single/src/verifier/rs64.rs"]pub mod rs64;
 pub mod prover {
  use primitives::field::{F64,F128};
  use primitives::multilinear::eq_table;
  pub(crate) fn native(x:crate::E)->F128{F128::new(x.c0,x.c1)}
  pub(crate) fn scalar(x:F128)->crate::E{crate::E::new(x.c0,x.c1)}
  #[path="/home/codex/work/lean-agents/word-add-single/src/verifier/prover/rs64.rs"]pub mod rs64;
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
 #[path="/home/codex/work/lean-agents/word-add-single/src/word_chiplets/weight_table.rs"]pub mod weight_table;
 #[path="/home/codex/work/lean-agents/word-add-single/src/word_chiplets/relations.rs"]pub mod relations;
 #[path="/home/codex/work/lean-agents/word-add-single/src/word_chiplets/add64.rs"]pub mod add64;
 #[path="/home/codex/work/lean-agents/word-add-single/src/word_chiplets/bit_bridge.rs"]pub mod bit_bridge;
 #[path="/home/codex/work/lean-agents/word-add-single/src/word_chiplets/and64.rs"]pub mod and64;
}



use primitives::transcript::ProverState;
use word_chiplets::{add64,relations::uniform_add64_holds};
fn step(seed:&mut u64)->u64{*seed^=*seed<<13;*seed^=*seed>>7;*seed^=*seed<<17;*seed}
fn proof(ports:&[Vec<u64>;5],iv:Digest,domain:Digest)->Vec<u8>{
 let mut ps=ProverState::new(iv.words(),domain.words());
 add64::prove(ports.each_ref().map(Vec::as_slice),&mut ps).unwrap();ps.into_proof()
}
fn accepts(count:usize,iv:Digest,domain:Digest,proof:&[u8],ports:&[Vec<u64>;5])->bool{
 let mut t=leanvm_verifier::transcript::Transcript::new(proof,iv,domain,true);
 let Ok(claim)=add64::read(count,&mut t)else{return false};
 t.finish().is_ok()&&claim.evaluate_ports(ports.each_ref().map(Vec::as_slice)).is_ok_and(|v|v==claim.target)
}
fn integer_relation([a,b,sum,outgoing,residual]:[u64;5])->bool{
 let cin=(a^b^sum)&1;
 residual&1==0&&a as u128+b as u128+cin as u128==sum as u128+(((outgoing&1)as u128)<<64)
}
fn main(){
 parallel::set_num_threads(4);parallel::init();
 let iv=Digest([31;32]);let domain=Digest([59;32]);let mut seed=0x73696e676c656164;
 let mut positives=0;let mut negatives=0;let mut native=0;
 for count in [1usize,3,64,65,129]{for first in [false,true]{
  let mut ports:[Vec<u64>;5]=std::array::from_fn(|_|Vec::new());
  for i in 0..count{
   let a=step(&mut seed);let b=step(&mut seed);let cin=(i as u64)&1;
   let total=a as u128+b as u128+cin as u128;let sum=total as u64;
   let row=[a,b,sum,(step(&mut seed)&!1)|(total>>64)as u64,if first{a^b^sum^cin}else{0}];
   assert!(uniform_add64_holds(row));assert!(integer_relation(row));native+=1;
   for j in 0..5{ports[j].push(row[j]);}
  }
  let generated=proof(&ports,iv,domain);
  assert!(accepts(count,iv,domain,&generated,&ports));positives+=1;
  assert!(!accepts(count+1,iv,domain,&generated,&ports));negatives+=1;
  assert!(!accepts(count,Digest([32;32]),domain,&generated,&ports));negatives+=1;
  let mut trailing=generated.clone();trailing.push(0);assert!(!accepts(count,iv,domain,&trailing,&ports));negatives+=1;
  for (port,bit) in [(2,63),(3,0),(4,0)]{
   let mut bad=ports.clone();bad[port][count-1]^=1u64<<bit;
   let bad_proof=proof(&bad,iv,domain);assert!(!accepts(count,iv,domain,&bad_proof,&bad));negatives+=1;
  }
  for port in [3,4]{
   let mut changed=ports.clone();changed[port][count-1]^=1u64<<63;
   assert!(!accepts(count,iv,domain,&generated,&changed));negatives+=1;
   let changed_proof=proof(&changed,iv,domain);assert!(accepts(count,iv,domain,&changed_proof,&changed));positives+=1;
  }
 }}
 for i in 0..100000{
  let a=step(&mut seed);let b=step(&mut seed);let cin=step(&mut seed)&1;
  let total=a as u128+b as u128+cin as u128;
  let mut row=[a,b,total as u64,(step(&mut seed)&!1)|(total>>64)as u64,step(&mut seed)&!1];
  assert!(uniform_add64_holds(row));assert!(integer_relation(row));native+=1;
  row[(i%5)as usize]^=step(&mut seed);
  assert_eq!(uniform_add64_holds(row),integer_relation(row));native+=1;
 }
 for a in [0u64,1,u64::MAX,1<<63]{for b in [0u64,1,u64::MAX,1<<63]{for cin in [0u64,1]{
  let total=a as u128+b as u128+cin as u128;
  let row=[a,b,total as u64,(total>>64)as u64,a^b^(total as u64)^cin];
  assert!(uniform_add64_holds(row));assert!(integer_relation(row));native+=1;
 }}}
 println!("{positives} valid actual single-Add RS64 transcripts; {negatives} carry/residual/sum/count/domain/trailing/raw-binding controls rejected; {native} native relations matched independent u128 integer arithmetic. Both outgoing and residual upper bits remain unconstrained by the relation but authenticated by raw opening.");
}
