//! Build-time sized component declarations. Widths are bit counts.
//! Components declare optional wtns_inputs and unconstr_inputs in bits.
pub mod affine;
pub use zoltraak_witness_runtime::U;
#[doc(no_inline)]
pub use zoltraak_witness_runtime::uint;
mod kernels;
mod units;
pub use affine::{AffineCache, AffineDefinition, AffineError, AffineExpr, AffineTerm};
pub use units::{GeneratedCrates, GeneratedUnit};
pub mod custom;
mod layout;
mod program;
pub use crate::CustomComponent;
pub use program::{BuildPass, BuiltProgram, CallConvention, ComponentIds, Program};
mod export;
pub mod matrices;
mod matrix;
mod sparse;
pub mod vspark;
pub use super::registry::BuildComponent;
use crate::E;
pub use crate::{component_registry, id, literal_id};
pub use layout::{Bag, Layout, Part, Scope, TargetLocation, Witness, WitnessLocation};
use layout::{check, check_width};
pub use matrix::*;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
};
#[doc(hidden)]
pub use zoltraak_dsl_macros::opcode;
pub use zoltraak_dsl_macros::{
    Lanes, Metadata, advice, affine, builder_extension, component, scoped, state_extension,
};

mod advice;
pub use advice::*;
mod codegen;
pub(super) mod dag;
pub use dag::{Dag, Decision};
mod evaluate;
mod execution;
pub mod helpers;
#[cfg(all(any(feature = "recursion", feature = "xmss-root"), feature = "prover"))]
pub(crate) mod images;
mod lanes;
pub use lanes::Lanes;
pub mod primitives;
mod sequential;
mod wg1;
mod wg2;
mod wiring;
mod word;
use std::sync::Arc;
pub use word::{AffineU, AffineWord, WidthMismatch, WordInputs, WordStorage, WordValue};

/// Emit an immutable WG1 initializer. The generated crate names this type Metadata.
pub trait Metadata: Default + Sync + 'static {
    fn initializer(&self) -> String;
}
impl Metadata for () {
    fn initializer(&self) -> String {
        "()".into()
    }
}

/// Required build-time parameters for every program.
pub trait Config {
    type Metadata: Metadata;
    /// Logical word width at the communication boundary, in bits.
    const WORD_BITS: usize;
    /// Width of a program dispatch ID in bits.
    const COMPONENT_ID_BITS: usize;
    /// Width in bits of the backend field encoding.
    const FIELD_BITS: usize;
}

impl Config for () {
    type Metadata = ();
    const WORD_BITS: usize = 64;
    const COMPONENT_ID_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AffineUN {
    owner: usize,
    id: usize,
    bits: usize,
}
impl AffineUN {
    pub fn bits(self) -> usize {
        self.bits
    }

