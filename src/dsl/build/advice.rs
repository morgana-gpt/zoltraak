//! Static advice declarations and the WG1 state boundary.
use super::*;

#[doc(hidden)]
pub use zoltraak_witness_runtime::discovery::Execution as __Execution;
pub use zoltraak_witness_runtime::discovery::{
    AdviceValue, Deliver, Destination, Dispatch, Instance, Lane, Plan, Port, Scheduler, Spawn,
    SpawnExt,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SiteKind {
    Immediate,
    Deferred,
    Call,
}

#[derive(Debug)]
pub(super) struct Site {
    pub native_args: bool,
    pub decl: Advice,
    pub args: Vec<AffineUN>,
    pub results: Vec<Val>,
    pub kind: SiteKind,
}
impl<C: super::Config> Builder<'_, C> {
    /// Used by the typed constructor emitted by #[advice].
    #[doc(hidden)]
    pub fn advise<const M: usize, const N: usize>(
        &mut self,
        decl: Advice,
        args: [Val; M],
        inputs: [usize; M],
        outputs: [usize; N],
    ) -> [Val; N] {
        let args = args.map(|x| x.expression);
        for &n in decl.widths.iter().chain(&inputs).chain(&outputs) {
            assert!(
                (1..=uint::MAX_BITS).contains(&n),
                "unsupported U<{n}> for {}",
                decl.path
            );
        }
        for (&x, n) in args.iter().zip(inputs) {
            self.validate(x);
            assert_eq!(x.bits, n, "advice argument width for {}", decl.path);
        }
        let results = std::array::from_fn(|i| self.private(outputs[i]));
        self.data.ir.advice.push(Site {
            decl,
            args: args.to_vec(),
            results: results.to_vec(),
            kind: SiteKind::Immediate,
            native_args: false,
        });
        results
    }
}

impl<C: super::Config> Builder<'_, C> {
    #[doc(hidden)]
    pub fn native_arguments(&mut self) {
        self.data.ir.advice.last_mut().unwrap().native_args = true;
    }

    #[doc(hidden)]
    pub fn deferred_site(&mut self) {
        let site = self.data.ir.advice.last_mut().unwrap();
        assert!(site.decl.stateful);
        site.kind = SiteKind::Deferred;
    }
}
