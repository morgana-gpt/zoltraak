//! Static advice declarations and the WG1 state boundary.
use super::*;

pub use zoltraak_witness_runtime::discovery::{HasScheduler, Instance, Scheduler, Spawn};

#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub enum Shape {
    Scalar,
    Tuple,
    Array,
}

#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct Advice {
    pub path: &'static str,
    /// Path to the capability trait exported at the advice definition site.
    pub requirement: Option<&'static str>,
    pub inputs: &'static [usize],
    pub borrowed: &'static [bool],
    pub outputs: &'static [usize],
    pub shape: Shape,
}

#[derive(Debug)]
pub(super) struct Site {
    pub decl: Advice,
    pub args: Vec<AffineUN>,
    pub results: Vec<AffineUN>,
}
impl Builder {
    /// Used by the typed constructor emitted by #[advice].
    #[doc(hidden)]
    pub fn advise<const N: usize>(&mut self, decl: Advice, args: &[AffineUN]) -> [AffineUN; N] {
        assert_eq!(args.len(), decl.inputs.len(), "advice arity");
        for (&x, &n) in args.iter().zip(decl.inputs) {
            self.validate(x);
            assert_eq!(x.n, n, "advice argument width for {}", decl.path);
        }
        assert_eq!(N, decl.outputs.len());
        let results = std::array::from_fn(|i| self.witness(decl.outputs[i]));
        self.data.graph.advice.push(Site {
            decl,
            args: args.to_vec(),
            results: results.to_vec(),
        });
        results
    }
}
