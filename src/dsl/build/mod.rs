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
pub(super) mod slots;
pub use super::registry::BuildComponent;
use crate::E;
pub use crate::{component_registry, id, literal_id};
pub use layout::{Layout, TargetLocation, Witness, WitnessLocation};
use layout::{check, width};
pub use matrix::*;
pub use slots::{Direction, ResolvedSlot, Slot};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
};
pub use zoltraak_dsl_macros::{advice, affine, builder_extension, component, state_extension};
mod advice;
pub use advice::*;
mod codegen;
mod evaluate;
pub mod primitives;
mod wg1;
mod wg2;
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
/// A slot in W and its identity expression, usable by later computations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WitnessUN {
    pub location: WitnessLocation,
    pub expression: AffineUN,
}

/// A write-only assignment to an image of W.
///
/// ```compile_fail
/// use rcs::dsl::build::{BuiltComponent, TargetUN};
/// fn witness_offset(component: &BuiltComponent, target: TargetUN) -> usize {
///     component.witness.offset(target.location)
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetUN {
    pub location: TargetLocation,
    pub expression: AffineUN,
}

/// Component terms are rooted at a witness allocation or a helper output.
/// In an extracted definition the same term type uses a formal parameter index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Witness(WitnessUN),
    Application(usize, usize),
}
pub type Expression = AffineExpr<Source>;
#[derive(Debug)]
pub struct AffineApplication {
    pub definition: usize,
    pub arguments: Vec<AffineUN>,
}

#[derive(Debug, Clone, Copy)]
struct Product {
    field: bool,
    operands: [AffineUN; 2],
    result: WitnessUN,
}
#[derive(Default, Debug)]
pub struct Family {
    pub layout: Layout<Image>,
    pub rows: Vec<[TargetUN; 3]>,
}

#[derive(Debug, Default)]
struct ComponentIr {
    exprs: Vec<Expression>,
    defs: Vec<Arc<AffineDefinition>>,
    applications: Vec<AffineApplication>,
    inputs: Vec<WitnessUN>,
    products: Vec<Product>,
    advice: Vec<Site>,
    locals: usize,
    outputs: Vec<AffineUN>,
}
#[derive(Debug)]
pub struct BuiltComponent {
    owner: usize,
    ir: ComponentIr,
    pub witness: Layout<Witness>,
    pub boolean: Family,
    pub field: Family,
    pub permutation: [Side; 2],
}
pub struct Builder<'cfg, C> {
    owner: usize,
    config: &'cfg C,
    pub(super) slots: slots::Slots,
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
            slots: Default::default(),
            field_bits,
            cache: AffineCache::default(),
            applications: HashMap::new(),
            data: BuiltComponent {
                owner,
                ir: ComponentIr::default(),
                witness: Layout::default(),
                boolean: Family::default(),
                field: Family::default(),
                permutation: Default::default(),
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
        self.data.ir.inputs[i].expression
    }
    fn push(&mut self, n: usize, make: impl FnOnce(AffineUN) -> Expression) -> AffineUN {
        let x = AffineUN {
            owner: self.owner,
            id: self.data.ir.exprs.len(),
            n,
        };
        self.data.ir.exprs.push(make(x));
        x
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
        self.push(n, |_| Expression {
            n,
            constant: v.to_vec(),
            terms: vec![],
        })
    }
    fn source(&mut self, n: usize, source: impl FnOnce(AffineUN) -> Source) -> AffineUN {
        self.push(n, |x| Expression {
            n,
            constant: Vec::new(),
            terms: vec![AffineTerm {
                source: source(x),
                src_offset: 0,
                dst_offset: 0,
                length: width(n),
            }],
        })
    }
    fn witness(&mut self, n: usize) -> WitnessUN {
        let location = self.data.witness.allocate(n, Witness);
        let expression = self.source(n, |expression| {
            Source::Witness(WitnessUN {
                location,
                expression,
            })
        });
        WitnessUN {
            location,
            expression,
        }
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
                    |_| Source::Application(id, i),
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
        let result = z.unwrap_or_else(|| {
            let result = self.witness(x.n);
            self.data.ir.products.push(Product {
                field,
                operands: [x, y],
                result,
            });
            result.expression
        });
        self.equal(x, result);
        let (family, image): (_, fn(usize) -> Image) = if field {
            (&mut self.data.field, Image::Field)
        } else {
            (&mut self.data.boolean, Image::Boolean)
        };
        // All three images use the same row offset, allocated just once.
        let row = family.layout.allocate(x.n, image(0));
        family.rows.push(std::array::from_fn(|lane| TargetUN {
            location: TargetLocation {
                image: image(lane),
                ..row
            },
            expression: [x, y, result][lane],
        }));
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
        for s in &mut self.data.permutation {
            s.layout.finish();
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
    /// Allocations in W. Physical order is determined by the finalized layout.
    pub fn witnesses(&self) -> impl Iterator<Item = WitnessUN> + '_ {
        self.ir
            .inputs
            .iter()
            .copied()
            .chain(
                self.ir
                    .advice
                    .iter()
                    .flat_map(|s| s.results.iter().copied()),
            )
            .chain(self.ir.products.iter().map(|p| p.result))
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
            self.witness.write(&mut w, x.location, v)
        }
        let mut cache = evaluate::Evaluation::default();
        for &Product {
            field,
            operands: [a, b],
            result,
        } in &self.ir.products
        {
            let p = multiply(field, &cache.read(self, a, &w), &cache.read(self, b, &w));
            self.witness.write(&mut w, result.location, &p);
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
                    let [a, b, z] = r.map(|x| cache.read(self, x.expression, w));
                    multiply(field, &a, &b) == z
                })
            })
    }
}
#[cfg(test)]
mod tests;
