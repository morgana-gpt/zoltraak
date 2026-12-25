//! Direct WG1 execution for bounded call trees. Each component is an ordinary
//! Rust function. The application chooses how to parallelize independent roots.
use super::codegen::{Emitter, limbs};
use super::execution::Producer;
use super::*;
use std::fmt::Write;

impl<C: Config> Builder<'_, C> {
    // Keep native call lanes intact. Only the permutation encoder pads tuples.
    fn direct_args(
        &self,
        target: AffineUN,
        inputs: impl IntoIterator<Item = AffineUN>,
    ) -> Vec<AffineUN> {
        assert_eq!(target.bits(), C::COMPONENT_ID_BITS);
        assert!(target.bits() <= 64, "direct target must fit a word");
        let args: Vec<_> = std::iter::once(target).chain(inputs).collect();
        for &x in &args {
            self.validate(x);
        }
        args
    }

    /// A synchronous execution effect, without a permutation constraint.
    /// For ordinary calls, use call_sync to bind the results to the callee.
    pub fn invoke_sync<const N: usize>(
        &mut self,
        target: AffineUN,
        args: &[Val],
        result_bits: [usize; N],
    ) -> [Val; N] {
        self.invoke(target, args, result_bits, SiteKind::Call)
    }

    /// Build-time sized version of [`Self::invoke_sync`] for protocols that
    /// add their own lanes to the application's result signature.
    pub fn invoke_sync_dyn(
        &mut self,
        target: AffineUN,
        args: &[Val],
        result_bits: &[usize],
    ) -> Vec<Val> {
        self.invoke_site(target, args, result_bits, SiteKind::Call)
    }

    pub(super) fn invoke<const N: usize>(
        &mut self,
        target: AffineUN,
        args: &[Val],
        result_bits: [usize; N],
        kind: SiteKind,
    ) -> [Val; N] {
        self.invoke_site(target, args, &result_bits, kind)
            .try_into()
            .unwrap()
    }

    fn invoke_site(
        &mut self,
        target: AffineUN,
        args: &[Val],
        result_bits: &[usize],
        kind: SiteKind,
    ) -> Vec<Val> {
        let args = self.direct_args(target, args.iter().map(|x| x.expression));
        let results: Vec<_> = result_bits.iter().map(|&bits| self.private(bits)).collect();
        self.data.ir.advice.push(Site {
            native_args: false,
            decl: Advice {
                path: "invoke_sync",
                stateful: true,
                widths: vec![],
            },
            kind,
            args,
            results: results.clone(),
        });
        results
    }
}

#[derive(Debug)]
pub(super) struct TailCall {
    repeat: Option<(AffineUN, Vec<AffineUN>)>,
    exit: Vec<AffineUN>,
    result_bits: Vec<usize>,
}

impl ComponentIr {
    pub(super) fn forwarded_bits(&self) -> &[usize] {
        self.tail_call.as_ref().map_or(&[], |end| &end.result_bits)
    }

    pub(super) fn output_bits(&self) -> impl Iterator<Item = usize> + '_ {
        self.outputs
            .iter()
            .map(|v| v.bits())
            .chain(self.forwarded_bits().iter().copied())
    }
}

