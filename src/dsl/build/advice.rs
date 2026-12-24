//! Static advice declarations and the WG1 state boundary.
use super::*;

#[doc(hidden)]
pub use zoltraak_witness_runtime::discovery::Execution as __Execution;
pub use zoltraak_witness_runtime::discovery::{
    AdviceValue, Deliver, Destination, Dispatch, Frozen, Instance, Lane, Persistent, Plan, Port,
    Scheduler, Spawn, SpawnExt, SplitDelivery,
};
#[doc(hidden)]
pub use zoltraak_witness_runtime::discovery::{
    StaticDestination, StaticWords, decode as decode_advice, encode as encode_advice,
    encode_generated,
};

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
    Resolve,
    Immediate,
    /// Immediate mutation, sequenced with the other ordered sites in this frame.
    Ordered,
    Deferred,
    Call,
    /// A pure backend permutation. Can use a direct call or a scheduled reply.
    Keccak,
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

    #[doc(hidden)]
    pub fn ordered_site(&mut self) {
        let site = self.data.ir.advice.last_mut().unwrap();
        assert!(site.decl.stateful && site.kind == SiteKind::Immediate);
        site.kind = SiteKind::Ordered;
    }
}

/// Declare a statically dispatched read of a program-owned array of words.
/// Only the key is encoded in the advice record.
#[macro_export]
macro_rules! persistent {
    ($vis:vis $name:ident, $key:ty, $words:expr $(,)?) => {
        $vis mod $name {
            use super::*;
            use $crate::dsl::build::{Advice, AdviceValue, Builder, Config, Persistent, Val};
            type Value = [u64; $words];
            type State = <$key as Persistent<Value>>::State;
            pub fn resolve<'a>(state: &'a State, key: &[u64; <$key as AdviceValue>::BITS.div_ceil(64)]) -> &'a Value {
                let key = <$key as AdviceValue>::decode(key);
                Persistent::<Value>::resolve(&key, state)
            }
            pub fn apply<C: Config>(b: &mut Builder<C>, key: impl Into<Val>) -> Val {
                let [value] = b.advise(Advice {
                    path: module_path!(),
                    stateful: false,
                    widths: vec![],
                }, [key.into()], [<$key as AdviceValue>::BITS], [64 * ($words)]);
                b.persistent_site();
                value
            }
        }
    };
}
pub use crate::persistent;
impl<C: Config> Builder<'_, C> {
    #[doc(hidden)]
    pub fn persistent_site(&mut self) {
        let site = self.data.ir.advice.last_mut().unwrap();
        assert!(!site.decl.stateful);
        site.kind = SiteKind::Resolve;
    }
}

impl BuiltProgram {
    pub(super) fn persistent(&self) -> bool {
        self.components
            .iter()
            .any(|c| c.ir.advice.iter().any(|s| s.kind == SiteKind::Resolve))
    }
    pub(super) fn emit_generate(&self, out: &mut String, words: usize) {
        use std::fmt::Write;
        let (ty, records) = if self.persistent() {
            out.push_str("pub type FrozenRecords = ::rcs::dsl::build::Frozen<State>;\n");
            ("FrozenRecords", "FrozenRecords::new(state, records)")
        } else {
            ("Vec<Instance>", "records")
        };
        writeln!(out, r#"pub fn generate() -> ({ty}, [u64; {words}]) {{
            let mut state = State::default();
            let (records, outputs) = wg1(&mut state, Target::inputs().as_ref().try_into().expect("WG1 input word count"));
            ({records}, outputs)
        }}"#).unwrap();
    }
}
