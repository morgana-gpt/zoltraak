//! Static advice declarations and the WG1 state boundary.
use super::*;

#[doc(hidden)]
pub use zoltraak_witness_runtime::discovery::Execution as __Execution;
pub use zoltraak_witness_runtime::discovery::{
    AdviceValue, Dispatch, Instance, Pending, Port, Scheduler, Sender, Spawn, SpawnExt, channel,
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
    pub deferred: bool,
    pub local_inputs: Vec<usize>,
    pub local_outputs: Vec<usize>,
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
            deferred: false,
            local_inputs: vec![],
            local_outputs: vec![],
        });
        results.map(|x| x.expression)
    }
}

/// A linear handle passed between WG1 advice sites. It has no witness slot.
pub struct Local<T> {
    owner: usize,
    index: usize,
    marker: std::marker::PhantomData<T>,
}
impl<C> Builder<'_, C> {
    #[doc(hidden)]
    pub fn take_local<T>(&self, local: Local<T>) -> usize {
        assert_eq!(local.owner, self.owner, "foreign WG1 local");
        local.index
    }
    #[doc(hidden)]
    pub fn deferred_site(&mut self, inputs: Vec<usize>) {
        let site = self.data.ir.advice.last_mut().unwrap();
        assert!(site.decl.stateful);
        site.deferred = true;
        site.local_inputs = inputs;
    }
    #[doc(hidden)]
    pub fn local<T>(&mut self) -> Local<T> {
        let ir = &mut self.data.ir;
        let index = ir.locals;
        ir.locals += 1;
        ir.advice.last_mut().unwrap().local_outputs.push(index);
        Local {
            owner: self.owner,
            index,
            marker: std::marker::PhantomData,
        }
    }
}
