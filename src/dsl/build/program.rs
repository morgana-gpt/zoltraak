use super::*;

/// Normalized, inclusive dispatch ID ranges for a single linked component.
#[derive(Clone, Copy, Debug)]
pub struct ComponentIds<'a>(pub(in crate::dsl) &'a [(usize, usize)]);

impl<'a> ComponentIds<'a> {
    pub fn ranges(self) -> &'a [(usize, usize)] {
        self.0
    }

    pub fn iter(self) -> impl Iterator<Item = usize> + 'a {
        self.0.iter().flat_map(|&(lo, hi)| lo..=hi)
    }

    pub fn primary(self) -> usize {
        self.0[0].0
    }

    pub fn single(self) -> Option<usize> {
        match self.0 {
            &[(lo, hi)] if lo == hi => Some(lo),
            _ => None,
        }
    }

    pub fn contains(self, id: usize) -> bool {
        self.0.iter().any(|&(lo, hi)| (lo..=hi).contains(&id))
    }
}

/// Ordinary calls use one permutation tuple. Implement the trait with an
/// empty body for the default encoding, or override both sides together.
pub trait CallConvention: Config + Sized {
    /// Run once before the body of each component declaring wtns_inputs.
    /// Extract the target from authenticated arguments and constrain it to ids.
    /// Every satisfying assignment must select this component.
    fn accept(_b: &mut Builder<Self>, ids: ComponentIds<'_>, _args: &[AffineUN]) -> AffineUN {
        let id = ids
            .single()
            .expect("multiple dispatch IDs require CallConvention::accept");
        crate::dsl::registry::bound_id(id)
    }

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
    /// Emit the caller's left tuple. The program supplies the execution effect.
    pub fn constrain_call(&mut self, target: AffineUN, args: &[AffineUN], results: &[AffineUN]) {
        assert_eq!(target.bits(), C::COMPONENT_ID_BITS, "call target width");
        let tuple = C::call_tuple(self, target, args, results);
        self.left(&tuple);
    }

    fn accept(&mut self, args: &[AffineUN]) -> AffineUN {
        let ids = self.ids.take().expect("accept requires a linked component");
        let cid = C::accept(self, ids, args);
        self.validate(cid);
        assert_eq!(cid.bits(), C::COMPONENT_ID_BITS, "accepted ID width");
        cid
    }
}

type Inputs<C> = fn(&Builder<C>) -> (Vec<usize>, Vec<usize>);

/// Shared registry pass. Only affine constructors require a DSL Config.
#[doc(hidden)]
pub struct BuildPass<'a> {
    pub(in crate::dsl) ids: ComponentIds<'a>,
    pub(in crate::dsl) choices: Option<&'a [bool]>,
    pub(in crate::dsl) cache: &'a mut AffineCache,
}
impl BuildPass<'_> {
    pub fn run_plain<C: Config>(
        self,
        config: &C,
        inputs: Inputs<C>,
        build: fn(&mut Builder<C>),
    ) -> BuiltComponent {
        self.run(config, inputs, |b, _| build(b))
    }

    pub fn run_called<C: CallConvention>(
        self,
        config: &C,
        inputs: Inputs<C>,
        build: fn(&mut Builder<C>),
    ) -> BuiltComponent {
        self.run(config, inputs, |b, args| {
            let cid = b.accept(args);
            b.incoming = Some((args.len(), cid));
            build(b);
            let results = b
                .wtns_results
                .take()
                .expect("wtns_inputs requires wtns_return (use [] for no results)");
            b.data.ir.receipt = Some((args.len(), results.len()));
            let tuple = C::call_tuple(b, cid, args, &results);
            b.right(&tuple);
            b.data.ir.outputs.splice(..0, results);
        })
    }

    fn run<C: Config>(
        self,
        config: &C,
        inputs: Inputs<C>,
        construct: impl FnOnce(&mut Builder<C>, &[AffineUN]),
    ) -> BuiltComponent {
        let mut b = Builder::new(config, &[]);
        b.choices = self.choices;
        let (wtns, unconstr) = inputs(&b);
        b.allocate_inputs(&wtns);
        b.allocate_inputs(&unconstr);
        b.ids = Some(self.ids);
        // Include unused arguments too, in signature order.
        let args: Vec<_> = (0..wtns.len())
            .map(|i| b.to_wtns(b.data.ir.inputs[i]))
            .collect();
        crate::dsl::registry::bind_ids(&mut b);
        std::mem::swap(self.cache, b.affine_cache());
        construct(&mut b, &args);
        std::mem::swap(self.cache, b.affine_cache());
        b.finish()
    }
}

