//! Generate ordinary Rust for discovery. Only stateful effects and requested
//! outputs are roots. Pure prerequisites are emitted once per component visit.
use super::*;
use std::collections::HashSet;
use std::fmt::Write;

fn limbs(x: AffineUN) -> usize {
    width(x.n).div_ceil(64)
}
fn words(xs: &[AffineUN]) -> usize {
    xs.iter().copied().map(limbs).sum()
}

impl Program {
    /// Include the generated file in a child module of the module defining
    /// ProgramState. Pass env!("CARGO_CRATE_NAME") for same-crate advice.
    /// Public advice from dependencies retains its fully qualified path.
    pub fn emit_wg1(&self, local_crate: &str) -> String {
        let mut out = String::from(
            "use ::rcs::dsl::build::{HasScheduler, Spawn, Instance};\nuse super::ProgramState;\n\nimpl Spawn for ProgramState {\n fn spawn(&mut self, component: usize, inputs: &[u64], outputs: &mut [u64]) {\n  match component {\n",
        );
        for i in 0..self.components.len() {
            writeln!(out, "   {i} => visit_{i}(self,inputs,outputs),").unwrap();
        }
        out.push_str("   _ => panic!(\"unknown component ID {component}\"),\n  }\n }\n}\n");
        writeln!(out,"pub fn wg1(mut state: ProgramState, inputs: &[u64], outputs: &mut [u64]) -> (ProgramState, Vec<Instance>) {{
    visit_{}(&mut state,inputs,outputs);
    let records = HasScheduler::scheduler(&mut state).take_records();
    (state, records)
}}",self.root).unwrap();
        for (i, c) in self.components.iter().enumerate() {
            let mut e = Emitter::new(&c.graph, local_crate, &mut out);
            e.component(i);
        }
        out
    }
}

struct Emitter<'a> {
    g: &'a Graph,
    local: &'a str,
    out: &'a mut String,
    defined: HashSet<usize>,
    products: HashMap<usize, (bool, Row)>,
    pure: HashMap<usize, usize>,
}
impl<'a> Emitter<'a> {
    fn new(g: &'a Graph, local: &'a str, out: &'a mut String) -> Self {
        let products = g
            .products
            .iter()
            .map(|&(f, r)| (r.abc[2].id, (f, r)))
            .collect();
        let mut pure = HashMap::new();
        for (i, s) in g.advice.iter().enumerate() {
            if !s.decl.stateful {
                for x in &s.results {
                    pure.insert(x.id, i);
                }
            }
        }
        Self {
            g,
            local,
            out,
            products,
            pure,
            defined: HashSet::new(),
        }
    }

    fn component(&mut self, id: usize) {
        let g = self.g;
        writeln!(self.out,"#[allow(unused_variables)]\nfn visit_{id}(state:&mut ProgramState, inputs:&[u64], outputs:&mut [u64]) {{").unwrap();
        writeln!(
            self.out,
            " assert_eq!(inputs.len(), {}); assert_eq!(outputs.len(), {});",
            words(&g.inputs),
            words(&g.outputs)
        )
        .unwrap();
        let mut i = 0;
        for &x in &g.inputs {
            let end = i + limbs(x);
            if x.n < 6 {
                writeln!(
                    self.out,
                    " assert_eq!(inputs[{i}] >> {}, 0, \"nonzero input padding\");",
                    width(x.n)
                )
                .unwrap();
            }
            writeln!(
                self.out,
                " let v{}: [u64; {}] = inputs[{i}..{end}].try_into().unwrap();",
                x.id,
                limbs(x)
            )
            .unwrap();
            self.defined.insert(x.id);
            i = end;
        }
        writeln!(
            self.out,
            " let instance = HasScheduler::scheduler(state).begin({id},inputs);"
        )
        .unwrap();
        for (i, s) in g.advice.iter().enumerate() {
            if s.decl.stateful {
                self.advice(i);
            }
        }
        let mut i = 0;
        for &x in &g.outputs {
            self.require(x);
            let end = i + limbs(x);
            writeln!(
                self.out,
                " outputs[{i}..{end}].copy_from_slice(&v{});",
                x.id
            )
            .unwrap();
            i = end;
        }
        self.out.push_str("}\n");
    }

