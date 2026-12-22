//! Direct WG1 execution for bounded call trees. Each component is an ordinary
//! Rust function. The application chooses how to parallelize independent roots.
use super::codegen::{Emitter, limbs};
use super::execution::Producer;
use super::*;
use std::fmt::Write;

impl<C: Config> Builder<'_, C> {
    /// A synchronous execution effect, without a permutation constraint.
    /// For ordinary calls, use call_sync to bind the results to the callee.
    pub fn invoke_sync<const N: usize>(
        &mut self,
        target: AffineUN,
        args: &[Val],
        result_bits: [usize; N],
    ) -> [Val; N] {
        assert_eq!(target.bits, C::COMPONENT_ID_BITS);
        assert!(target.bits <= 64, "direct target must fit a word");
        let args: Vec<_> = std::iter::once(target)
            .chain(args.iter().map(|x| x.expression))
            .collect();
        for &x in &args {
            self.validate(x);
        }
        let results = result_bits.map(|bits| self.private(bits));
        self.data.ir.advice.push(Site {
            decl: Advice {
                path: "invoke_sync",
                stateful: true,
                widths: vec![],
            },
            kind: SiteKind::Call,
            args,
            results: results.to_vec(),
        });
        results
    }
}

impl<C: CallConvention> Builder<'_, C> {
    /// Execute a child immediately and bind its authenticated arguments and
    /// results using the same convention as wtns_input and wtns_return.
    pub fn call_sync<const N: usize>(
        &mut self,
        target: AffineUN,
        args: &[AffineUN],
        result_bits: [usize; N],
    ) -> [AffineUN; N] {
        let inputs: Vec<_> = args.iter().copied().map(Val::from).collect();
        let result = self
            .invoke_sync(target, &inputs, result_bits)
            .map(|v| self.to_wtns(v));
        self.constrain_call(target, args, &result);
        result
    }
}

