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
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/relations.rs"]pub mod relations;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/add64.rs"]pub mod add64;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/bit_bridge.rs"]pub mod bit_bridge;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/word_chiplets/and64.rs"]pub mod and64;
}

use primitives::transcript::ProverState;
use word_chiplets::{add64,relations::{Add64Layout,AddExit}};
fn step(seed:&mut u64)->u64{*seed^=*seed<<13;*seed^=*seed>>7;*seed^=*seed<<17;*seed}
fn accepts(count:usize,layout:Add64Layout,iv:Digest,domain:Digest,proof:&[u8],ports:[&[u64];4])->bool{
 let mut t=leanvm_verifier::transcript::Transcript::new(proof,iv,domain,true);
 let Ok(claim)=add64::read(count,layout,&mut t)else{return false};
 t.finish().is_ok()&&claim.evaluate_ports(ports).unwrap()==claim.target
}
fn proof(ports:[&[u64];4],layout:Add64Layout,iv:Digest,domain:Digest)->Vec<u8>{
 let mut ps=ProverState::new(iv.words(),domain.words());
 add64::prove(ports,layout,&mut ps).unwrap();ps.into_proof()
}
fn main(){
 parallel::set_num_threads(2);parallel::init();
 let mut seed=0x61646436345f7631;
 let iv=Digest([23;32]);let domain=Digest([47;32]);
 let mut positives=0;let mut negatives=0;
 for count in [1usize,3,64,65,129,4097]{
  for initial in [None,Some(false),Some(true)]{
   for exit in [AddExit::Continue,AddExit::Modular,AddExit::BindBoolean]{
    let layout=Add64Layout{initial_carry:initial,exit};
    let a:Vec<_>=(0..count).map(|_|step(&mut seed)).collect();
    let b:Vec<_>=(0..count).map(|_|step(&mut seed)).collect();
    let mut sums=Vec::with_capacity(count);let mut next=Vec::with_capacity(count);
    for i in 0..count{
     let cin=initial.unwrap_or(step(&mut seed)&1!=0);
     let total=a[i]as u128+b[i]as u128+u128::from(cin);
     sums.push(total as u64);
     next.push(match exit{
      AddExit::Continue=>(step(&mut seed)&!1)|(total>>64)as u64,
      AddExit::Modular=>step(&mut seed),
      AddExit::BindBoolean=>(total>>64)as u64,
     });
    }
    let ports=[a.as_slice(),b.as_slice(),sums.as_slice(),next.as_slice()];
    for i in 0..count{assert!(word_chiplets::relations::add64_holds(a[i],b[i],sums[i],next[i],layout));}
    let generated=proof(ports,layout,iv,domain);
    assert!(accepts(count,layout,iv,domain,&generated,ports));positives+=1;
    assert!(!accepts(count+1,layout,iv,domain,&generated,ports));negatives+=1;
    let wronglayout=Add64Layout{initial_carry:Some(!initial.unwrap_or(false)),exit};
    assert!(!accepts(count,wronglayout,iv,domain,&generated,ports));negatives+=1;
    let mut appended=generated.clone();appended.push(0);
    assert!(!accepts(count,layout,iv,domain,&appended,ports));negatives+=1;
    let mut wrongsum=sums.clone();wrongsum[count-1]^=1u64<<63;
    let badports=[a.as_slice(),b.as_slice(),wrongsum.as_slice(),next.as_slice()];
    let badproof=proof(badports,layout,iv,domain);
    assert!(!accepts(count,layout,iv,domain,&badproof,badports));negatives+=1;
    if exit!=AddExit::Modular{
     let mut badnext=next.clone();badnext[count-1]^=1;
     let badports=[a.as_slice(),b.as_slice(),sums.as_slice(),badnext.as_slice()];
     let badproof=proof(badports,layout,iv,domain);
     assert!(!accepts(count,layout,iv,domain,&badproof,badports));negatives+=1;
    }
    if exit==AddExit::BindBoolean{
     let mut badnext=next.clone();badnext[count-1]|=1u64<<16;
     let badports=[a.as_slice(),b.as_slice(),sums.as_slice(),badnext.as_slice()];
     let badproof=proof(badports,layout,iv,domain);
     assert!(!accepts(count,layout,iv,domain,&badproof,badports));negatives+=1;
    }
    if let Some(cin)=initial{
     let mut badsum=Vec::with_capacity(count);let mut badnext=Vec::with_capacity(count);
     for i in 0..count{
      let total=a[i]as u128+b[i]as u128+u128::from(!cin);
      badsum.push(total as u64);
      badnext.push(match exit{AddExit::Continue|AddExit::BindBoolean=>(total>>64)as u64,AddExit::Modular=>0});
     }
     let badports=[a.as_slice(),b.as_slice(),badsum.as_slice(),badnext.as_slice()];
     let badproof=proof(badports,layout,iv,domain);
     assert!(!accepts(count,layout,iv,domain,&badproof,badports));negatives+=1;
    }
   }
  }
 }
 println!("{positives} actual RS64 local addition transcripts accepted across all9 public boundary modes; {negatives} sum/carry/non-Boolean/initial-carry/header/count/trailing-data controls rejected");
}
