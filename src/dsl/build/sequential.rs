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
        self.call_sync_lanes(target, args, &result_bits)
            .try_into()
            .unwrap()
    }

    /// Call a component whose arguments and authenticated reply have
    /// named layouts. Use `()` for a call without a payload or reply.
    pub fn call_sync_record<R: Lanes>(&mut self, target: AffineUN, args: impl Lanes) -> R {
        R::from_lanes(self.call_sync_lanes(target, &args.into_lanes(), &R::widths()))
    }

    fn call_sync_lanes(
        &mut self,
        target: AffineUN,
        args: &[AffineUN],
        result_bits: &[usize],
    ) -> Vec<AffineUN> {
        let inputs: Vec<_> = args.iter().copied().map(Val::from).collect();
        let result: Vec<_> = self
            .invoke_sync_dyn(target, &inputs, result_bits)
            .into_iter()
            .map(|v| self.to_wtns(v))
            .collect();
        self.constrain_call(target, args, &result);
        result
    }
}

impl BuiltProgram {
    pub(super) fn direct_wg1(&self, mut out: String) -> GeneratedCrates {
        let mut crates = GeneratedCrates::default();
        out.push_str(
            r#"
pub use zoltraak_witness_runtime::discovery::RecordSink;

type Run<'a> = zoltraak_witness_runtime::discovery::Execution<'a, State>;

/// A single synchronous call during a discovery pass. Only the generated
/// dispatcher can populate it, after a real execution of the whole subtree.
/// Use only for deterministic subtrees without state or queue effects.
pub struct CallMemo {
    component: usize,
    entry: Option<(Box<[u64]>, Box<[u64]>)>,
}

impl CallMemo {
    pub fn new(component: usize) -> Self {
        Self {component, entry: None}
    }

    pub fn inputs(&self) -> Option<&[u64]> {
        self.entry.as_ref().map(|(key, _)| key.as_ref())
    }

    pub fn lookup(&self, inputs: &[u64]) -> Option<&[u64]> {
        let (key, result) = self.entry.as_ref()?;
        (key.as_ref() == inputs).then_some(result.as_ref())
    }
}

// The normal WG1 instantiation has no cache storage or lookup.
trait MemoAccess<R> {
    #[inline]
    fn batch(&mut self, _state: &mut State, _rows: &mut R, _id: usize, _inputs: &[u64], _outputs: &mut [u64]) -> bool { false }
    #[inline]
    fn for_call(&mut self, _id: usize) -> Option<&mut CallMemo> { None }
}
impl<R> MemoAccess<R> for () {}
impl<R> MemoAccess<R> for &mut CallMemo {
    #[inline]
    fn for_call(&mut self, id: usize) -> Option<&mut CallMemo> {
        (id == self.component).then_some(self)
    }
}
struct Batches<F>(F);

impl<R, F: FnMut(&mut State, &mut R, usize, &[u64], &mut [u64]) -> bool> MemoAccess<R> for Batches<F> {
    #[inline]
    fn batch(&mut self, state: &mut State, rows: &mut R, id: usize, inputs: &[u64], outputs: &mut [u64]) -> bool {
        (self.0)(state, rows, id, inputs, outputs)
    }
}

struct Sink<'a, R, C> {
    rows: &'a mut R,
    cache: C,
}

impl<R: RecordSink, C> RecordSink for Sink<'_, R, C> {
    #[inline]
    fn record(&mut self, component: usize, inputs: &[u64], advice: &[u64]) {
        self.rows.record(component, inputs, advice)
    }
}

fn call<R: RecordSink>(state: &mut Run<'_>, records: &mut Sink<'_, R, impl MemoAccess<R>>, id: usize,
        inputs: &[u64], outputs: &mut [u64], signature: Option<(&[usize], &[usize])>) {
    match component_index(id) {
"#,
        );
        for (i, c) in self.components.iter().take(self.dispatch.len()).enumerate() {
            let visit = self.visit_name(i);
            let inputs: Vec<_> = c.ir.inputs.iter().map(|v| v.bits()).collect();
            let outputs: Vec<_> = c.ir.output_bits().collect();
            writeln!(
                out,
                "{i} => {{
                if let Some((args, results)) = signature {{
                    let expected: &[usize] = &{inputs:?}; assert_eq!(args, expected, \"wrong argument widths\");
                    let expected: &[usize] = &{outputs:?}; assert_eq!(results, expected, \"wrong result widths\");
                }}
                if signature.is_some() && !outputs.is_empty() && records.cache.batch(state.state, records.rows, id, inputs, outputs) {{ return; }}
                if signature.is_some() && outputs.is_empty() && records.rows.defer(id, inputs) {{ return; }}
                if signature.is_some() && let Some(memo) = records.cache.for_call(id) && let Some(result) = memo.lookup(inputs) {{
                    outputs.copy_from_slice(result);
                    return;
                }}
                {visit}(state,records,call,inputs.try_into().unwrap(),outputs.try_into().unwrap());
            }},"
            )
            .unwrap();
            crates.insert(self.unit_name("wg1", i), self.emit_family(i));
        }
        out.push_str(
            r#"_ => panic!("unknown component"),
    }
    if signature.is_some() && let Some(memo) = records.cache.for_call(id) && memo.entry.is_none() {
        memo.entry = Some((inputs.into(), outputs.to_vec().into_boxed_slice()));
    }
}
"#,
        );
        // A FIFO job has no reply or synchronous signature. Match the
        // original IDs directly, including aliases, checking the input
        // width at the visit. Keep the checked dispatcher for invalid jobs.
        out.push_str("fn queued<R: RecordSink>(state: &mut Run<'_>, records: &mut Sink<'_, R, impl MemoAccess<R>>, id: usize, inputs: &[u64]) {\n    match id {\n");
        for (i, c) in self.components.iter().take(self.dispatch.len()).enumerate() {
            if c.ir.execution().output_words == 0 {
                let ids = self.dispatch_pattern(i);
                let visit = self.visit_name(i);
                writeln!(
                    out,
                    "        {ids} => {visit}(state,records,call,inputs.try_into().unwrap(),&mut []),"
                )
                .unwrap();
            }
        }
        out.push_str("        _ => call(state,records,id,inputs,&mut [],None),\n    }\n}\n");

        let root = self.component_ids(self.root).primary();
        let plan = self.components[self.root].ir.execution();
        let (n, m) = (plan.input_words, plan.output_words);
        writeln!(out, r#"
pub fn wg1_at_into<const M:usize>(state: &mut State, component: usize, inputs: &[u64], records: &mut impl RecordSink) -> [u64;M] {{
    run_at(state, component, inputs, &mut Sink {{ rows: records, cache: () }})
}}
/// Discovery only. The sink will not see rows for a cached subtree.
/// A witness must always be emitted through the ordinary WG1 entry points.
pub fn wg0_at_into<const M:usize>(state: &mut State, component: usize, inputs: &[u64], records: &mut impl RecordSink, memo: &mut CallMemo) -> [u64;M] {{
    run_at(state, component, inputs, &mut Sink {{ rows: records, cache: memo }})
}}
/// Returning true supplies all rows, state changes and outputs of the
/// complete synchronous subtree. Only batch subtrees with no effects on
/// the parent queue. Returning false runs the ordinary checked call and
/// requires the callback to leave state, rows and outputs untouched.
pub fn wg1_batched<const M: usize, R: RecordSink>(
    state: &mut State, component: usize, inputs: &[u64], records: &mut R,
    handle: impl FnMut(&mut State, &mut R, usize, &[u64], &mut [u64]) -> bool,
) -> [u64;M] {{
    run_at(state, component, inputs, &mut Sink {{ rows: records, cache: Batches(handle) }})
}}
fn run_at<const M:usize, R: RecordSink>(state: &mut State, component: usize, inputs: &[u64], records: &mut Sink<'_, R, impl MemoAccess<R>>) -> [u64;M] {{
    Target::init_root(state,component,&METADATA[component_index(component)]);
    let mut outputs = [0;M];
    let mut run = Run {{ state, pending: Default::default() }};
    call(&mut run,records,component,inputs,&mut outputs,None);
    records.rows.root_complete();
    while let Some((id, args)) = run.pending.pop_front() {{
        queued(&mut run,records,id,&args);
    }}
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
        crates.parent = out;
        crates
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

impl BuiltProgram {
    fn needs_state(&self, i: usize) -> bool {
        self.paths(i).iter().any(|&p| {
            self.components[p].ir.advice.iter().any(|s| {
                matches!(
                    s.kind,
                    SiteKind::Immediate | SiteKind::Ordered | SiteKind::Resolve
                ) && (s.decl.stateful || s.kind == SiteKind::Resolve)
            })
        })
    }

    fn visit_name(&self, i: usize) -> String {
        let module = self.unit_name("wg1", i);
        let mut args = self
            .paths(i)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        if !self.needs_state(i) {
            args.push("_".into());
        }
        args.push("_".into());
        format!("{module}::visit::<{}>", args.join(","))
    }

    fn emit_family(&self, i: usize) -> GeneratedUnit {
        let mut unit = GeneratedUnit::default();
        let mut out = format!(
            "// {}\nuse zoltraak_witness_runtime::discovery::{{Execution,RecordSink}};\n",
            self.symbols[i]
        );
        let paths = self.paths(i);
        let plan = self.components[i].ir.execution();
        let (n, m) = (plan.input_words, plan.output_words);
        let size = paths
            .iter()
            .map(|&p| self.components[p].ir.execution().frame_words)
            .max()
            .unwrap();
        let repeat = paths.iter().any(|&p| {
            self.components[p]
                .ir
                .tail_call
                .as_ref()
                .is_some_and(|end| end.repeat.is_some())
        });
        let mut params = String::new();
        for &p in paths {
            write!(
                params,
                "const ROW{}: usize,",
                self.path_name(p).to_uppercase()
            )
            .unwrap();
        }
        if self.needs_state(i) {
            unit.libraries.insert("program".into());
            out.push_str("type S = <program::Target as rcs::dsl::build::Program>::State;\n");
        } else {
            params.push_str("S,");
        }
        writeln!(out, "#[allow(unused_variables, unused_mut)]\npub fn visit<{params}R: RecordSink>(state:&mut Execution<'_, S>, records:&mut R, call: impl Fn(&mut Execution<'_, S>, &mut R, usize, &[u64], &mut [u64], Option<(&[usize], &[usize])>), inputs:&[u64;{n}], outputs:&mut [u64;{m}]) {{
            let mut inputs = *inputs;
            let mut frame = [0u64;{size}];").unwrap();
        if repeat {
            out.push_str("loop {\n");
        }

        // Replay each leaf with a fresh local environment. A tasklet ends at
        // a decision. DFS order lets us emit every shared tasklet exactly once.
        let mut open: Vec<(String, bool)> = vec![];
        for &p in paths {
            let c = &self.components[p];
            let mut code = String::new();
            let mut e = Emitter::new(&c.ir, &mut code, &mut unit);
            emit_inputs(&mut e);
            let mut start = 0;
            for (depth, d) in c.decisions.iter().enumerate() {
                emit_sites(&mut e, &c.ir.advice[start..d.after_advice]);
                start = d.after_advice;
                let x = d.condition.expression;
                e.require(x);
                writeln!(e.out, "if ({})[0] == 0 {{", e.reference(x)).unwrap();
                let block = std::mem::take(e.out);
                if let Some((previous, taken)) = open.get_mut(depth) {
                    assert!(
                        *previous == block,
                        "inconsistent constructor prefix in {} at decision {depth}",
                        self.symbols[i]
                    );
                    if *taken != d.taken {
                        assert!(d.taken);
                        out.push_str("} else {\n");
                        *taken = true;
                    }
                } else {
                    assert!(!d.taken);
                    out.push_str(&block);
                    open.push((block, false));
                }
            }
            emit_sites(&mut e, &c.ir.advice[start..]);
            emit_leaf(&mut e, &self.path_name(p).to_uppercase());
            out.push_str(&code);
            while open.last().is_some_and(|(_, taken)| *taken) {
                open.pop();
                out.push_str("}\n");
            }
        }
        assert!(open.is_empty());
        if repeat {
            out.push_str("break;\n}\n");
        }
        out.push_str("}\n");
        unit.source = out;
        unit
    }
}

fn emit_inputs(e: &mut Emitter<'_>) {
    let ir = e.g;
    for (&v, &off) in ir.inputs.iter().zip(&ir.execution().input_offsets) {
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
        save(e, v.expression);
    }
}

fn emit_sites(e: &mut Emitter<'_>, sites: &[Site]) {
    for site in sites.iter().filter(|s| s.decl.stateful) {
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
        }
        for v in &site.results {
            save(e, v.expression);
        }
    }
}

fn save(e: &mut Emitter<'_>, x: AffineUN) {
    let plan = e.g.execution();
    let off = match plan.producers[x.id] {
        Producer::Local => return,
        Producer::Input(off) => off,
        Producer::Stateful(off) => plan.saved_inputs + off,
        _ => unreachable!(),
    };
    writeln!(
        e.out,
        " frame[{off}..{}].copy_from_slice({});",
        off + limbs(x),
        e.reference(x)
    )
    .unwrap();
}

fn emit_leaf(e: &mut Emitter<'_>, path: &str) {
    let ir = e.g;
    let plan = ir.execution();
    let repeat = ir.tail_call.as_ref().and_then(|end| end.repeat.as_ref());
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
    let n = plan.saved_inputs;
    let end = plan.frame_words;
    writeln!(
        e.out,
        " records.record(ROW{path}, &frame[..{n}], &frame[{n}..{end}]);"
    )
    .unwrap();
    if let Some((again, next)) = repeat {
        // Feed the next iteration directly. Each step still records its
        // own WG1 instance. The exit uses the ordinary typed dispatcher.
        e.require(*again);
        for &x in next {
            e.require(x);
        }
        writeln!(e.out, " if ({})[0] != 0 {{", e.reference(*again)).unwrap();
        for (&off, &x) in plan.input_offsets.iter().zip(next) {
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
}
