//! Emit straight-line Rust for a component. The caller selects the roots and
//! supplies inputs and stateful results. Dependency traversal only invokes pure advice.
use super::*;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

pub(super) fn limbs(x: AffineUN) -> usize {
    x.bits.div_ceil(64)
}
/// One per generated function. All caches live at code generation time.
pub(super) struct Emitter<'a> {
    pub(super) g: &'a ComponentIr,
    kernels: &'a [&'a affine::BinaryDefinition],
    pub(super) out: &'a mut String,
    defined: HashSet<usize>,
    applications: HashSet<usize>,
    frame_used: std::cell::Cell<bool>,
    frames: HashMap<usize, usize>,
    reads: HashMap<usize, String>,
    pub(super) state: &'static str,
    borrowed: HashSet<usize>,
    pending: Vec<(AffineUN, usize)>,
    plan: &'a execution::ExecutionPlan,
    writer: bool,
}
impl<'a> Emitter<'a> {
    pub(super) fn new(
        g: &'a ComponentIr,
        out: &'a mut String,
        kernels: &'a [&'a affine::BinaryDefinition],
    ) -> Self {
        Self {
            g,
            kernels,
            out,
            plan: g.execution(),
            writer: false,
            defined: HashSet::new(),
            applications: HashSet::new(),
            frame_used: std::cell::Cell::new(false),
            frames: HashMap::new(),
            reads: HashMap::new(),
            state: "state.state",
            borrowed: HashSet::new(),
            pending: Vec::new(),
        }
    }

    pub(super) fn load_frame(&mut self, x: AffineUN, start: usize) {
        assert!(self.defined.insert(x.id));
        self.frames.insert(x.id, start);
    }

    pub(super) fn load_borrowed(&mut self, x: AffineUN, source: &str, start: usize) {
        let end = start + limbs(x);
        writeln!(
            self.out,
            " let v{}: &[u64; {}] = {source}[{start}..{end}].try_into().unwrap();",
            x.id,
            limbs(x)
        )
        .unwrap();
        assert!(self.defined.insert(x.id));
        self.borrowed.insert(x.id);
    }

    pub(super) fn frame(&self, x: AffineUN) -> Option<usize> {
        self.frames.get(&x.id).copied()
    }

    // Emit a single shared borrow for this straight-line region, only if
    // it accessed the frame. A callback ends the region and can grow frames.
    pub(super) fn finish_reads(&mut self, start: usize) {
        if self.frame_used.take() {
            let words = self.plan.input_words + self.plan.advice_words;
            self.out.insert_str(
                start,
                &format!(
                    " let frame = unsafe {{ state.dispatcher.frame_static::<{words}>(id) }};\n"
                ),
            );
        }
    }

    /// Borrow only at the use site. Never retain a frame borrow across advice.
    pub(super) fn reference(&self, x: AffineUN) -> String {
        if let Some(read) = self.reads.get(&x.id) {
            if !self.frames.is_empty() {
                self.frame_used.set(true);
            }
            read.clone()
        } else if let Some(offset) = self.frame(x) {
            self.frame_used.set(true);
            format!("frame.words::<{offset},{}>()", limbs(x))
        } else if self.borrowed.contains(&x.id) {
            format!("v{}", x.id)
        } else {
            format!("&v{}", x.id)
        }
    }

    fn word(&self, x: AffineUN, index: usize) -> String {
        format!("({})[{index}]", self.reference(x))
    }

    fn load_saved(&mut self, x: AffineUN, source: &str, start: usize) {
        let end = start + limbs(x);
        writeln!(
            self.out,
            " let v{}: [u64; {}] = {source}[{start}..{end}].try_into().unwrap();",
            x.id,
            limbs(x)
        )
        .unwrap();
        assert!(self.defined.insert(x.id));
    }

    /// Bind a recorded value to a fixed-size local read from a packed limb slice.
    pub(super) fn load(&mut self, slot: Val, source: &str, start: usize) {
        self.load_saved(slot.expression, source, start);
    }

    pub(super) fn writer(
        g: &'a ComponentIr,
        out: &'a mut String,
        kernels: &'a [&'a affine::BinaryDefinition],
    ) -> Self {
        Self {
            writer: true,
            state: "state",
            ..Self::new(g, out, kernels)
        }
    }

    /// Normalize externally supplied records once at the WG2 boundary.
    fn load_record(&mut self, slot: Val, source: &str, offset: usize) {
        let x = slot.expression;
        if x.bits % 64 == 0 {
            return self.load_borrowed(x, source, offset);
        }
        let mask = (1u64 << (x.bits % 64)) - 1;
        let last = x.bits / 64;
        let end = offset + limbs(x);
        writeln!(
            self.out,
            " let mut v{}: [u64; {}] = {source}[{offset}..{end}].try_into().unwrap();",
            x.id,
            limbs(x)
        )
        .unwrap();
        writeln!(self.out, " v{}[{last}] &= {mask}u64;", x.id).unwrap();
        assert!(self.defined.insert(x.id));
    }

    pub(super) fn invoke(&mut self, s: &Site, state: Option<&str>) {
        assert_eq!(
            state.is_some(),
            s.decl.stateful,
            "wrong advice calling convention"
        );
        if s.kind == SiteKind::Resolve {
            let x = s.results[0].expression;
            let read = format!(
                "::{}::resolve({}, {})",
                s.decl.path,
                self.state,
                self.reference(s.args[0])
            );
            if self.writer {
                writeln!(self.out, " let v{} = {read};", x.id).unwrap();
                self.borrowed.insert(x.id);
            } else {
                // Resolve on use. Do not hold a borrow across a mutable callback.
                self.reads.insert(x.id, read);
            }
            assert!(self.defined.insert(x.id));
            return;
        }
        let state_arg = state.map_or_else(String::new, |name| format!("{name},"));
        // Finish frame reads before borrowing the dispatcher for a callback
        // that can grow the frame table.
        let frame_args = state.is_some()
            && s.args
                .iter()
                .any(|&x| self.frame(x).is_some() || self.reads.contains_key(&x.id));
        let native = s.native_args;
        let method = if native { "invoke_native" } else { "invoke" };
        let mut inputs = String::new();
        for (i, &x) in s.args.iter().enumerate() {
            assert!(self.defined.contains(&x.id));
            let source = self.reference(x);
            if native && limbs(x) == 1 {
                // Read scalars before the callback borrows both owners. Only
                // the definition-site codec knows the program's native type.
                writeln!(self.out, " let arg_{i}: u64 = ({source})[0];").unwrap();
                write!(inputs, "arg_{i},").unwrap();
            } else if frame_args && (self.frame(x).is_some() || self.reads.contains_key(&x.id)) {
                // The callback mutably borrows the dispatcher and program state.
                // Only inputs borrowed from those owners need local storage.
                writeln!(self.out, " let arg_{i}: [u64; {}] = *({source});", limbs(x)).unwrap();
                write!(inputs, "&arg_{i},").unwrap();
            } else {
                write!(inputs, "{source},").unwrap();
            }
        }
        if !native {
            inputs = format!("[{inputs}],");
        }
        let mut outputs = String::new();
        if s.kind != SiteKind::Deferred {
            for &Val { expression: x } in &s.results {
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
        if s.kind == SiteKind::Deferred {
            writeln!(
                self.out,
                " ::{}::{method}{specialization}({state_arg}{inputs}destinations);",
                s.decl.path
            )
            .unwrap();
            return;
        }
        writeln!(
            self.out,
            " ::{}::{method}{specialization}({state_arg}{inputs}[{outputs}]);",
            s.decl.path
        )
        .unwrap();
        for &Val { expression: x } in &s.results {
            assert!(self.defined.insert(x.id), "duplicate witness producer");
        }
    }

    fn application(&mut self, id: usize) {
        if !self.applications.insert(id) {
            return;
        }
        let app = &self.g.applications[id];
        let native = match self.g.defs[app.definition].as_ref() {
            AffineDefinition::Binary(b) => b,
            AffineDefinition::FieldScale(k) => {
                let x = app.arguments[0];
                let lo = self.word(x, 0);
                let hi = self.word(x, 1);
                writeln!(self.out, " let a{id}_0 = {{ use ::zoltraak_witness_runtime::E; let p = E::new({lo},{hi}) * E::new({},{}); [p.c0,p.c1] }};", k.c0,k.c1).unwrap();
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
            .map(|&x| self.reference(x))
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
        // A long unrolled circuit can exceed the compiler thread's stack.
        // Resume each producer at its next argument, preserving emission order.
        self.pending.push((x, 0));
        while let Some((node, next)) = self.pending.last_mut() {
            if let Some(&arg) = self.plan.dependencies[node.id].get(*next) {
                *next += 1;
                if !self.defined.contains(&arg.id) {
                    self.pending.push((arg, 0));
                }
            } else {
                let (ready, _) = self.pending.pop().unwrap();
                self.define(ready);
            }
        }
    }

    fn define(&mut self, x: AffineUN) {
        use execution::Producer;
        let rhs = match self.plan.producers[x.id] {
            Producer::Input(_, offset) => {
                assert!(self.writer, "WG1 missing input binding");
                return self.load_record(x.into(), "inputs", offset);
            }
            Producer::Stateful(lane) => {
                assert!(self.writer, "WG1 missing advice binding");
                return self.load_record(x.into(), "advice", self.plan.lanes[lane].1);
            }
            Producer::Pure(site) => return self.invoke(&self.g.advice[site], None),
            Producer::Affine => self.expression(x),
            Producer::Product(i) => {
                let Product {
                    field,
                    operands: [a, b],
                    ..
                } = self.g.products[i];

                if field {
                    let (a0, a1, b0, b1) = (
                        self.word(a, 0),
                        self.word(a, 1),
                        self.word(b, 0),
                        self.word(b, 1),
                    );
                    format!(
                        "{{ let p = ::zoltraak_witness_runtime::E::new({a0},{a1})*::zoltraak_witness_runtime::E::new({b0},{b1}); [p.c0,p.c1] }}"
                    )
                } else {
                    let values = (0..limbs(x))
                        .map(|i| format!("{} & {}", self.word(a, i), self.word(b, i)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("[{values}]")
                }
            }
        };
        writeln!(self.out, " let v{}: [u64; {}] = {rhs};", x.id, limbs(x)).unwrap();
        self.defined.insert(x.id);
    }

    fn expression(&mut self, x: AffineUN) -> String {
        let expr = self.g.exprs[x.id]
            .as_ref()
            .expect("missing private producer");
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
                    assert!(self.defined.contains(&wire.id));
                    format!("({})", self.reference(wire))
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