impl<C: Config> Builder<'_, C> {
    /// Identity established by the call convention for this component instance.
    pub fn component_id(&self) -> AffineUN {
        self.incoming.expect("component_id requires wtns_inputs").1
    }

    /// Number of authenticated arguments, excluding executor-only metadata.
    pub fn wtns_arity(&self) -> usize {
        self.incoming.expect("expected wtns_inputs").0
    }

    /// Argument i of the incoming call, already materialized in W.
    pub fn wtns_input(&self, i: usize) -> AffineUN {
        let (n, _) = self.incoming.expect("wtns_input requires wtns_inputs");
        self.data.ir.inputs[..n][i].expression
    }

    /// Executor-only argument i. Explicitly materializing it with to_wtns
    /// leaves the incoming call tuple unchanged.
    pub fn unconstr_input(&self, i: usize) -> Val {
        self.private_inputs()[i]
    }

    pub(super) fn private_inputs(&self) -> &[Val] {
        let first = self.incoming.map_or(0, |(n, _)| n);
        &self.data.ir.inputs[first..]
    }

    /// Return the authenticated results of an incoming call, once per component.
    /// Use an empty array for a call with no authenticated results.
    pub fn wtns_return(&mut self, values: impl Into<Vec<AffineUN>>) {
        let values = values.into();
        for &x in &values {
            self.validate(x);
        }
        assert!(self.incoming.is_some(), "wtns_return requires wtns_inputs");
        assert!(self.wtns_results.is_none(), "duplicate wtns_return");
        self.wtns_results = Some(values);
    }

    /// Append executor-only results. WG1 publishes these after the witness
    /// results, regardless of the order of the two return methods.
    pub fn unconstr_return(&mut self, values: impl IntoIterator<Item = impl Into<Val>>) {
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

    /// Prepare resources before entering the root.
    fn init_root(
        _state: &mut Self::State,
        _component: usize,
        _metadata: &'static <Self::Config as Config>::Metadata,
    ) {
    }

    /// Dispatch IDs and expected instances per root, used only to reserve WG1 storage.
    /// Missing or underestimated counts grow normally during execution.
    fn allocation_hints() -> &'static [(usize, usize)] {
        &[]
    }

    /// Construct the component relations during code generation.
    fn build() -> BuiltProgram;

    /// Link a program to its generated affine kernels for evaluation or proving.
    /// Pass the generated `affine_kernels::extract` function. Code generation itself
    /// uses `build` first, since it needs the layouts to generate the kernels.
    fn build_with_kernels(
        extract: fn() -> Result<Vec<u8>, AffineError>,
    ) -> crate::Result<BuiltProgram> {
        let built = Self::build();
        let terms = extract().map_err(|e| crate::Error::Description(e.to_string()))?;
        built.install_extraction(&terms)?;
        Ok(built)
    }

    /// Supply the entry inputs for a fresh WG1 execution.
    fn inputs() -> Self::Inputs;
}

/// Linked component relations and layouts produced by a DSL build.
pub struct BuiltProgram {
    /// Dense component index of the entry point.
    pub root: usize,
    /// Normalized inclusive dispatch ranges, indexed by dispatch entry.
    pub(crate) dispatch: Vec<Vec<(usize, usize)>>,
    pub components: Vec<BuiltComponent>,
    /// First path per entry stays at its original dense index. Additional
    /// paths follow the registry so custom ports never change index.
    pub(crate) paths: Vec<Vec<usize>>,
    /// Canonical Rust component identities in dense component order.
    pub(crate) symbols: Vec<&'static str>,
}
impl BuiltProgram {
    /// Physical relations reached from a dispatch entry, in false-first DFS order.
    pub fn paths(&self, entry: usize) -> &[usize] {
        &self.paths[entry]
    }

    /// Canonical Rust name of a dense component, shared by all its paths.
    pub fn component_symbol(&self, index: usize) -> &'static str {
        self.symbols[index]
    }

    /// All dispatch IDs associated with one dense entry index.
    pub fn component_ids(&self, index: usize) -> ComponentIds<'_> {
        ComponentIds(&self.dispatch[index])
    }

    #[cfg(test)]
    pub(crate) fn link(root: usize, entries: Vec<(&'static str, BuiltComponent)>) -> Self {
        let dispatch = (0..entries.len()).map(|id| vec![(id, id)]).collect();
        Self::link_paths(
            root,
            entries.into_iter().map(|(s, c)| (s, vec![c])).collect(),
            dispatch,
        )
    }
}
