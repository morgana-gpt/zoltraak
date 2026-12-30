pub use leanvm_verifier::{E,K,Digest};
#[path="/home/codex/work/lean-agents/word-add-four/src/error.rs"]pub mod error;
pub use error::{Error,ErrorPath,Result};
#[path="/home/codex/work/lean-agents/word-add-four/src/transcript.rs"]pub mod transcript;
pub mod verifier {
 pub(crate)type Verification<T=()>=std::ops::ControlFlow<(),T>;
 #[path="/home/codex/work/lean-agents/word-add-four/src/verifier/protocol.rs"]pub mod protocol;
 #[path="/home/codex/work/lean-agents/word-add-four/src/verifier/rs64.rs"]pub mod rs64;
 pub mod prover {
  use primitives::field::{F64,F128};
  use primitives::multilinear::eq_table;
  pub(crate) fn native(x:crate::E)->F128{F128::new(x.c0,x.c1)}
  pub(crate) fn scalar(x:F128)->crate::E{crate::E::new(x.c0,x.c1)}
  #[path="/home/codex/work/lean-agents/word-add-four/src/verifier/prover/rs64.rs"]pub mod rs64;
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
 #[path="/home/codex/work/lean-agents/word-add-four/src/word_chiplets/weight_table.rs"]pub mod weight_table;
 #[path="/home/codex/work/lean-agents/word-add-four/src/word_chiplets/relations.rs"]pub mod relations;
 #[path="/home/codex/work/lean-agents/word-add-four/src/word_chiplets/add64.rs"]pub mod add64;
 #[path="/home/codex/work/lean-agents/word-add-four/src/word_chiplets/bit_bridge.rs"]pub mod bit_bridge;
 #[path="/home/codex/work/lean-agents/word-add-four/src/word_chiplets/and64.rs"]pub mod and64;
}


use primitives::transcript::ProverState;
use word_chiplets::{add64, relations::{AddBoundary,add64_boundary_holds}};
fn step(seed:&mut u64)->u64{*seed^=*seed<<13;*seed^=*seed>>7;*seed^=*seed<<17;*seed}
fn proof(ports:&[Vec<u64>], boundary:AddBoundary,iv:Digest,domain:Digest)->Vec<u8>{
 let mut ps=ProverState::new(iv.words(),domain.words());
 let ports:Vec<_>=ports.iter().map(Vec::as_slice).collect();
 add64::prove(&ports,boundary,&mut ps).unwrap();ps.into_proof()
}
fn accepts(count:usize,boundary:AddBoundary,iv:Digest,domain:Digest,proof:&[u8],ports:&[Vec<u64>])->bool{
 let mut t=leanvm_verifier::transcript::Transcript::new(proof,iv,domain,true);
 let Ok(claim)=add64::read(count,boundary,&mut t)else{return false};
 let ports:Vec<_>=ports.iter().map(Vec::as_slice).collect();
 t.finish().is_ok()&&claim.evaluate_ports(&ports).is_ok_and(|v|v==claim.target)
}
fn main(){
 parallel::set_num_threads(4);parallel::init();
 let iv=Digest([29;32]);let domain=Digest([53;32]);let mut seed=0x6164645f666f7572;
 let forms=[AddBoundary{bind_initial:false,bind_outgoing:false},AddBoundary{bind_initial:true,bind_outgoing:false},AddBoundary{bind_initial:false,bind_outgoing:true},AddBoundary{bind_initial:true,bind_outgoing:true}];
 let mut positives=0;let mut negatives=0;let mut native=0;
 for count in [1usize,3,64,65,129]{for boundary in forms{
  let mut ports=vec![Vec::new();boundary.ports()];
  for _ in 0..count{
   let a=step(&mut seed);let b=step(&mut seed);let cin=step(&mut seed)&1;
   let total=a as u128+b as u128+cin as u128;
   ports[0].push(a);ports[1].push(b);ports[2].push(total as u64);
   if let Some(p)=boundary.initial_port(){ports[p].push((step(&mut seed)&!1)|cin);}
   if let Some(p)=boundary.outgoing_port(){ports[p].push((step(&mut seed)&!1)|(total>>64)as u64);}
  }
  for i in 0..count{let row:Vec<_>=ports.iter().map(|p|p[i]).collect();assert!(add64_boundary_holds(&row,boundary));native+=1;}
  let generated=proof(&ports,boundary,iv,domain);
  assert!(accepts(count,boundary,iv,domain,&generated,&ports));positives+=1;
  assert!(!accepts(count+1,boundary,iv,domain,&generated,&ports));negatives+=1;
  for other in forms{if other!=boundary{assert!(!accepts(count,other,iv,domain,&generated,&ports));negatives+=1;}}
  let mut trailing=generated.clone();trailing.push(0);assert!(!accepts(count,boundary,iv,domain,&trailing,&ports));negatives+=1;
  let mut bad=ports.clone();bad[2][count-1]^=1u64<<63;
  let bad_proof=proof(&bad,boundary,iv,domain);assert!(!accepts(count,boundary,iv,domain,&bad_proof,&bad));negatives+=1;
  for carry_port in [boundary.initial_port(),boundary.outgoing_port()].into_iter().flatten(){
   let mut bad=ports.clone();bad[carry_port][count-1]^=1;
   let bad_proof=proof(&bad,boundary,iv,domain);assert!(!accepts(count,boundary,iv,domain,&bad_proof,&bad));negatives+=1;
   let mut changed=ports.clone();changed[carry_port][count-1]^=1u64<<63;
   assert!(!accepts(count,boundary,iv,domain,&generated,&changed));negatives+=1;
   let changed_proof=proof(&changed,boundary,iv,domain);assert!(accepts(count,boundary,iv,domain,&changed_proof,&changed));positives+=1;
  }
 }}
 for boundary in forms{for _ in 0..25000{
  let a=step(&mut seed);let b=step(&mut seed);let cin=step(&mut seed)&1;let total=a as u128+b as u128+cin as u128;
  let mut ports=vec![a,b,total as u64];
  if boundary.bind_initial{ports.push((step(&mut seed)&!1)|cin);}
  if boundary.bind_outgoing{ports.push((step(&mut seed)&!1)|(total>>64)as u64);}
  assert!(add64_boundary_holds(&ports,boundary));native+=1;
  if let Some(p)=boundary.initial_port(){ports[p]^=1;assert!(!add64_boundary_holds(&ports,boundary));ports[p]^=1;}
  if let Some(p)=boundary.outgoing_port(){ports[p]^=1;assert!(!add64_boundary_holds(&ports,boundary));}
 }}
 println!("{positives} valid actual RS64 four-form Add transcripts; {negatives} invalid carry/sum/count/mode/trailing/source-binding controls rejected; {native} native u128 arithmetic rows checked. Upper carry bits are accepted by the relation and remain authenticated by the raw opening.");
}
