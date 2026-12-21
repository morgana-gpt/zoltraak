//! Build-time sized component declarations. Widths are base-two exponents.
//! Programs use #[component(inputs = [..])] and the existing registry macros.
pub mod affine;
pub use zoltraak_witness_runtime::{U, uint};
mod kernels;
pub use affine::{AffineCache, AffineDefinition, AffineError, AffineExpr, AffineTerm};
mod layout;
mod program;
pub use program::{BuiltProgram, Program};
mod export;
pub mod matrices;
mod matrix;
pub use super::registry::BuildComponent;
use crate::E;
pub use crate::{component_registry, id, literal_id};
pub use layout::{Layout, Location};
use layout::{check, width};
pub use matrix::*;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
};
pub use zoltraak_dsl_macros::{advice, affine, builder_extension, component, state_extension};
mod advice;
pub use advice::*;
mod evaluate;
pub mod primitives;
mod wg1;
mod wiring;
use std::sync::Arc;

/// Required build-time parameters for every program.
pub trait Config {
    /// Base-two exponent of the width of a registry index.
    const COMPONENT_ID_N: usize;
    /// Width in bits of the backend field encoding.
    const FIELD_BITS: usize;
}

impl Config for () {
    const COMPONENT_ID_N: usize = 6;
    const FIELD_BITS: usize = 128;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AffineUN {
    owner: usize,
    id: usize,
    n: usize,
}
impl AffineUN {
    pub fn n(self) -> usize {
        self.n
    }
}
/// Component terms are rooted at a witness allocation or a helper output.
/// In an extracted definition the same term type uses a formal parameter index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Witness(Location),
    Application(usize, usize),
}
pub type Expression = AffineExpr<Source>;
#[derive(Debug)]
pub struct AffineApplication {
    pub definition: usize,
    pub arguments: Vec<AffineUN>,
}

#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub abc: [AffineUN; 3],
    pub location: Location,
}
#[derive(Default, Debug)]
pub struct Family {
    pub layout: Layout,
    pub rows: Vec<Row>,
}

#[derive(Debug, Default)]
struct ComponentIr {
    exprs: Vec<Expression>,
    defs: Vec<Arc<AffineDefinition>>,
    applications: Vec<AffineApplication>,
    wires: HashMap<Location, AffineUN>,
    inputs: Vec<AffineUN>,
    products: Vec<(bool, Row)>,
    advice: Vec<Site>,
    outputs: Vec<AffineUN>,
}
#[derive(Debug)]
pub struct BuiltComponent {
    owner: usize,
    ir: ComponentIr,
    pub witness: Layout,
    pub boolean: Family,
    pub field: Family,
    pub permutations: std::collections::BTreeMap<usize, Permutation>,
}
pub struct Builder<'cfg, C> {
    owner: usize,
    config: &'cfg C,
    field_bits: usize,
    cache: AffineCache,
    applications: HashMap<(usize, Vec<AffineUN>), Vec<AffineUN>>,
    data: BuiltComponent,
}
impl<'cfg, C> Builder<'cfg, C> {
    pub fn new(config: &'cfg C, inputs: &[usize]) -> Self
    where
        C: Config,
    {
        let field_bits = C::FIELD_BITS;
        width(C::COMPONENT_ID_N);
        assert_eq!(field_bits, 128, "unsupported field encoding");
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let owner = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |i| i.checked_add(1))
            .unwrap();
        let mut b = Self {
            owner,
            config,
            field_bits,
            cache: AffineCache::default(),
            applications: HashMap::new(),
            data: BuiltComponent {
                owner,
                ir: ComponentIr::default(),
                witness: Layout::default(),
                boolean: Family::default(),
                field: Family::default(),
                permutations: Default::default(),
            },
        };
        b.allocate_inputs(inputs);
        b
    }

