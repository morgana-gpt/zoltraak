//! Static advice declarations and the WG1 state boundary.
use super::*;

#[doc(hidden)]
pub use zoltraak_witness_runtime::discovery::Execution as __Execution;
pub use zoltraak_witness_runtime::discovery::{
    AdviceValue, Dispatch, Instance, Scheduler, Spawn, SpawnExt,
};
#[doc(hidden)]
pub use zoltraak_witness_runtime::discovery::{decode as decode_advice, encode as encode_advice};

#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct Advice {
    pub path: &'static str,
    pub stateful: bool,
    /// Concrete const arguments for the generated invoke adapter.
    pub widths: Vec<usize>,
}

#[derive(Debug)]
pub(super) struct Site {
    pub decl: Advice,
    pub args: Vec<AffineUN>,
    pub results: Vec<WitnessUN>,
}
impl<C> Builder<'_, C> {
    /// Used by the typed constructor emitted by #[advice].
    #[doc(hidden)]
    pub fn advise<const M: usize, const N: usize>(
        &mut self,
        decl: Advice,
        args: [AffineUN; M],
        inputs: [usize; M],
        outputs: [usize; N],
    ) -> [AffineUN; N] {
        for &n in &decl.widths {
            assert!(n <= uint::MAX_N, "unsupported U<{n}> for {}", decl.path);
        }
        for (&x, n) in args.iter().zip(inputs) {
            self.validate(x);
            assert_eq!(x.n, n, "advice argument width for {}", decl.path);
        }
        let results = std::array::from_fn(|i| self.witness(outputs[i]));
        self.data.ir.advice.push(Site {
            decl,
            args: args.to_vec(),
            results: results.to_vec(),
        });
        results.map(|x| x.expression)
    }
}
