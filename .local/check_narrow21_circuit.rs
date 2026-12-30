pub use leanvm_verifier::{E,K,Digest};
#[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/error.rs"]pub mod error;
pub use error::{Error,ErrorPath,Result};
#[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/transcript.rs"]pub mod transcript;
pub mod verifier {
 pub(crate)type Verification<T=()>=std::ops::ControlFlow<(),T>;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/verifier/protocol.rs"]pub mod protocol;
 #[path="/home/codex/work/lean-agents/word-chiplet-algebra/src/verifier/rs64.rs"]pub mod rs64;
 pub mod prover {
  use primitives::field::F128;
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

use word_chiplets::narrow21::Narrow21Circuit;
fn step(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn main(){
 parallel::set_num_threads(2);parallel::init();
 let circuit=Narrow21Circuit::new();circuit.validate().unwrap();
 println!("layers {:?}",circuit.layers.iter().map(|l|(l.inputs,l.gates.len(),l.products())).collect::<Vec<_>>());
 let mut seed=0x6e6172726f773231u64;
 let a:Vec<_>=(0..257).map(|_|step(&mut seed)&((1<<21)-1)).collect();
 let b:Vec<_>=(0..257).map(|_|step(&mut seed)&((1<<21)-1)).collect();
 let c:Vec<_>=a.iter().zip(&b).map(|(&a,&b)|a*b).collect();
 let mut values=Narrow21Circuit::input_words([&a,&b,&c]).unwrap();
 let mut stored=values.words.len();
 for layer in &circuit.layers{values=layer.evaluate(&values).unwrap();values.validate().unwrap();stored+=values.words.len();}
 assert!(values.words.iter().flatten().all(|&w|w==0));
 for bit in 0..42{
  let bad:Vec<_>=c.iter().map(|&c|c^(1u64<<bit)).collect();
  let mut v=Narrow21Circuit::input_words([&a,&b,&bad]).unwrap();
  for layer in &circuit.layers{v=layer.evaluate(&v).unwrap();}
  for index in 0..a.len(){assert!(v.words.iter().any(|row|row[index/64]>>(index%64)&1!=0));}
 }
 println!("257 exact narrow products satisfy all43 residual bits; 10794 changed product bits yield a nonzero residual; total stored wire coordinates {stored}");
}
