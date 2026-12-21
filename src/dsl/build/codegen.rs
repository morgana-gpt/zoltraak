//! Emit straight-line Rust for a component. The caller selects the roots and
//! supplies inputs and stateful results. Dependency traversal only invokes pure advice.
use super::*;
use std::collections::HashSet;
use std::fmt::Write;

pub(super) fn limbs(x: AffineUN) -> usize {
    width(x.n).div_ceil(64)
}
pub(super) fn words(xs: &[AffineUN]) -> usize {
    xs.iter().copied().map(limbs).sum()
}

/// One per generated function. All caches live at code generation time.
pub(super) struct Emitter<'a> {
    pub(super) g: &'a ComponentIr,
    kernels: &'a [&'a affine::BinaryDefinition],
    pub(super) out: &'a mut String,
    defined: HashSet<usize>,
    applications: HashSet<usize>,
    products: HashMap<usize, Product>,
    pure: HashMap<usize, usize>,
}
impl<'a> Emitter<'a> {
    pub(super) fn new(
        g: &'a ComponentIr,
        out: &'a mut String,
        kernels: &'a [&'a affine::BinaryDefinition],
    ) -> Self {
        let products = g
            .products
            .iter()
            .map(|&p| (p.result.expression.id, p))
            .collect();
        let mut pure = HashMap::new();
        for (i, s) in g.advice.iter().enumerate() {
            if !s.decl.stateful {
                for x in &s.results {
                    pure.insert(x.expression.id, i);
                }
            }
        }
        Self {
            g,
            kernels,
            out,
            products,
            pure,
            defined: HashSet::new(),
            applications: HashSet::new(),
        }
    }

    pub(super) fn load_port(&mut self, x: AffineUN, slot: usize) {
        writeln!(
            self.out,
            " let v{}: [u64; {}] = frame.slots[{slot}].words().try_into().unwrap();",
            x.id,
            limbs(x)
        )
        .unwrap();
        assert!(self.defined.insert(x.id));
    }

    /// Bind a witness slot to a fixed-size local read from a packed limb slice.
    pub(super) fn load(&mut self, slot: WitnessUN, source: &str, start: usize) {
        let x = slot.expression;
        let end = start + limbs(x);
        writeln!(
            self.out,
            " let v{}: [u64; {}] = {source}[{start}..{end}].try_into().unwrap();",
            x.id,
            limbs(x)
        )
        .unwrap();
        assert!(self.defined.insert(x.id), "duplicate witness producer");
    }

    pub(super) fn invoke(&mut self, s: &Site, state: Option<&str>) {
        assert_eq!(
            state.is_some(),
            s.decl.stateful,
            "wrong advice calling convention"
        );
        let state_arg = state.map_or_else(String::new, |name| format!("{name},"));
        let mut inputs = String::new();
        for &x in &s.args {
            self.require(x);
            write!(inputs, "&v{},", x.id).unwrap();
        }
        let mut outputs = String::new();
        if !s.deferred {
            for &WitnessUN { expression: x, .. } in &s.results {
                writeln!(self.out, " let mut v{}=[0u64;{}];", x.id, limbs(x)).unwrap();
                write!(outputs, "&mut v{},", x.id).unwrap();
            }
        }
        let mut specialization = String::new();
        if !s.decl.widths.is_empty() {
            let mut args = s
                .decl
                .widths
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>();
            if state.is_some() {
                args.push("_".into());
            }
            write!(specialization, "::<{}>", args.join(",")).unwrap();
        }
        if s.deferred {
            let locals = s
                .local_inputs
                .iter()
                .map(|i| format!("frame.locals[{i}].take().unwrap(),"))
                .collect::<String>();
            writeln!(self.out," let (pending,locals) = ::{}::invoke{specialization}({state_arg}[{inputs}],[{locals}]);",s.decl.path).unwrap();
            for (i, k) in s.local_outputs.iter().enumerate() {
                writeln!(self.out, " frame.locals[{k}]=Some(locals[{i}].clone());").unwrap();
            }
            return;
        }
        writeln!(
            self.out,
            " ::{}::invoke{specialization}({state_arg}[{inputs}],[{outputs}]);",
            s.decl.path
        )
        .unwrap();
        for &WitnessUN { expression: x, .. } in &s.results {
            assert!(self.defined.insert(x.id), "duplicate witness producer");
        }
    }

    fn application(&mut self, id: usize) {
        if !self.applications.insert(id) {
            return;
        }
        let app = &self.g.applications[id];
        for &x in &app.arguments {
            self.require(x)
        }
        let native = match self.g.defs[app.definition].as_ref() {
            AffineDefinition::Binary(b) => b,
            AffineDefinition::FieldScale(k) => {
                let x = app.arguments[0].id;
                writeln!(self.out, " let a{id}_0 = {{ use ::zoltraak_witness_runtime::E; let p = E::new(v{x}[0],v{x}[1]) * E::new({},{}); [p.c0,p.c1] }};", k.c0,k.c1).unwrap();
                return;
            }
        };
        let kernel = self
            .kernels
            .iter()
            .position(|&d| std::ptr::eq(d, native))
            .unwrap();
        let args = app
            .arguments
            .iter()
            .map(|x| format!("v{}", x.id))
            .collect::<Vec<_>>()
            .join(", ");
        let results = (0..native.output_bits.len())
            .map(|i| format!("a{id}_{i},"))
            .collect::<String>();
        writeln!(
            self.out,
            " let ({results}) = ::affine_kernels::kernel_{kernel}({args});"
        )
        .unwrap();
    }

    pub(super) fn require(&mut self, x: AffineUN) {
        if self.defined.contains(&x.id) {
            return;
        }
        if let Some(&site) = self.pure.get(&x.id) {
            self.invoke(&self.g.advice[site], None);
            return;
        }
        let rhs = if let Some(&Product {
            field,
            operands: [a, b],
            ..
        }) = self.products.get(&x.id)
        {
            self.require(a);
            self.require(b);
            let (a, b) = (a.id, b.id);
            if field {
                format!(
                    "{{ let p = ::zoltraak_witness_runtime::E::new(v{a}[0],v{a}[1])*::zoltraak_witness_runtime::E::new(v{b}[0],v{b}[1]); [p.c0,p.c1] }}"
                )
            } else {
                let values = (0..limbs(x))
                    .map(|i| format!("v{a}[{i}] & v{b}[{i}]"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("[{values}]")
            }
        } else {
            self.expression(x)
        };
        writeln!(self.out, " let v{}: [u64; {}] = {rhs};", x.id, limbs(x)).unwrap();
        self.defined.insert(x.id);
    }

    fn expression(&mut self, x: AffineUN) -> String {
        let expr = &self.g.exprs[x.id];
        let mut lanes = vec![Vec::new(); limbs(x)];
        for (i, &v) in expr.constant.iter().enumerate() {
            if v != 0 {
                lanes[i].push(format!("{v}u64"));
            }
        }
        for term in &expr.terms {
            let name = match term.source {
                Source::Witness(WitnessUN {
                    expression: wire, ..
                }) => {
                    assert_ne!(wire, x, "missing witness producer");
                    self.require(wire);
                    format!("v{}", wire.id)
                }
                Source::Application(id, lane) => {
                    self.application(id);
                    format!("a{id}_{lane}")
                }
            };
            wiring::chunks(
                term.src_offset,
                term.dst_offset,
                term.length,
                |s, d, mask| {
                    let mut value = format!("{name}[{}]", s / 64);
                    if s % 64 != 0 {
                        value = format!("({value} >> {})", s % 64);
                    }
                    if mask != u64::MAX {
                        value = format!("({value} & {mask}u64)");
                    }
                    if d % 64 != 0 {
                        value = format!("({value} << {})", d % 64);
                    }
                    lanes[d / 64].push(value);
                },
            );
        }
        let values = lanes
            .into_iter()
            .map(|terms| {
                if terms.is_empty() {
                    "0".to_string()
                } else {
                    terms.join(" ^ ")
                }
            })
            .collect::<Vec<_>>();
        format!("[{}]", values.join(", "))
    }
}
