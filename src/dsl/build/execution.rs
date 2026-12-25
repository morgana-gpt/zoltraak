//! WGC resolves producers and the WG1/WG2 record ABI once per finalized IR.
//! Tasklets and writers select different roots from this same dependency graph.
use super::{codegen::limbs, *};

#[derive(Debug, Clone, Copy)]
pub(super) enum Producer {
    Input(Val, usize), // word offset
    Stateful(usize),   // recorded lane
    Pure(usize),       // advice site
    Product(usize),
    Affine,
}

#[derive(Debug)]
pub(super) struct ExecutionPlan {
    pub producers: Vec<Producer>,
    pub dependencies: Vec<Vec<AffineUN>>,
    pub input_words: usize,
    pub advice_words: usize,
    pub lanes: Vec<(AffineUN, usize)>,
    pub output_offsets: Vec<usize>,
    pub output_words: usize,
}

impl ComponentIr {
    pub(super) fn execution(&self) -> &ExecutionPlan {
        self.execution.get_or_init(|| ExecutionPlan::build(self))
    }
}

impl ExecutionPlan {
    fn build(ir: &ComponentIr) -> Self {
        let mut producers = vec![Producer::Affine; ir.exprs.len()];
        let mut input_words = 0usize;
        for &Val { expression: x } in &ir.inputs {
            producers[x.id] = Producer::Input(x.into(), input_words);
            input_words = input_words
                .checked_add(limbs(x))
                .expect("input size overflow");
        }
        let mut advice_words = 0usize;
        let mut lanes = Vec::new();
        let mut recorded = |x: AffineUN| {
            let lane = lanes.len();
            lanes.push((x, advice_words));
            advice_words = advice_words
                .checked_add(limbs(x))
                .expect("advice size overflow");
            Producer::Stateful(lane)
        };
        for (i, site) in ir.advice.iter().enumerate() {
            for &Val { expression: x } in &site.results {
                producers[x.id] = if site.decl.stateful {
                    recorded(x)
                } else {
                    Producer::Pure(i)
                };
            }
        }
        input_words
            .checked_add(advice_words)
            .expect("WG1 frame size overflow");
        for (i, product) in ir.products.iter().enumerate() {
            producers[product.result.expression.id] = Producer::Product(i);
        }
        let mut dependencies = vec![Vec::new(); producers.len()];
        for (i, args) in dependencies.iter_mut().enumerate() {
            match producers[i] {
                // Records are leaves even when materialized as self-referencing W terms.
                Producer::Input(..) | Producer::Stateful(_) => (),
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
            advice_words,
            lanes,
            output_offsets,
            output_words,
        }
    }

    pub fn lane(&self, x: AffineUN) -> usize {
        let Producer::Stateful(i) = self.producers[x.id] else {
            panic!("expected a recorded advice result")
        };
        i
    }
}
