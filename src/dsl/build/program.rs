use super::*;
use crate::{Error, Result};

impl Builder {
    #[doc(hidden)]
    pub fn registered(config: Config, inputs: &[usize]) -> Self {
        let mut b = Self::new(config, inputs);
        super::super::registry::bind_ids(&mut b);
        b
    }
    pub fn outputs(&mut self, values: &[AffineUN]) {
        for &x in values {
            self.validate(x)
        }
        self.data.graph.outputs.extend_from_slice(values);
    }
}
pub struct Program {
    pub root: usize,
    pub components: Vec<BuiltComponent>,
    /// Canonical Rust component identities in the dispatcher's numeric order.
    pub(super) symbols: Vec<&'static str>,
}
impl Program {
    pub(in crate::dsl) fn link(
        root: usize,
        entries: Vec<(&'static str, BuiltComponent)>,
    ) -> Result<Self> {
        let (symbols, components) = entries.into_iter().unzip();
        let p = Self {
            root,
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