impl BuiltProgram {
    pub(super) fn direct_wg1(&self, mut out: String) -> String {
        let kernels = self.binary_definitions();
        let mut functions = String::new();
        out.push_str(
            r#"
pub use zoltraak_witness_runtime::discovery::RecordSink;

fn call(state: &mut State, records: &mut impl RecordSink, id: usize,
        inputs: &[u64], outputs: &mut [u64], signature: Option<(&[usize], &[usize])>) {
    match id {
"#,
        );
        for (i, c) in self.components.iter().enumerate() {
            let inputs: Vec<_> = c.ir.inputs.iter().map(|v| v.bits()).collect();
            let outputs: Vec<_> = c.ir.outputs.iter().map(|v| v.bits()).collect();
            writeln!(
                out,
                "{i} => {{
                if let Some((args, results)) = signature {{
                    let expected: &[usize] = &{inputs:?}; assert_eq!(args, expected, \"wrong argument widths\");
                    let expected: &[usize] = &{outputs:?}; assert_eq!(results, expected, \"wrong result widths\");
                }}
                visit_{i}(state,records,inputs.try_into().unwrap(),outputs.try_into().unwrap());
            }},"
            )
            .unwrap();
            writeln!(functions, "// {}", self.symbols[i]).unwrap();
            let mut e = Emitter::new(&c.ir, &mut functions, &kernels);
            emit_direct(&mut e, i);
        }
        out.push_str("_ => panic!(\"unknown component\"),\n}}\n");
        out.push_str(&functions);
        let root = self.root;
        let plan = self.components[root].ir.execution();
        let (n, m) = (plan.input_words, plan.output_words);
        writeln!(out, r#"
pub fn wg1_at_into<const M:usize>(state: &mut State, component: usize, inputs: &[u64], records: &mut impl RecordSink) -> [u64;M] {{
    Target::init_root(state,component,&METADATA[component]);
    let mut outputs = [0;M];
    call(state,records,component,inputs,&mut outputs,None);
    outputs
}}
pub fn wg1_into(state:&mut State, inputs:&[u64;{n}], records:&mut impl RecordSink) -> [u64;{m}] {{
    wg1_at_into(state,{root},inputs,records)
}}
pub fn wg1_at<const M:usize>(state: &mut State, component: usize, inputs: &[u64]) -> (Vec<Instance>, [u64;M]) {{
    let mut records = Vec::new();
    let outputs = wg1_at_into(state,component,inputs,&mut records);
    (records,outputs)
}}
pub fn wg1(state:&mut State, inputs:&[u64;{n}]) -> (Vec<Instance>, [u64;{m}]) {{
    wg1_at(state,{root},inputs)
}}
pub fn generate() -> (Vec<Instance>, [u64;{m}]) {{
    wg1(&mut State::default(),Target::inputs().as_ref().try_into().expect("WG1 input word count"))
}}"#).unwrap();
        out
    }
}

fn emit_direct(e: &mut Emitter<'_>, i: usize) {
    let ir = e.g;
    let plan = ir.execution();
    let (n, m, a) = (plan.input_words, plan.output_words, plan.advice_words);
    writeln!(e.out, "#[allow(unused_variables, unused_mut)]\nfn visit_{i}(state:&mut State, records:&mut impl RecordSink, inputs:&[u64;{n}], outputs:&mut [u64;{m}]) {{
        let mut inputs = *inputs;
        let mut advice = [0u64;{a}];").unwrap();
    for &v in &ir.inputs {
        let Producer::Input(_, off) = plan.producers[v.expression.id] else {
            unreachable!()
        };
        if v.bits() % 64 != 0 {
            writeln!(
                e.out,
                " inputs[{}] &= {}u64;",
                off + v.bits() / 64,
                (1u64 << (v.bits() % 64)) - 1
            )
            .unwrap();
        }
        e.load(v, "inputs", off);
    }
    for site in ir.advice.iter().filter(|s| s.decl.stateful) {
        for &x in &site.args {
            e.require(x);
        }
        match site.kind {
            SiteKind::Immediate => e.invoke(site, Some("state")),
            SiteKind::Call => {
                let (target, args) = site.args.split_first().unwrap();
                let widths: Vec<_> = args.iter().map(|v| v.bits).collect();
                let results: Vec<_> = site.results.iter().map(|v| v.bits()).collect();
                let n: usize = args.iter().map(|&x| limbs(x)).sum();
                let m: usize = site.results.iter().map(|v| limbs(v.expression)).sum();
                writeln!(
                    e.out,
                    " let mut args = [0u64;{n}];\n let mut result = [0u64;{m}];"
                )
                .unwrap();
                let mut off = 0;
                for &x in args {
                    let end = off + limbs(x);
                    writeln!(e.out, " args[{off}..{end}].copy_from_slice(&v{});", x.id).unwrap();
                    off = end;
                }
                writeln!(e.out," call(state,records,usize::try_from(v{}[0]).unwrap(),&args,&mut result,Some((&{widths:?},&{results:?})));",target.id).unwrap();
                off = 0;
                for &v in &site.results {
                    e.load(v, "result", off);
                    off += limbs(v.expression);
                }
            }
            SiteKind::Deferred => panic!("synchronous WG1 cannot suspend on a Destination"),
        }
    }
    for (&x, &off) in ir.outputs.iter().zip(&plan.output_offsets) {
        e.require(x);
        writeln!(
            e.out,
            " outputs[{off}..{}].copy_from_slice(&v{});",
            off + limbs(x),
            x.id
        )
        .unwrap();
    }
    for &(x, off) in &plan.lanes {
        writeln!(
            e.out,
            " advice[{off}..{}].copy_from_slice(&v{});",
            off + limbs(x),
            x.id
        )
        .unwrap();
    }
    writeln!(e.out, " records.record({i}, &inputs, &advice);\n}}").unwrap();
}