    fn advice(&mut self, i: usize) {
        let s = &self.g.advice[i];
        let mut args = Vec::new();
        if s.decl.stateful {
            args.push("state".to_string())
        }
        for (&x, &borrowed) in s.args.iter().zip(s.decl.borrowed) {
            self.require(x);
            let v = format!("v{}", x.id);
            let arg = match x.n {
                0 => format!("{v}[0]!=0"),
                7 => format!("({v}[0] as u128) | (({v}[1] as u128)<<64)"),
                _ => format!("{v}[0] as u{}", width(x.n)),
            };
            args.push(if borrowed { format!("&({arg})") } else { arg });
        }
        let (krate, rest) = s.decl.path.split_once("::").expect("qualified advice path");
        let prefix = if krate == self.local {
            "crate".into()
        } else {
            format!("::{krate}")
        };
        writeln!(
            self.out,
            " let result_{i} = {prefix}::{rest}({});",
            args.join(", ")
        )
        .unwrap();
        for (j, &x) in s.results.iter().enumerate() {
            let v = match s.decl.shape {
                Shape::Scalar => format!("result_{i}"),
                Shape::Tuple => format!("result_{i}.{j}"),
                Shape::Array => format!("result_{i}[{j}]"),
            };
            let value = if x.n == 7 {
                format!("[{v} as u64,({v}>>64) as u64]")
            } else {
                format!("[{v} as u64]")
            };
            writeln!(self.out, " let v{} = {value};", x.id).unwrap();
            if s.decl.stateful {
                writeln!(
                    self.out,
                    " HasScheduler::scheduler(state).record(instance,&v{});",
                    x.id
                )
                .unwrap();
            }
            self.defined.insert(x.id);
        }
    }

    fn require(&mut self, x: AffineUN) {
        if self.defined.contains(&x.id) {
            return;
        }
        let rhs = match &self.g.exprs[x.id] {
            Expr::Constant(v) => format!("{v:?}"),
            Expr::Apply(i, a, b) => {
                self.require(*a);
                if let Some(y) = b {
                    self.require(*y)
                }
                let op = self.g.defs[*i].op;
                let values = (0..limbs(x))
                    .map(|i| lane(op, x, *a, *b, i))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("[{values}]")
            }
            Expr::Wire(_) => {
                if let Some(&site) = self.pure.get(&x.id) {
                    self.advice(site);
                    return;
                }
                let (field, row) = self.products[&x.id];
                let [a, b, _] = row.abc;
                self.require(a);
                self.require(b);
                let (a, b) = (a.id, b.id);
                if field {
                    format!(
                        "{{ let p = ::rcs::E::new(v{a}[0],v{a}[1])*::rcs::E::new(v{b}[0],v{b}[1]); [p.c0,p.c1] }}"
                    )
                } else {
                    let values = (0..limbs(x))
                        .map(|i| format!("v{a}[{i}] & v{b}[{i}]"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("[{values}]")
                }
            }
        };
        writeln!(self.out, " let v{}: [u64; {}] = {rhs};", x.id, limbs(x)).unwrap();
        self.defined.insert(x.id);
    }
}

/// Lower one output limb, resolving shift amounts and all source indices now.
fn lane(op: Transform, x: AffineUN, a: AffineUN, b: Option<AffineUN>, i: usize) -> String {
    use Transform::*;
    let bits = width(x.n);
    let src = width(a.n);
    let av = |j: usize| format!("v{}[{j}]", a.id);
    let bv = |j: usize| format!("v{}[{j}]", b.unwrap().id);
    let value = match op {
        Half { high } => {
            if high && bits < 64 {
                format!("{} >> {bits}", av(0))
            } else {
                av(i + if high { bits / 64 } else { 0 })
            }
        }
        Join if src < 64 => format!("{} | ({} << {src})", av(0), bv(0)),
        Join if i >= src / 64 => bv(i - src / 64),
        Join => av(i),
        Extend { low, .. } => {
            let shift = if low { bits - src } else { 0 };
            match i.checked_sub(shift / 64) {
                Some(j) if j < limbs(a) => format!("{} << {}", av(j), shift % 64),
                _ => "0u64".into(),
            }
        }
        Shift { amount, .. } if amount >= bits => "0u64".into(),
        Shift { amount, up } => {
            let k = amount / 64;
            let r = amount % 64;
            let j = if up { i.checked_sub(k) } else { Some(i + k) };
            let Some(j) = j.filter(|&j| j < limbs(a)) else {
                return "0u64".into();
            };
            let (main, carry, next) = if up {
                ("<<", ">>", j.checked_sub(1))
            } else {
                (">>", "<<", Some(j + 1))
            };
            let mut v = format!("({} {main} {r})", av(j));
            if let Some(h) = next.filter(|&h| h < limbs(a) && r != 0) {
                write!(v, " | ({} {carry} {})", av(h), 64 - r).unwrap();
            }
            v
        }
        Xor => format!("{} ^ {}", av(i), bv(i)),
        Not => format!("!{}", av(i)),
    };
    if bits < 64 {
        format!("({value}) & {}u64", (1u64 << bits) - 1)
    } else {
        value
    }
}
