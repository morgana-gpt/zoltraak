use super::*;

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
        inputs: fn(&Builder<C>) -> Vec<usize>,
        build: fn(&mut Builder<C>),
    ) -> BuiltComponent {
        let mut b = Builder::new(config, &[]);
        std::mem::swap(self.slots, &mut b.slots);
        b.allocate_inputs(&inputs(&b));
        crate::dsl::registry::bind_ids(&mut b);
        std::mem::swap(self.cache, b.affine_cache());
        build(&mut b);
        std::mem::swap(self.cache, b.affine_cache());
        std::mem::swap(self.slots, &mut b.slots);
        b.finish()
    }
}

impl<C: Config> Builder<'_, C> {
    pub fn outputs(&mut self, values: &[impl Copy + Into<Val>]) {
        for &x in values {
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
    pub(super) symbols: Vec<&'static str>,
}
impl BuiltProgram {
    pub(in crate::dsl) fn link(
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
