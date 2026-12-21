use super::*;
use crate::{Error, Result};

impl<C> Builder<'_, C> {
    pub fn outputs(&mut self, values: &[AffineUN]) {
        for &x in values {
            self.validate(x)
        }
        self.data.ir.outputs.extend_from_slice(values);
    }
}

/// Public interface of the implementation crate's `Target` export.
pub trait Program {
    type Config: Config;
    type State: Default;
    /// The root's input lanes, encoded in little-endian u64 limbs.
    type Inputs: AsRef<[u64]>;

    /// Construct the component relations during code generation.
    fn build() -> BuiltProgram;
    /// Supply the entry inputs for a fresh WG1 execution.
    fn inputs() -> Self::Inputs;
}

/// Linked component relations and layouts produced by a DSL build.
pub struct BuiltProgram {
    pub root: usize,
    pub(super) component_id_n: usize,
    pub components: Vec<BuiltComponent>,
    /// Canonical Rust component identities in the dispatcher's numeric order.
    pub(super) symbols: Vec<&'static str>,
}
impl BuiltProgram {
    pub(in crate::dsl) fn link(
        root: usize,
        component_id_n: usize,
        entries: Vec<(&'static str, BuiltComponent)>,
    ) -> Result<Self> {
        let (symbols, components) = entries.into_iter().unzip();
        let p = Self {
            root,
            component_id_n,
            components,
            symbols,
        };
        let mut schemas = HashMap::new();
        for (id, c) in p.components.iter().enumerate() {
            for (&domain, perm) in &c.permutations {
                if *schemas.entry(domain).or_insert(&perm.schema) != &perm.schema {
                    return Err(Error::Description(format!(
                        "permutation {domain} tuple mismatch at component {id}"
                    )));
                }
            }
        }
        Ok(p)
    }
}