    /// The immutable program configuration borrowed for this build.
    pub fn config(&self) -> &'cfg C {
        self.config
    }

    pub(super) fn allocate_inputs(&mut self, inputs: &[usize]) {
        for &n in inputs {
            let x = self.witness(n);
            self.data.ir.inputs.push(x);
        }
    }

    pub fn input(&self, i: usize) -> AffineUN {
        self.data.ir.inputs[i]
    }
    fn push(&mut self, e: Expression) -> AffineUN {
        let n = e.n;
        let id = self.data.ir.exprs.len();
        self.data.ir.exprs.push(e);
        AffineUN {
            owner: self.owner,
            id,
            n,
        }
    }
    fn validate(&self, x: AffineUN) {
        assert_eq!(self.owner, x.owner, "foreign component handle");
    }
    fn equal(&self, a: AffineUN, b: AffineUN) {
        self.validate(a);
        self.validate(b);
        assert_eq!(a.n, b.n, "width mismatch");
    }
    pub fn constant(&mut self, n: usize, v: &[u64]) -> AffineUN {
        check(n, v);
        self.push(Expression {
            n,
            constant: v.to_vec(),
            terms: vec![],
        })
    }
    fn source(&mut self, n: usize, source: Source) -> AffineUN {
        self.push(Expression {
            n,
            constant: Vec::new(),
            terms: vec![AffineTerm {
                source,
                src_offset: 0,
                dst_offset: 0,
                length: width(n),
            }],
        })
    }
    fn witness(&mut self, n: usize) -> AffineUN {
        let loc = self.data.witness.allocate(n);
        let x = self.source(n, Source::Witness(loc));
        self.data.ir.wires.insert(loc, x);
        x
    }

    #[doc(hidden)]
    pub fn affine_cache(&mut self) -> &mut AffineCache {
        &mut self.cache
    }

    /// Multiply a complete E element by a build-time coefficient, without a product row.
    pub fn field_scale(&mut self, x: AffineUN, coefficient: E) -> AffineUN {
        self.validate(x);
        assert_eq!(width(x.n), self.field_bits, "field scale width");
        match (coefficient.c0, coefficient.c1) {
            (0, 0) => self.constant(x.n, &[0, 0]),
            (1, 0) => x,
            _ => {
                let def = self.cache.scale(coefficient);
                self.application(def, &[x])[0]
            }
        }
    }

    pub fn apply<H: affine::Helper>(&mut self, _helper: H, args: H::Args) -> H::Output {
        H::bind(self, args)
    }
    #[doc(hidden)]
    pub fn bind_helper<T: affine::Handles>(
        &mut self,
        native: affine::NativeFunction,
        args: &[AffineUN],
    ) -> T {
        let def = self.cache.bind(native);
        T::take(&mut self.application(def, args).into_iter())
    }
    fn application(&mut self, def: Arc<AffineDefinition>, args: &[AffineUN]) -> Vec<AffineUN> {
        let (inputs, outputs, name) = match def.as_ref() {
            AffineDefinition::Binary(b) => {
                (b.input_bits.as_slice(), b.output_bits.len(), b.native.path)
            }
            AffineDefinition::FieldScale(_) => (&[128usize][..], 1, "field_scale"),
        };
        assert_eq!(args.len(), inputs.len(), "affine input count for {name}");

        for (&x, &bits) in args.iter().zip(inputs) {
            self.validate(x);
            assert_eq!(width(x.n), bits, "affine input width for {name}");
        }
        let defs = &mut self.data.ir.defs;
        let definition = defs
            .iter()
            .position(|d| Arc::ptr_eq(d, &def))
            .unwrap_or_else(|| {
                defs.push(def.clone());
                defs.len() - 1
            });
        let key = (definition, args.to_vec());
        if let Some(results) = self.applications.get(&key) {
            return results.clone();
        }
        let id = self.data.ir.applications.len();
        self.data.ir.applications.push(AffineApplication {
            definition,
            arguments: args.to_vec(),
        });
        let results: Vec<_> = (0..outputs)
            .map(|i| {
                self.source(
                    match def.as_ref() {
                        AffineDefinition::Binary(b) => b.output_bits[i].ilog2() as usize,
                        AffineDefinition::FieldScale(_) => args[0].n,
                    },
                    Source::Application(id, i),
                )
            })
            .collect();
        self.applications.insert(key, results.clone());
        results
    }
    fn product(&mut self, field: bool, x: AffineUN, y: AffineUN, z: Option<AffineUN>) -> AffineUN {
        self.equal(x, y);
        if field {
            assert_eq!(width(x.n), self.field_bits)
        }
        let result = z.unwrap_or_else(|| self.witness(x.n));
        self.equal(x, result);
        let family = if field {
            &mut self.data.field
        } else {
            &mut self.data.boolean
        };
        let row = Row {
            abc: [x, y, result],
            location: family.layout.allocate(x.n),
        };
        family.rows.push(row);
        if z.is_none() {
            self.data.ir.products.push((field, row));
        }
        result
    }
    pub fn and(&mut self, x: AffineUN, y: AffineUN) -> AffineUN {
        self.product(false, x, y, None)
    }
    pub fn assert_and(&mut self, x: AffineUN, y: AffineUN, z: AffineUN) {
        self.product(false, x, y, Some(z));
    }
    pub fn field_mul(&mut self, x: AffineUN, y: AffineUN) -> AffineUN {
        self.product(true, x, y, None)
    }
    pub fn assert_field_mul(&mut self, x: AffineUN, y: AffineUN, z: AffineUN) {
        self.product(true, x, y, Some(z));
    }
    pub fn finish(mut self) -> BuiltComponent {
        self.data.witness.finish();
        self.data.boolean.layout.finish();
        self.data.field.layout.finish();
        for p in self.data.permutations.values_mut() {
            for s in &mut p.sides {
                s.layout.finish();
            }
        }
        self.data
    }
}

