pub use rcs::{E,K,Digest,Statement};
#[path="/home/codex/work/lean-agents/word-resource-permutation/src/error.rs"] pub mod error;
pub use error::{Error,ErrorPath,ErrorType,Result};
#[path="/home/codex/work/lean-agents/word-resource-permutation/src/transcript.rs"] pub mod transcript;
mod verifier {
 pub type Verification<T> = std::ops::ControlFlow<(),T>;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/verifier/protocol.rs"] pub mod protocol;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/verifier/sumcheck.rs"] pub mod sumcheck;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/verifier/product.rs"] pub mod product;
 mod native {
  use super::{protocol::Transcript,Verification};
  use crate::{E,transcript::ProofTranscript,error::{transcript_control,require_predicate}};
  impl Transcript for ProofTranscript<'_> {
    type F = E;
    #[cfg(feature = "bitz")]
    fn mul256(&mut self, live: usize, recursive: bool)
        -> Verification<Vec<super::sumcheck::EvaluationClaim<E>>> {
        super::bitz::verify(self, live, recursive)
    }
    fn next_scalar(&mut self) -> Verification<E> {
        transcript_control(ProofTranscript::next_scalar(self))
    }
    fn next_scalars(&mut self, n: usize) -> Verification<Vec<E>> {
        transcript_control(ProofTranscript::next_scalars(self, n))
    }
    fn sample(&mut self) -> E {
        ProofTranscript::sample(self)
    }
    fn samples(&mut self, n: usize) -> Vec<E> {
        ProofTranscript::samples(self, n)
    }
    fn grind_check(&mut self, bits: u32) -> Verification<()> {
        transcript_control(ProofTranscript::grind_check(self, bits))
    }
    fn check_equal(&mut self, left: E, right: E, _label: &'static str) -> Verification<()> {
        require_predicate(left == right)
    }
    fn sumcheck_round_poly(
        &mut self,
        count: usize,
        claim: E,
        equality: Option<E>,
    ) -> Verification<Vec<E>> {
        transcript_control(ProofTranscript::sumcheck_round_poly(
            self, count, claim, equality,
        ))
    }
}
 }
 pub mod prover {
  use primitives::field::F128;
  pub(crate) fn native(x: crate::E) -> F128 {
    F128::new(x.c0, x.c1)
}
pub(crate) fn scalar(x: F128) -> crate::E {
    crate::E::new(x.c0, x.c1)
}
pub(crate) fn eq_index(p: &[F128], i: usize) -> F128 {
    p.iter().enumerate().fold(F128::ONE, |v, (b, &r)| {
        v * if i >> b & 1 == 1 { r } else { F128::ONE + r }
    })
}
 }
}
mod kernels { #[path="/home/codex/work/lean-agents/word-resource-permutation/.local/permutation-source-check/product_gkr.rs"] pub mod product_gkr; }
mod word_chiplets {
 pub mod word_opening { pub use rcs::word_chiplets::word_opening::*; }
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/word_chiplets/weight_table.rs"] mod weight_table;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/word_chiplets/matrix.rs"] pub mod matrix;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/word_chiplets/tiling.rs"] pub mod tiling;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/word_chiplets/primary.rs"] pub mod primary;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/word_chiplets/dyadic.rs"] pub mod dyadic;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/word_chiplets/functional.rs"] pub mod functional;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/word_chiplets/challenge.rs"] pub mod challenge;
 #[path="/home/codex/work/lean-agents/word-resource-permutation/src/word_chiplets/permutation.rs"] pub mod permutation;
}