    /// Check the width of a dynamically shaped lane at build time. Use
    /// [Builder::typed] when the caller can retain a static width.
    pub fn expect_width(self, bits: usize) -> Self {
        assert_eq!(self.bits, bits, "invalid affine lane width");
        self
    }
}
/// A computation handle. Only the builder can expose its affine representation.
/// A private value can feed advice and WG1 outputs without occupying W.
/// Matrix operands require explicit materialization.
///
/// ```compile_fail
/// use rcs::dsl::build::Builder;
/// let mut b = Builder::new(&(), &[64]);
/// let private = b.unconstr_input(0);
/// b.left(&[private]);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Val {
    expression: AffineUN,
}
impl Val {
    pub fn bits(self) -> usize {
        self.expression.bits
    }
}
impl From<AffineUN> for Val {
    fn from(expression: AffineUN) -> Self {
        Self { expression }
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
    execution: std::sync::OnceLock<execution::ExecutionPlan>,
    // Execution IDs are shared by WG1 and WG2. Private nodes have no matrix formula.
    exprs: Vec<Option<Expression>>,
    witnesses: Vec<WitnessUN>,
    defs: Vec<Arc<AffineDefinition>>,
    applications: Vec<AffineApplication>,
    inputs: Vec<Val>,
    // Authenticated input and return arities distinguish otherwise identical native signatures.
    receipt: Option<(usize, usize)>,
    products: Vec<Product>,
    advice: Vec<Site>,
    tail_call: Option<Box<sequential::TailCall>>,
    outputs: Vec<AffineUN>,
}
impl ComponentIr {
    fn input_source(&self, x: Val) -> Option<WitnessUN> {
        let expr = self.exprs[x.expression.id].as_ref()?;
        let Source::Witness(w) = expr.terms[0].source else {
            unreachable!()
        };
        Some(w)
    }
}
#[derive(Debug)]
pub struct BuiltComponent {
    decisions: Vec<Decision>,
    custom: Option<CustomComponent>,
    scopes: Vec<Scope>,
    metadata: String,
    owner: usize,
    ir: ComponentIr,
    pub witness: Layout<Witness>,
    pub boolean: Family,
    pub field: Family,
    pub permutation: [Side; 2],
}
pub struct Builder<'cfg, C: Config> {
    choices: Option<&'cfg [bool]>,
    active_scope: usize,
    metadata: C::Metadata,
    owner: usize,
    config: &'cfg C,
    cache: AffineCache,
    applications: HashMap<(usize, Vec<AffineUN>), Vec<AffineUN>>,
    ids: Option<ComponentIds<'cfg>>,
    // Authenticated argument count and identity established before the body.
    incoming: Option<(usize, AffineUN)>,
    wtns_results: Option<Vec<AffineUN>>,
    data: BuiltComponent,
}
impl<'cfg, C: Config> Builder<'cfg, C> {
    /// Program-owned metadata, fresh for every component build pass.
    pub fn metadata(&mut self) -> &mut C::Metadata {
        &mut self.metadata
    }
    /// Standalone builders have only executor inputs and no incoming call.
    pub fn new(config: &'cfg C, inputs: &[usize]) -> Self {
        check_width(C::COMPONENT_ID_BITS);
        assert!(
            (1..=uint::MAX_BITS).contains(&C::WORD_BITS),
            "invalid communication word width"
        );
        assert_eq!(C::FIELD_BITS, 128, "unsupported field encoding");
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let owner = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |i| i.checked_add(1))
            .unwrap();
        let mut b = Self {
            choices: None,
            active_scope: 0,
            metadata: Default::default(),
            owner,
            config,
            cache: AffineCache::default(),
            applications: HashMap::new(),
            ids: None,
            incoming: None,
            wtns_results: None,
            data: BuiltComponent {
                decisions: Vec::new(),
                custom: None,
                scopes: Vec::new(),
                metadata: String::new(),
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
            let x = self.private(n);
            self.data.ir.inputs.push(x);
        }
    }

    fn private(&mut self, n: usize) -> Val {
        check_width(n);
        let id = self.data.ir.exprs.len();
        self.data.ir.exprs.push(None);
        Val {
            expression: AffineUN {
                owner: self.owner,
                id,
                bits: n,
            },
        }
    }