fn multiply(field: bool, x: &[u64], y: &[u64]) -> Vec<u64> {
    if field {
        let p = E::new(x[0], x[1]) * E::new(y[0], y[1]);
        vec![p.c0, p.c1]
    } else {
        x.iter().zip(y).map(|(a, b)| a & b).collect()
    }
}

impl BuiltComponent {
    pub fn definitions(&self) -> &[Arc<AffineDefinition>] {
        &self.ir.defs
    }
    pub fn applications(&self) -> &[AffineApplication] {
        &self.ir.applications
    }
    pub fn expression(&self, x: AffineUN) -> &Expression {
        assert_eq!(self.owner, x.owner, "foreign component handle");
        &self.ir.exprs[x.id]
    }
    fn location(&self, x: AffineUN) -> Location {
        let Source::Witness(loc) = self.expression(x).terms[0].source else {
            panic!("expected witness wire")
        };
        assert_eq!(self.ir.wires[&loc], x);
        loc
    }
    /// Reference witness for components without advice or child results.
    pub fn reference(&self, inputs: &[&[u64]]) -> Vec<u64> {
        assert!(
            self.ir.advice.is_empty(),
            "reference requires a component without execution dependencies"
        );
        assert_eq!(inputs.len(), self.ir.inputs.len());
        let mut w = vec![0; self.witness.stride_words];
        for (&x, v) in self.ir.inputs.iter().zip(inputs) {
            self.witness.write(&mut w, self.location(x), v)
        }
        let mut cache = evaluate::Evaluation::default();
        for &(field, Row { abc: [a, b, z], .. }) in &self.ir.products {
            let p = multiply(field, &cache.read(self, a, &w), &cache.read(self, b, &w));
            self.witness.write(&mut w, self.location(z), &p);
        }
        w
    }
    pub fn satisfies(&self, w: &[u64]) -> bool {
        assert_eq!(w.len(), self.witness.stride_words);
        let mut cache = evaluate::Evaluation::default();
        [(false, &self.boolean), (true, &self.field)]
            .into_iter()
            .all(|(field, f)| {
                f.rows.iter().all(|r| {
                    let [a, b, z] = r.abc.map(|x| cache.read(self, x, w));
                    multiply(field, &a, &b) == z
                })
            })
    }
}
#[cfg(test)]
mod tests;
