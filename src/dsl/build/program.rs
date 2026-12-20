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
}
impl Program {
    pub(in crate::dsl) fn link(root: usize, components: Vec<BuiltComponent>) -> Result<Self> {
        let p = Self { root, components };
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