    /// Bind a private input or advice result to W once. Existing affine
    /// expressions already have a representation over W and pass through.
    pub fn to_wtns(&mut self, value: Val) -> AffineUN {
        let x = value.expression;
        self.validate(x);
        if self.data.ir.exprs[x.id].is_none() {
            self.allocate_source(x);
        }
        x
    }
    fn push(&mut self, n: usize, make: impl FnOnce(AffineUN) -> Expression) -> AffineUN {
        let x = AffineUN {
            owner: self.owner,
            id: self.data.ir.exprs.len(),
            bits: n,
        };
        self.data.ir.exprs.push(Some(make(x)));
        x
    }
    fn validate(&self, x: AffineUN) {
        assert_eq!(self.owner, x.owner, "foreign component handle");
    }
    fn equal(&self, a: AffineUN, b: AffineUN) {
        self.validate(a);
        self.validate(b);
        assert_eq!(a.bits, b.bits, "width mismatch");
    }
    pub fn constant(&mut self, n: usize, v: &[u64]) -> AffineUN {
        check(n, v);
        self.push(n, |_| Expression {
            bits: n,
            constant: v.to_vec(),
            terms: vec![],
        })
    }
    fn source(&mut self, n: usize, source: impl FnOnce(AffineUN) -> Source) -> AffineUN {
        self.push(n, |x| Expression {
            bits: n,
            constant: Vec::new(),
            terms: vec![AffineTerm {
                source: source(x),
                src_offset: 0,
                dst_offset: 0,
                length: n,
            }],
        })
    }
    fn allocate_source(&mut self, expression: AffineUN) -> WitnessUN {
        let n = expression.bits;
        let location = self.data.witness.allocate(n, Witness);
        let w = WitnessUN {
            location,
            expression,
        };
        self.data.ir.exprs[expression.id] = Some(Expression {
            bits: n,
            constant: Vec::new(),
            terms: vec![AffineTerm {
                source: Source::Witness(w),
                src_offset: 0,
                dst_offset: 0,
                length: n,
            }],
        });
        self.data.ir.witnesses.push(w);
        w
    }
    fn witness(&mut self, n: usize) -> WitnessUN {
        let value = self.private(n);
        self.allocate_source(value.expression)
    }

    #[doc(hidden)]
    pub fn affine_cache(&mut self) -> &mut AffineCache {
        &mut self.cache
    }

    /// Multiply a complete E element by a build-time coefficient, without a product row.
    pub fn field_scale(&mut self, x: AffineUN, coefficient: E) -> AffineUN {
        self.validate(x);
        assert_eq!(x.bits, C::FIELD_BITS, "field scale width");
        match (coefficient.c0, coefficient.c1) {
            (0, 0) => self.constant(x.bits, &[0, 0]),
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
            assert_eq!(x.bits, bits, "affine input width for {name}");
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
                        AffineDefinition::Binary(b) => b.output_bits[i],
                        AffineDefinition::FieldScale(_) => args[0].bits,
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
            assert_eq!(x.bits, C::FIELD_BITS)
        }
        let result = z.unwrap_or_else(|| {
            let result = self.witness(x.bits);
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
        let row = family.layout.allocate(x.bits, image(0));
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
        if self.data.ir.tail_call.is_some() {
            assert!(
                self.data.ir.outputs.is_empty(),
                "tail call results come from the target"
            );
        }
        if let Some(custom) = self.data.custom {
            custom.check(&self.data);
        }
        self.data.metadata = self.metadata.initializer();
        self.data.witness.finish();
        self.data.boolean.layout.finish();
        self.data.field.layout.finish();
        for s in &mut self.data.permutation {
            s.finish();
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
        self.ir.exprs[x.id]
            .as_ref()
            .expect("private value has no affine representation")
    }
    /// Allocations in W. Physical order is determined by the finalized layout.
    pub fn witnesses(&self) -> impl Iterator<Item = WitnessUN> + '_ {
        self.ir.witnesses.iter().copied()
    }
    /// Reference witness for components without advice. Forwarded native
    /// results do not occupy witness slots in a loop step.
    pub fn reference(&self, inputs: &[&[u64]]) -> Vec<u64> {
        assert!(
            self.ir.advice.is_empty(),
            "reference requires a component without execution dependencies"
        );
        assert_eq!(inputs.len(), self.ir.inputs.len());
        let mut w = vec![0; self.witness.stride_words];
        for (&x, v) in self.ir.inputs.iter().zip(inputs) {
            check(x.bits(), v);
            if let Some(witness) = self.ir.input_source(x) {
                self.witness.write(&mut w, witness.location, v)
            }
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
    /// Check one WG2 frame against its local constraints or fixed relation.
    /// Cross-component permutation balance is a separate check.
    pub fn satisfies(&self, w: &[u64]) -> bool {
        if let Some(kind) = self.custom {
            return kind.satisfies(w);
        }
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
