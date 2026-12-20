use super::*;
use crate::{Error, Result};

#[derive(Debug)]
pub(super) enum Event {
    Spawn {
        target: AffineUN,
        args: Vec<AffineUN>,
        results: Vec<AffineUN>,
    },
}
impl Builder {
    #[doc(hidden)]
    pub fn registered(config: Config, inputs: &[usize]) -> Self {
        let mut b = Self::new(config, inputs);
        super::super::registry::bind_ids(&mut b);
        b
    }
    /// Request a child execution. Proof tuples are declared independently.
    pub fn spawn<const N: usize>(
        &mut self,
        target: AffineUN,
        args: &[AffineUN],
        outputs: [usize; N],
    ) -> [AffineUN; N] {
        self.validate(target);
        assert_eq!(target.n, 6, "component IDs occupy a word");
        for &a in args {
            self.validate(a)
        }
        let results = outputs.map(|n| self.witness(n));
        self.data.graph.events.push(Event::Spawn {
            target,
            args: args.to_vec(),
            results: results.to_vec(),
        });
        results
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
fn same(a: &[AffineUN], b: &[AffineUN]) -> bool {
    a.iter().map(|x| x.n).eq(b.iter().map(|x| x.n))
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
            for event in &c.graph.events {
                match event {
                    Event::Spawn {
                        target,
                        args,
                        results,
                    } => {
                        if p.candidates(c, *target, args, results).is_empty() {
                            return Err(Error::Description(format!(
                                "no compatible callee for component {id}"
                            )));
                        }
                    }
                }
            }
        }
        Ok(p)
    }
    pub(super) fn candidates(
        &self,
        c: &BuiltComponent,
        target: AffineUN,
        args: &[AffineUN],
        results: &[AffineUN],
    ) -> Vec<usize> {
        let fixed = match &c.graph.exprs[target.id] {
            Expr::Constant(v) => Some(v[0] as usize),
            _ => None,
        };
        self.components
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                (fixed.is_none_or(|k| k == i)
                    && same(args, &d.graph.inputs)
                    && same(results, &d.graph.outputs))
                .then_some(i)
            })
            .collect()
    }
}