impl<C: CallConvention> Builder<'_, C> {
    /// End one step of a post-test loop. A set bit calls this component
    /// with the next context. A clear bit calls the given target with its
    /// own argument layout. Both calls pass results onward through arguments.
    /// This replaces `wtns_return([])` and emits one authenticated send.
    pub fn finish_loop(
        &mut self,
        again: AffineUN,
        next: &[AffineUN],
        (target, args): (AffineUN, &[AffineUN]),
    ) {
        self.forward_loop(again, next, (target, args), &[]);
    }

    /// Stream steps as in [`Self::finish_loop`] and forward the exit's native
    /// output buffer. Results are executor-only. The caller and exit must
    /// authenticate them separately, e.g. with a single-use message.
    pub fn forward_loop(
        &mut self,
        again: AffineUN,
        next: &[AffineUN],
        (target, args): (AffineUN, &[AffineUN]),
        result_bits: &[usize],
    ) {
        let (n, cid) = self.incoming.expect("loop requires wtns_inputs");
        assert_eq!(
            self.data.ir.inputs.len(),
            n,
            "loop inputs must be the context"
        );
        assert_eq!(n, next.len(), "loop context arity");
        for (&input, &x) in self.data.ir.inputs.iter().zip(next) {
            self.equal(input.expression, x);
        }
        self.validate(again);
        assert_eq!(again.bits(), 1, "loop condition must be one bit");
        let repeat = C::call_tuple(self, cid, next, &[]);
        let leave = C::call_tuple(self, target, args, &[]);
        let tuple = helpers::select_tuple(self, again, repeat, leave);
        self.left(&tuple);
        self.set_tail(Some((again, next.to_vec())), target, args, result_bits);
    }

    /// Pass the caller's output buffer to another component. The outgoing
    /// call authenticates its arguments. The protocol binds the final reply.
    pub fn forward_call(&mut self, target: AffineUN, args: &[AffineUN], result_bits: &[usize]) {
        self.constrain_call(target, args, &[]);
        self.set_tail(None, target, args, result_bits);
    }

    fn set_tail(
        &mut self,
        repeat: Option<(AffineUN, Vec<AffineUN>)>,
        target: AffineUN,
        args: &[AffineUN],
        result_bits: &[usize],
    ) {
        for &bits in result_bits {
            check_width(bits);
        }
        let exit = self.direct_args(target, args.iter().copied());
        self.wtns_return([]);
        self.data.ir.tail_call = Some(Box::new(TailCall {
            repeat,
            exit,
            result_bits: result_bits.to_vec(),
        }));
    }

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
    match component_index(id) {
"#,
        );
        for (i, c) in self.components.iter().enumerate() {
            let inputs: Vec<_> = c.ir.inputs.iter().map(|v| v.bits()).collect();
            let outputs: Vec<_> = c.ir.output_bits().collect();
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
        let root = self.component_ids(self.root).primary();
        let plan = self.components[self.root].ir.execution();
        let (n, m) = (plan.input_words, plan.output_words);
        writeln!(out, r#"
pub fn wg1_at_into<const M:usize>(state: &mut State, component: usize, inputs: &[u64], records: &mut impl RecordSink) -> [u64;M] {{
    Target::init_root(state,component,&METADATA[component_index(component)]);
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
"#).unwrap();
        self.emit_generate(&mut out, m);
        out
    }
}

fn emit_call(e: &mut Emitter<'_>, call: &[AffineUN], results: &[usize], dst: &str) {
    let (target, args) = call.split_first().unwrap();
    let widths: Vec<_> = args.iter().map(|v| v.bits).collect();
    let n: usize = args.iter().map(|&x| limbs(x)).sum();
    writeln!(e.out, " let mut args = [0u64;{n}];").unwrap();
    let mut off = 0;
    for &x in args {
        let end = off + limbs(x);
        writeln!(
            e.out,
            " args[{off}..{end}].copy_from_slice({});",
            e.reference(x)
        )
        .unwrap();
        off = end;
    }
    writeln!(e.out," call(state,records,usize::try_from(({})[0]).unwrap(),&args,{dst},Some((&{widths:?},&{results:?})));",e.reference(*target)).unwrap();
}

fn emit_direct(e: &mut Emitter<'_>, i: usize) {
    e.state = "state";
    let ir = e.g;
    let plan = ir.execution();
    let (n, m, a) = (plan.input_words, plan.output_words, plan.advice_words);
    writeln!(e.out, "#[allow(unused_variables, unused_mut)]\nfn visit_{i}(state:&mut State, records:&mut impl RecordSink, inputs:&[u64;{n}], outputs:&mut [u64;{m}]) {{
        let mut inputs = *inputs;").unwrap();
    let repeat = ir.tail_call.as_ref().and_then(|end| end.repeat.as_ref());
    if repeat.is_some() {
        e.out.push_str("loop {\n");
    }
    writeln!(e.out, " let mut advice = [0u64;{a}];").unwrap();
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
            SiteKind::Immediate | SiteKind::Ordered => e.invoke(site, Some("state")),
            SiteKind::Call | SiteKind::Custom => {
                let bits: Vec<_> = site.results.iter().map(|v| v.bits()).collect();
                let words: usize = bits.iter().map(|n| n.div_ceil(64)).sum();
                writeln!(e.out, " let mut result = [0u64;{words}];").unwrap();
                emit_call(e, &site.args, &bits, "&mut result");
                let mut off = 0;
                for &v in &site.results {
                    e.load(v, "result", off);
                    off += limbs(v.expression);
                }
            }
            SiteKind::Resolve => unreachable!(),
            SiteKind::Deferred => panic!("synchronous WG1 cannot suspend on a Destination"),
        }
    }
    for (&x, &off) in ir.outputs.iter().zip(&plan.output_offsets) {
        e.require(x);
        writeln!(
            e.out,
            " outputs[{off}..{}].copy_from_slice({});",
            off + limbs(x),
            e.reference(x)
        )
        .unwrap();
    }
    for &(x, off) in &plan.lanes {
        writeln!(
            e.out,
            " advice[{off}..{}].copy_from_slice({});",
            off + limbs(x),
            e.reference(x)
        )
        .unwrap();
    }
    writeln!(e.out, " records.record({i}, &inputs, &advice);").unwrap();
    if let Some((again, next)) = repeat {
        // Feed the next iteration directly. Each step still records its
        // own WG1 instance. The exit uses the ordinary typed dispatcher.
        e.require(*again);
        for &x in next {
            e.require(x);
        }
        writeln!(e.out, " if ({})[0] != 0 {{", e.reference(*again)).unwrap();
        for (&input, &x) in ir.inputs.iter().zip(next) {
            let Producer::Input(_, off) = plan.producers[input.expression.id] else {
                unreachable!()
            };
            writeln!(
                e.out,
                " inputs[{off}..{}].copy_from_slice({});",
                off + limbs(x),
                e.reference(x)
            )
            .unwrap();
        }
        e.out.push_str("continue;\n}\n");
    }
    if let Some(end) = &ir.tail_call {
        for &x in &end.exit {
            e.require(x);
        }
        emit_call(e, &end.exit, &end.result_bits, "outputs");
    }
    if repeat.is_some() {
        e.out.push_str("break;\n}\n");
    }
    e.out.push_str("}\n");
}
