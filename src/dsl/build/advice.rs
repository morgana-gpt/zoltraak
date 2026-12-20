//! Static advice declarations and the WG1 state boundary.
use super::*;

pub use zoltraak_witness_runtime::discovery::{
    AdviceValue, HasScheduler, Instance, Scheduler, Spawn,
};
#[doc(hidden)]
pub use zoltraak_witness_runtime::discovery::{decode as decode_advice, encode as encode_advice};

/// Select the type using a path visible from both the program and generated crate.
#[macro_export]
macro_rules! component_id_type {
    ($ty:ty) => {
        $crate::dsl::build::IdType::new::<$ty>(stringify!($ty))
    };
}
pub use crate::component_id_type;

#[derive(Debug, Clone, Copy)]
pub struct IdType {
    pub(crate) path: &'static str,
    pub(crate) n: usize,
}
impl IdType {
    pub const fn n(self) -> usize {
        self.n
    }
    #[doc(hidden)]
    pub const fn new<T: AdviceValue>(path: &'static str) -> Self {
        Self { path, n: T::N }
    }
}

#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct Advice {
    pub path: &'static str,
    /// Path to the capability trait exported at the advice definition site.
    pub requirement: Option<&'static str>,
    pub uses_id: bool,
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
    pub fn advise<const M: usize, const N: usize>(
        &mut self,
        decl: Advice,
        args: [AffineUN; M],
        inputs: [usize; M],
        outputs: [usize; N],
    ) -> [AffineUN; N] {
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
        results
    }
}
