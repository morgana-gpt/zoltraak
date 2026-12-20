//! Build-time sized component declarations. Widths are base-two exponents.
//! Programs use #[component(inputs = [..])] and the existing registry macros.
pub mod affine;
pub use affine::{AffineCache, AffineDefinition, AffineError, AffineExpr, AffineTerm};
mod layout;
mod program;
pub use program::Program;
mod matrix;
use crate::E;
pub use crate::{component_registry, id, program_registry};
pub use layout::{Layout, Location};
use layout::{check, width};
pub use matrix::*;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
};
pub use zoltraak_dsl_macros::{advice, affine, component};
mod advice;
pub use advice::*;
mod wg1;

#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// The first backend supports LeanVM's E in (c0,c1) order.
    pub field_bits: usize,
    pub call_perm_id: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            field_bits: 128,
            call_perm_id: 0,
        }
    }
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Transform {
    Half { high: bool },
    Join,
    Extend { low: bool, to: usize },
    Shift { up: bool, amount: usize },
    Xor,
    Not,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Definition {
    pub op: Transform,
    pub input_n: usize,
}

#[derive(Debug)]
enum Expr {
    Constant(Vec<u64>),
    Wire(Location),
    Apply(usize, AffineUN, Option<AffineUN>),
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
struct Graph {
    exprs: Vec<Expr>,
    defs: Vec<Definition>,
    inputs: Vec<AffineUN>,
    products: Vec<(bool, Row)>,
    advice: Vec<Site>,
    outputs: Vec<AffineUN>,
}
#[derive(Debug)]
pub struct BuiltComponent {
    owner: usize,
    graph: Graph,
    pub witness: Layout,
    pub boolean: Family,
    pub field: Family,
    pub permutations: std::collections::BTreeMap<usize, Permutation>,
}
pub struct Builder {
    owner: usize,
    config: Config,
    intern: HashMap<Definition, usize>,
    data: BuiltComponent,
}
impl Builder {
    pub fn new(config: Config, inputs: &[usize]) -> Self {
        assert_eq!(config.field_bits, 128, "unsupported field encoding");
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let owner = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |i| i.checked_add(1))
            .unwrap();
        let mut b = Self {
            owner,
            config,
            intern: HashMap::new(),
            data: BuiltComponent {
                owner,
                graph: Graph::default(),
                witness: Layout::default(),
                boolean: Family::default(),
                field: Family::default(),
                permutations: Default::default(),
            },
        };
        for &n in inputs {
            let x = b.witness(n);
            b.data.graph.inputs.push(x);
        }
        b
    }
    pub fn config(&self) -> Config {
        self.config
    }
    pub fn input(&self, i: usize) -> AffineUN {
        self.data.graph.inputs[i]
    }
    fn push(&mut self, n: usize, e: Expr) -> AffineUN {
        let id = self.data.graph.exprs.len();
        self.data.graph.exprs.push(e);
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
        self.push(n, Expr::Constant(v.to_vec()))
    }
    fn witness(&mut self, n: usize) -> AffineUN {
        let loc = self.data.witness.allocate(n);
        self.push(n, Expr::Wire(loc))
    }
    fn apply(&mut self, op: Transform, x: AffineUN, y: Option<AffineUN>, n: usize) -> AffineUN {
        self.validate(x);
        width(n);
        if let Some(y) = y {
            self.equal(x, y)
        }
        let def = Definition { op, input_n: x.n };
        let defs = &mut self.data.graph.defs;
        let i = *self.intern.entry(def).or_insert_with(|| {
            defs.push(def);
            defs.len() - 1
        });
        self.push(n, Expr::Apply(i, x, y))
    }
    pub fn split(&mut self, x: AffineUN) -> (AffineUN, AffineUN) {
        let n = x.n.checked_sub(1).expect("cannot split a bit");
        (
            self.apply(Transform::Half { high: false }, x, None, n),
            self.apply(Transform::Half { high: true }, x, None, n),
        )
    }
    pub fn join(&mut self, x: AffineUN, y: AffineUN) -> AffineUN {
        self.apply(Transform::Join, x, Some(y), x.n + 1)
    }
    pub fn zero_ext_low(&mut self, x: AffineUN, to: usize) -> AffineUN {
        assert!(to >= x.n);
        self.apply(Transform::Extend { low: true, to }, x, None, to)
    }
    pub fn zero_ext_high(&mut self, x: AffineUN, to: usize) -> AffineUN {
        assert!(to >= x.n);
        self.apply(Transform::Extend { low: false, to }, x, None, to)
    }
    pub fn shift_up(&mut self, x: AffineUN, amount: usize) -> AffineUN {
        self.apply(Transform::Shift { up: true, amount }, x, None, x.n)
    }
    pub fn shift_down(&mut self, x: AffineUN, amount: usize) -> AffineUN {
        self.apply(Transform::Shift { up: false, amount }, x, None, x.n)
    }
    pub fn xor(&mut self, x: AffineUN, y: AffineUN) -> AffineUN {
        self.apply(Transform::Xor, x, Some(y), x.n)
    }
    pub fn not(&mut self, x: AffineUN) -> AffineUN {
        self.apply(Transform::Not, x, None, x.n)
    }
    fn product(&mut self, field: bool, x: AffineUN, y: AffineUN, z: Option<AffineUN>) -> AffineUN {
        self.equal(x, y);
        if field {
            assert_eq!(width(x.n), self.config.field_bits)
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
            self.data.graph.products.push((field, row));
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

// Limb implementation, independent of the sparse matrix expansion.
fn transform(d: Definition, n: usize, a: &[u64], b: &[u64]) -> Vec<u64> {
    use Transform::*;
    let bits = width(n);
    let mut out = vec![0; bits.div_ceil(64)];
    let src = width(d.input_n);
    match d.op {
        Half { high } => {
            if bits < 64 {
                out[0] = a[0] >> if high { bits } else { 0 }
            } else {
                let len = out.len();
                let start = usize::from(high) * len;
                out.copy_from_slice(&a[start..start + len])
            }
        }
        Join => {
            if src < 64 {
                out[0] = a[0] | (b[0] << src)
            } else {
                out[..a.len()].copy_from_slice(a);
                out[a.len()..].copy_from_slice(b)
            }
        }
        Extend { low, .. } => {
            let offset = if low { bits - src } else { 0 };
            if src < 64 {
                out[offset / 64] = a[0] << (offset % 64)
            } else {
                out[offset / 64..offset / 64 + a.len()].copy_from_slice(a)
            }
        }
        Shift { up, amount } if amount < bits => {
            let k = amount / 64;
            let r = amount % 64;
            for i in 0..a.len() - k {
                if up {
                    out[i + k] |= a[i] << r;
                    if r != 0 && i + k + 1 < a.len() {
                        out[i + k + 1] |= a[i] >> (64 - r)
                    }
                } else {
                    out[i] |= a[i + k] >> r;
                    if r != 0 && i + k + 1 < a.len() {
                        out[i] |= a[i + k + 1] << (64 - r)
                    }
                }
            }
        }
        Shift { .. } => (),
        Xor => {
            for i in 0..a.len() {
                out[i] = a[i] ^ b[i]
            }
        }
        Not => {
            for i in 0..a.len() {
                out[i] = !a[i]
            }
        }
    }
    if bits < 64 {
        out[0] &= (1 << bits) - 1
    }
    out
}

impl BuiltComponent {
    pub fn definitions(&self) -> &[Definition] {
        &self.graph.defs
    }
    fn location(&self, x: AffineUN) -> Location {
        let Expr::Wire(loc) = self.graph.exprs[x.id] else {
            panic!("expected witness wire")
        };
        loc
    }
    /// Reference evaluation of an expression on a packed witness.
    pub fn evaluate(&self, x: AffineUN, w: &[u64]) -> Vec<u64> {
        assert_eq!(self.owner, x.owner, "foreign component handle");
        assert_eq!(w.len(), self.witness.stride_words);
        fn visit(
            c: &BuiltComponent,
            x: AffineUN,
            w: &[u64],
            cache: &mut HashMap<usize, Vec<u64>>,
        ) -> Vec<u64> {
            if let Some(v) = cache.get(&x.id) {
                return v.clone();
            }
            let v = match &c.graph.exprs[x.id] {
                Expr::Constant(v) => v.clone(),
                Expr::Wire(loc) => c.witness.read(w, *loc),
                Expr::Apply(i, a, b) => {
                    let a = visit(c, *a, w, cache);
                    let b = b.map(|y| visit(c, y, w, cache)).unwrap_or_default();
                    transform(c.graph.defs[*i], x.n, &a, &b)
                }
            };
            cache.insert(x.id, v.clone());
            v
        }
        visit(self, x, w, &mut HashMap::new())
    }
    /// Reference witness for components without advice or child results.
    pub fn reference(&self, inputs: &[&[u64]]) -> Vec<u64> {
        assert!(
            self.graph.advice.is_empty(),
            "reference requires a component without execution dependencies"
        );
        assert_eq!(inputs.len(), self.graph.inputs.len());
        let mut w = vec![0; self.witness.stride_words];
        for (&x, v) in self.graph.inputs.iter().zip(inputs) {
            self.witness.write(&mut w, self.location(x), v)
        }
        for &(field, Row { abc: [a, b, z], .. }) in &self.graph.products {
            let p = multiply(field, &self.evaluate(a, &w), &self.evaluate(b, &w));
            self.witness.write(&mut w, self.location(z), &p);
        }
        w
    }
    pub fn satisfies(&self, w: &[u64]) -> bool {
        [(false, &self.boolean), (true, &self.field)]
            .into_iter()
            .all(|(field, f)| {
                f.rows.iter().all(|r| {
                    let [a, b, z] = r.abc.map(|x| self.evaluate(x, w));
                    multiply(field, &a, &b) == z
                })
            })
    }
}
#[cfg(test)]
mod tests;
