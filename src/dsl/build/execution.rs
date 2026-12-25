//! WGC resolves producers and the WG1/WG2 record ABI once per finalized IR.
//! Tasklets and writers select different roots from this same dependency graph.
use super::{codegen::limbs, *};

#[derive(Debug, Clone, Copy)]
pub(super) enum Producer {
    Local,           // WG1-only input or effect result
    Input(usize),    // offset in WG2 inputs
    Stateful(usize), // offset in WG2 advice
    Pure(usize),     // advice site
    Product(usize),
    Affine,
}

#[derive(Debug)]
pub(super) struct ExecutionPlan {
    pub producers: Vec<Producer>,
    pub dependencies: Vec<Vec<AffineUN>>,
    pub input_words: usize,
    pub input_offsets: Vec<usize>,
    pub saved_inputs: usize,
    pub frame_words: usize,
    pub output_offsets: Vec<usize>,
    pub output_words: usize,
}

impl ComponentIr {
    pub(super) fn execution(&self) -> &ExecutionPlan {
        self.execution.get().expect("plan frames before emission")
    }
}

impl ExecutionPlan {
    fn build(ir: &ComponentIr) -> Self {
        let mut producers = vec![Producer::Affine; ir.exprs.len()];
        let mut input_words = 0usize;
        let mut input_offsets = Vec::new();
        for &Val { expression: x } in &ir.inputs {
            input_offsets.push(input_words);
            producers[x.id] = Producer::Local;
            input_words = input_words
                .checked_add(limbs(x))
                .expect("input size overflow");
        }
        for (i, site) in ir.advice.iter().enumerate() {
            for &Val { expression: x } in &site.results {
                producers[x.id] = if site.decl.stateful {
                    Producer::Local
                } else {
                    Producer::Pure(i)
                };
            }
        }
        for (i, product) in ir.products.iter().enumerate() {
            producers[product.result.expression.id] = Producer::Product(i);
        }
        let mut dependencies = vec![Vec::new(); producers.len()];
        for (i, args) in dependencies.iter_mut().enumerate() {
            match producers[i] {
                // Records are leaves even when materialized as self-referencing W terms.
                Producer::Local => (),
                Producer::Input(_) | Producer::Stateful(_) => unreachable!(),
                Producer::Pure(site) => args.extend_from_slice(&ir.advice[site].args),
                Producer::Product(p) => args.extend_from_slice(&ir.products[p].operands),
                Producer::Affine => {
                    for term in &ir.exprs[i].as_ref().expect("missing value producer").terms {
                        match term.source {
                            Source::Application(k, _) => {
                                args.extend_from_slice(&ir.applications[k].arguments)
                            }
                            Source::Witness(w) => args.push(w.expression),
                        }
                    }
                }
            }
            assert!(
                args.iter().all(|x| x.id < i),
                "non-topological value dependency"
            );
        }
        let mut output_words = 0usize;
        let output_offsets = ir
            .output_bits()
            .map(|bits| {
                let offset = output_words;
                output_words = offset
                    .checked_add(bits.div_ceil(64))
                    .expect("output size overflow");
                offset
            })
            .collect();
        Self {
            producers,
            dependencies,
            input_words,
            input_offsets,
            saved_inputs: 0,
            frame_words: 0,
            output_offsets,
            output_words,
        }
    }

    // WG2 recomputes pure values. Only their input and effect dependencies
    // need slots, even when WG1 also uses them to choose a successor.
    fn live(&self, c: &BuiltComponent) -> Vec<bool> {
        let mut live = vec![false; self.producers.len()];
        for x in c
            .witnesses()
            .map(|w| w.expression)
            .chain(c.targets().map(|t| t.expression))
        {
            live[x.id] = true;
        }
        if c.custom.is_some() {
            live[c.ir.inputs[0].expression.id] = true;
            live[c.ir.outputs[0].id] = true;
        }
        for i in (0..live.len()).rev() {
            if live[i] {
                for x in &self.dependencies[i] {
                    live[x.id] = true;
                }
            }
        }
        live
    }

    fn append(&mut self, x: AffineUN, input: bool) {
        self.producers[x.id] = if input {
            Producer::Input(self.frame_words)
        } else {
            Producer::Stateful(self.frame_words - self.saved_inputs)
        };
        self.frame_words = self
            .frame_words
            .checked_add(limbs(x))
            .expect("frame overflow");
        if input {
            self.saved_inputs = self.frame_words;
        }
    }
}

impl BuiltProgram {
    // Plan on first emission so building a verifier never retains WG1 graphs.
    // A pre-fork local needs a slot if any descendant reads it. Locals created
    // after the fork belong to disjoint prefixes and reuse the same suffix.
    pub(super) fn plan_frames(&self) {
        for paths in &self.paths {
            let family = || paths.iter().map(|&i| &self.components[i]);
            if family().all(|c| c.ir.execution.get().is_some()) {
                continue;
            }
            let mut used = std::collections::HashSet::new();
            let plans: Vec<_> = family()
                .map(|c| {
                    let plan = ExecutionPlan::build(&c.ir);
                    let live = plan.live(c);
                    for (path, x) in locals(c) {
                        if live[x.id] {
                            used.insert((path, x.id));
                        }
                    }
                    plan
                })
                .collect();
            for (c, mut plan) in family().zip(plans) {
                c.ir.execution.get_or_init(|| {
                    for (path, x) in locals(c) {
                        if used.contains(&(path, x.id)) {
                            plan.append(x, x.id < c.ir.inputs.len());
                        }
                    }
                    plan
                });
            }
        }
    }
}

fn locals(c: &BuiltComponent) -> impl Iterator<Item = (Vec<bool>, AffineUN)> + '_ {
    let inputs = c.ir.inputs.iter().map(|x| (vec![], x.expression));
    let effects =
        c.ir.advice
            .iter()
            .enumerate()
            .filter(|(_, s)| s.decl.stateful);
    inputs.chain(effects.flat_map(move |(i, s)| {
        let path: Vec<_> = c
            .decisions
            .iter()
            .take_while(|d| d.after_advice <= i)
            .map(|d| d.taken)
            .collect();
        s.results.iter().map(move |v| (path.clone(), v.expression))
    }))
}
