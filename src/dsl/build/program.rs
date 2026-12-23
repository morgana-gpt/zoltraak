use super::*;

/// Ordinary calls use one permutation tuple. Implement the trait with an
/// empty body for the default encoding, or override both sides together.
pub trait CallConvention: Config + Sized {
    fn call_tuple(
        b: &mut Builder<Self>,
        target: AffineUN,
        args: &[AffineUN],
        results: &[AffineUN],
    ) -> Vec<AffineUN> {
        let end = b.constant(8, &[1]);
        [args, results, &[target, end]].concat()
    }
}

impl CallConvention for () {}

impl<C: CallConvention> Builder<'_, C> {
    /// Emit the caller's left tuple. The program supplies the spawn advice.
    pub fn constrain_call(&mut self, target: AffineUN, args: &[AffineUN], results: &[AffineUN]) {
        assert_eq!(target.bits(), C::COMPONENT_ID_BITS, "call target width");
        let tuple = C::call_tuple(self, target, args, results);
        self.left(&tuple);
    }
}

pub(super) type Receive<C> = fn(&mut Builder<C>, &[AffineUN], &[AffineUN]) -> Vec<AffineUN>;

/// Shared registry pass. Only affine constructors require a DSL Config.
#[doc(hidden)]
pub struct BuildPass<'a> {
    pub(in crate::dsl) cache: &'a mut AffineCache,
    pub(in crate::dsl) slots: &'a mut slots::Slots,
}
impl BuildPass<'_> {
    pub fn run<C: Config>(
        self,
        config: &C,
        inputs: fn(&Builder<C>) -> (Vec<usize>, Vec<usize>),
        build: fn(&mut Builder<C>),
        receive: Option<Receive<C>>,
    ) -> BuiltComponent {
        let mut b = Builder::new(config, &[]);
        std::mem::swap(self.slots, &mut b.slots);
        let (wtns, unconstr) = inputs(&b);
        b.allocate_inputs(&wtns);
        b.allocate_inputs(&unconstr);
        b.incoming = receive.map(|encode| (wtns.len(), encode));
        // Include unused arguments too, in signature order.
        let args: Vec<_> = (0..wtns.len())
            .map(|i| b.to_wtns(b.data.ir.inputs[i]))
            .collect();
        crate::dsl::registry::bind_ids(&mut b);
        std::mem::swap(self.cache, b.affine_cache());
        build(&mut b);
        if let Some(receive) = receive {
            let results = b
                .wtns_results
                .take()
                .expect("wtns_inputs requires wtns_return (use [] for no results)");
            let tuple = receive(&mut b, &args, &results);
            b.right(&tuple);
            b.data.ir.outputs.splice(..0, results);
        }
        std::mem::swap(self.cache, b.affine_cache());
        std::mem::swap(self.slots, &mut b.slots);
        b.finish()
    }
}

impl<C: Config> Builder<'_, C> {
    /// Argument i of the incoming call, already materialized in W.
    pub fn wtns_input(&self, i: usize) -> AffineUN {
        let (n, _) = self.incoming.expect("wtns_input requires wtns_inputs");
        self.data.ir.inputs[..n][i].expression
    }

    /// Executor-only argument i. Explicitly materializing it with to_wtns
    /// leaves the incoming call tuple unchanged.
    pub fn unconstr_input(&self, i: usize) -> Val {
        let first = self.incoming.map_or(0, |(n, _)| n);
        self.data.ir.inputs[first..][i]
    }

    /// Return the authenticated results of an incoming call, once per component.
    /// Use an empty array for a call with no authenticated results.
    pub fn wtns_return<const N: usize>(&mut self, values: [AffineUN; N]) {
        for &x in &values {
            self.validate(x);
        }
        assert!(self.incoming.is_some(), "wtns_return requires wtns_inputs");
        assert!(self.wtns_results.is_none(), "duplicate wtns_return");
        self.wtns_results = Some(values.into());
    }

    /// Append executor-only results. WG1 publishes these after the witness
    /// results, regardless of the order of the two return methods.
    pub fn unconstr_return<const N: usize>(&mut self, values: [impl Into<Val>; N]) {
        for x in values {
            let x = x.into().expression;
            self.validate(x);
            self.data.ir.outputs.push(x);
        }
    }
}

/// Public interface of the implementation crate's `Target` export.
pub trait Program {
    type Config: Config;
    type State: Default;
    /// The root's input lanes, encoded in little-endian u64 limbs.
    type Inputs: AsRef<[u64]>;

    /// Prepare resources for the entry instance, which bypasses Spawn.
    fn init_root(
        _state: &mut Self::State,
        _component: usize,
        _metadata: &'static <Self::Config as Config>::Metadata,
    ) {
    }

    /// Expected component instances per root, used only to reserve WG1 storage.
    /// Missing or underestimated counts grow normally during execution.
    fn allocation_hints() -> &'static [(usize, usize)] {
        &[]
    }

    /// Construct the component relations during code generation.
    fn build() -> BuiltProgram;
    /// Supply the entry inputs for a fresh WG1 execution.
    fn inputs() -> Self::Inputs;
}

/// Linked component relations and layouts produced by a DSL build.
pub struct BuiltProgram {
    pub root: usize,
    /// Bits needed for the largest local slot ID across all components.
    pub slot_bits: usize,
    pub(super) component_id_bits: usize,
    pub components: Vec<BuiltComponent>,
    /// Canonical Rust component identities in the dispatcher's numeric order.
    pub(crate) symbols: Vec<&'static str>,
}
impl BuiltProgram {
    pub(crate) fn link(
        root: usize,
        component_id_bits: usize,
        slot_bits: usize,
        entries: Vec<(&'static str, BuiltComponent)>,
    ) -> Self {
        let (symbols, components) = entries.into_iter().unzip();
        Self {
            root,
            slot_bits,
            component_id_bits,
            components,
            symbols,
        }
    }
}
