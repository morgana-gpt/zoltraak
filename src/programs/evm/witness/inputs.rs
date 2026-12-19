//! Conservative witness-input gathering from the original public circuit data.
//! This is not an interpreter or proof authority. Run the actual kernel and
//! validate its local relations and complete resource closure after Ready.
use super::execute::timing;
use crate::programs::evm::{
    circuit::{Gate, NamedCircuit, PortWord},
    control::ExecutionControl,
};
use crate::{Error, ErrorPath, ErrorType, Result};
use crate::{
    description::{Relation, WordSource},
    dsl::{InputKind, Program, WitnessOutput},
};
use std::collections::{BTreeMap, BTreeSet};

pub use super::resources::ResourceKey;

#[derive(Clone, Debug)]
pub struct MatchedRead {
    pub receive_index: usize,
    pub key: ResourceKey,
    pub tuple: Vec<u64>,
}

#[derive(Clone, Debug)]
pub struct MatchedOwnedRead {
    pub receive_index: usize,
    pub flag: u64,
    pub tuple: Vec<u64>,
}

#[derive(Clone, Debug)]
pub struct BlockedReceive {
    pub receive_index: usize,
    pub key: Option<ResourceKey>,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct CanceledResourcePair {
    pub receive_index: usize,
    pub send_index: usize,
}

#[derive(Clone, Debug)]
pub struct CanonicalZeroChoice {
    pub bits: Vec<usize>,
    pub reason: String,
}

#[derive(Debug)]
pub struct GatheredInputs {
    pub inputs: Vec<u64>,
    pub reads: Vec<MatchedRead>,
    pub owned_reads: Vec<MatchedOwnedRead>,
    /// Explicit zeroInputs or unknown bits proved irrelevant to all remaining
    /// obligations by static/checked partial dependency analysis.
    pub canonical_zero_bits: Vec<usize>,
    pub canceled_pairs: Vec<CanceledResourcePair>,
    pub canonical_choices: Vec<CanonicalZeroChoice>,
}

#[derive(Debug)]
pub struct UnresolvedInputs {
    pub raw_input_bits: Vec<usize>,
    pub blocked: Vec<BlockedReceive>,
    pub reasons: Vec<String>,
    pub owned_reads: Vec<MatchedOwnedRead>,
    pub canceled_pairs: Vec<CanceledResourcePair>,
    pub canonical_choices: Vec<CanonicalZeroChoice>,
}

#[derive(Debug)]
pub enum GatherOutcome {
    Ready(GatheredInputs),
    Unresolved(UnresolvedInputs),
}

#[derive(Clone, Copy, Debug)]
pub struct CompiledPureEntry {
    pub component: u32,
    pub arguments: usize,
    pub results: usize,
}

/// A narrow certificate over the SAME fixed Program used by the evaluator.
/// Names only locate entries: arities, static call edges and absence of resource
/// effects come from actual kernel metadata and compiled component ports.
pub struct CompiledPureDirectory<'a> {
    program: &'a Program,
    entries: BTreeMap<&'a str, CompiledPureEntry>,
}
impl<'a> CompiledPureDirectory<'a> {
    pub fn new(program: &'a Program, names: &'a [String], root_ids: &[u32]) -> Result<Self> {
        if names.len() != program.source.components.len() {
            return Err(invalid("compiled pure directory/program length mismatch"));
        }
        let mut unique = BTreeSet::new();
        for name in names {
            if name.is_empty() || !unique.insert(name.as_str()) {
                return Err(invalid("compiled pure directory has empty/duplicate names"));
            }
        }
        let mut verified = BTreeMap::new();
        for &id in root_ids {
            compiled_pure_signature(program, id, &mut BTreeSet::new(), &mut verified)?;
        }
        let mut entries = BTreeMap::new();
        for (component, (arguments, results)) in verified {
            let name = names
                .get(component as usize)
                .ok_or_else(|| invalid("compiled pure ID/name index"))?;
            entries.insert(
                name.as_str(),
                CompiledPureEntry {
                    component,
                    arguments,
                    results,
                },
            );
        }
        Ok(Self { program, entries })
    }

    pub fn entry(&self, name: &str) -> Option<CompiledPureEntry> {
        self.entries.get(name).copied()
    }

    pub fn program(&self) -> &Program {
        self.program
    }
}

/// Immutable analysis of one EXACT borrowed raw circuit and pure directories.
/// Construction never rejects an unused candidate: liveness errors and ordered
/// call-check failures are retained and surface at the original gather stage.
/// No dynamic expression, binding, resource row, cancellation or reply is cached.
pub struct GatherTemplate<'a, 'p> {
    circuit: &'a NamedCircuit,
    pure_callees: Option<&'a BTreeMap<String, NamedCircuit>>,
    compiled: Option<&'a CompiledPureDirectory<'p>>,
    live: Result<Box<[bool]>>,
    call_checks: Box<[std::result::Result<(), String>]>,
}

impl<'a, 'p> GatherTemplate<'a, 'p> {
    /// Prepare once outside opcode attempts/provider retries. Borrowing the
    /// actual immutable objects prevents reuse under a different same-name
    /// circuit, raw directory or Program certificate.
    pub fn new(
        circuit: &'a NamedCircuit,
        pure_callees: &'a BTreeMap<String, NamedCircuit>,
        compiled: &'a CompiledPureDirectory<'p>,
    ) -> Self {
        Self::prepare(circuit, Some(pure_callees), Some(compiled))
    }

    fn prepare(
        circuit: &'a NamedCircuit,
        pure_callees: Option<&'a BTreeMap<String, NamedCircuit>>,
        compiled: Option<&'a CompiledPureDirectory<'p>>,
    ) -> Self {
        let _timing = timing::span("gather_template_construction_nested");
        timing::add("gather_template_builds", 1);
        // input_liveness truncates a gate-sized Vec: boxing releases the spare
        // capacity, so retained liveness space is only the raw input bit count.
        let live = input_liveness(circuit).map(Vec::into_boxed_slice);
        let mut verified = BTreeMap::new();
        let call_checks = circuit
            .calls
            .iter()
            .map(|call| {
                let directory = pure_callees.ok_or_else(|| "pure advice is disabled".to_owned())?;
                let (arguments, results) = pure_signature(
                    &call.callee,
                    directory,
                    compiled,
                    &mut BTreeSet::new(),
                    &mut verified,
                )?;
                if call.arguments.len() != arguments || call.results.len() != results {
                    return Err(format!(
                        "arity {}/{} differs from raw callee {arguments}/{results}",
                        call.arguments.len(),
                        call.results.len()
                    ));
                }
                Ok(())
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            circuit,
            pure_callees,
            compiled,
            live,
            call_checks,
        }
    }

    /// Same contract as the free gather_with_owned, with every dynamic state
    /// freshly initialized. Replies still come only from the certified ID,
    /// and the caller must run/check the actual kernel and resource transition.
    pub fn gather_with_owned(
        &self,
        control: &ExecutionControl,
        lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
        lookup_owned: impl FnMut(u64) -> Result<Option<Vec<u64>>>,
        mut evaluate_pure: impl FnMut(u32, &[u64]) -> Result<Vec<u64>>,
    ) -> Result<GatherOutcome> {
        gather_prepared_impl(self, control, lookup, lookup_owned, |name, arguments| {
            let entry = self
                .compiled
                .and_then(|directory| directory.entry(name))
                .ok_or_else(|| invalid("pure callback has no certified component ID"))?;
            evaluate_pure(entry.component, arguments)
        })
    }
}

fn constant_word(word: &WordSource) -> Option<u64> {
    match word {
        WordSource::Constant(value) => Some(*value),
        WordSource::Affine(bits)
            if bits.len() <= 64 && bits.iter().all(|bit| bit.terms.is_empty()) =>
        {
            Some(bits.iter().enumerate().fold(0, |word, (bit, value)| {
                word | (u64::from(value.constant) << bit)
            }))
        }
        _ => None,
    }
}

fn compiled_pure_signature(
    program: &Program,
    id: u32,
    visiting: &mut BTreeSet<u32>,
    verified: &mut BTreeMap<u32, (usize, usize)>,
) -> Result<(usize, usize)> {
    if let Some(&signature) = verified.get(&id) {
        return Ok(signature);
    }
    if !visiting.insert(id) {
        return Err(invalid(format!("compiled pure call cycle at {id}")));
    }
    let component = program
        .source
        .components
        .get(id as usize)
        .ok_or_else(|| invalid("compiled pure target outside actual Program"))?;
    let signature = if matches!(component.relation, Relation::Mul256) {
        // This is the full distinguished integer product, not an arbitrary
        // native relation or an opaque external callback bearing its name.
        if *component != crate::programs::mul256::callable(id as usize) {
            return Err(invalid("compiled pure native product is not canonical"));
        }
        (8, 8)
    } else {
        if !matches!(
            component.relation,
            Relation::R1cs { .. } | Relation::MixedR1cs { .. } | Relation::FieldR1cs { .. }
        ) {
            return Err(invalid("compiled pure native relation is unsupported"));
        }
        // In particular, an external component with no generated kernel is
        // rejected. Keccak and resource workers are not integer advice leaves.
        let kernel = program.kernel(id)?;
        let signature = (kernel.input_words(), kernel.output_words());
        let own_width = signature
            .0
            .checked_add(signature.1)
            .and_then(|n| n.checked_add(2))
            .ok_or_else(|| invalid("compiled pure receipt width overflow"))?;
        if component.right.len() != 1
            || component.right[0].len() != own_width
            || constant_word(&component.right[0][0]) != Some(0)
            || constant_word(&component.right[0][1]) != Some(u64::from(id))
        {
            return Err(invalid(format!(
                "compiled pure {id} lacks one exact own call receipt"
            )));
        }
        let graph = kernel.witness_graph();
        let mut actual_calls = BTreeMap::<(u32, usize), usize>::new();
        for step in &graph.steps {
            match step.output {
                WitnessOutput::Call {
                    target,
                    arguments,
                    reply,
                } => {
                    let target = target
                        .and_then(|target| u32::try_from(target).ok())
                        .ok_or_else(|| invalid("compiled pure dynamic/oversized call target"))?;
                    let reply = graph
                        .inputs
                        .get(reply.0)
                        .filter(|input| {
                            input.id == reply && input.kind == InputKind::Reply { step: step.id }
                        })
                        .ok_or_else(|| invalid("compiled pure call reply metadata mismatch"))?;
                    let callee = compiled_pure_signature(program, target, visiting, verified)?;
                    if callee != (arguments, reply.words) {
                        return Err(invalid("compiled pure nested call arity mismatch"));
                    }
                    let width = arguments
                        .checked_add(reply.words)
                        .and_then(|n| n.checked_add(2))
                        .ok_or_else(|| invalid("compiled pure call width overflow"))?;
                    *actual_calls.entry((target, width)).or_default() += 1;
                }
                WitnessOutput::Advice {
                    site,
                    context_words,
                    reply,
                } => {
                    let reply = graph
                        .inputs
                        .get(reply.0)
                        .filter(|input| {
                            input.id == reply && input.kind == InputKind::Reply { step: step.id }
                        })
                        .ok_or_else(|| invalid("compiled pure advice reply metadata mismatch"))?;
                    let expected = match site {
                        "evm_divrem64" => Some((2, 2)),
                        "evm_divrem256" => Some((8, 8)),
                        "evm_divrem256_bucket_1"
                        | "evm_divrem256_bucket_2"
                        | "evm_divrem256_bucket_3"
                        | "evm_divrem256_bucket_4" => Some((8, 5)),
                        "evm_addmod64" => Some((3, 2)),
                        "evm_addmod256" => Some((12, 8)),
                        "evm_mulmod64" => Some((3, 3)),
                        "evm_mulmod256" => Some((12, 12)),
                        _ => None,
                    };
                    if expected != Some((context_words, reply.words)) {
                        return Err(invalid(format!(
                            "compiled pure unapproved integer advice {site}"
                        )));
                    }
                }
                _ => (),
            }
        }
        let mut port_calls = BTreeMap::<(u32, usize), usize>::new();
        for tuple in &component.left {
            let target = tuple
                .get(1)
                .and_then(constant_word)
                .and_then(|target| u32::try_from(target).ok());
            if tuple.first().and_then(constant_word) != Some(0) || target.is_none() {
                return Err(invalid(
                    "compiled pure component has resource/nonstatic ports",
                ));
            }
            *port_calls
                .entry((target.unwrap(), tuple.len()))
                .or_default() += 1;
        }
        if port_calls != actual_calls {
            return Err(invalid(
                "compiled pure ports differ from actual static call graph",
            ));
        }
        signature
    };
    visiting.remove(&id);
    verified.insert(id, signature);
    Ok(signature)
}

fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason.into())
}

/// Terms below input_bits are unknown raw bits; larger terms are opaque AND
/// outputs. Opaque terms can cancel under XOR, but are NEVER solved/bound.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Expr {
    constant: bool,
    terms: BTreeSet<usize>,
}
impl Expr {
    fn constant(value: bool) -> Self {
        Self {
            constant: value,
            terms: BTreeSet::new(),
        }
    }
    fn atom(index: usize) -> Self {
        Self {
            constant: false,
            terms: BTreeSet::from([index]),
        }
    }
    fn known(&self) -> Option<bool> {
        self.terms.is_empty().then_some(self.constant)
    }
    fn xor(&self, other: &Self) -> Self {
        Self {
            constant: self.constant ^ other.constant,
            terms: self
                .terms
                .symmetric_difference(&other.terms)
                .copied()
                .collect(),
        }
    }
    fn and(&self, other: &Self, gate: usize) -> Self {
        match (self.known(), other.known()) {
            (Some(false), _) | (_, Some(false)) => Self::constant(false),
            (Some(true), _) => other.clone(),
            (_, Some(true)) => self.clone(),
            _ if self == other => self.clone(),
            _ if self.xor(other).known() == Some(true) => Self::constant(false),
            _ => Self::atom(gate),
        }
    }
}

fn output_wire(circuit: &NamedCircuit, word: usize, bit: usize) -> Result<usize> {
    let at = word
        .checked_mul(64)
        .and_then(|at| at.checked_add(bit))
        .ok_or_else(|| invalid("port output index overflow"))?;
    circuit
        .circuit
        .outputs
        .get(at)
        .copied()
        .ok_or_else(|| invalid("port output index"))
}

fn mark_port(circuit: &NamedCircuit, port: &PortWord, live: &mut [bool]) -> Result<()> {
    match port {
        PortWord::Constant { .. } => (),
        PortWord::Input { word } => {
            let first = word
                .checked_mul(64)
                .ok_or_else(|| invalid("port input overflow"))?;
            let bits = live
                .get_mut(
                    first
                        ..first
                            .checked_add(64)
                            .ok_or_else(|| invalid("port input overflow"))?,
                )
                .ok_or_else(|| invalid("port input index"))?;
            if first + 64 > circuit.circuit.input_bits {
                return Err(invalid("port input outside raw inputs"));
            }
            bits.fill(true);
        }
        PortWord::Output { word } => {
            for bit in 0..64 {
                let wire = output_wire(circuit, *word, bit)?;
                *live
                    .get_mut(wire)
                    .ok_or_else(|| invalid("output wire index"))? = true;
            }
        }
        PortWord::Select { selector, yes, no } => {
            // The compiler checks the ENTIRE selector word is Boolean.
            mark_port(circuit, &PortWord::Output { word: *selector }, live)?;
            mark_port(circuit, yes, live)?;
            mark_port(circuit, no, live)?;
        }
    }
    Ok(())
}

fn input_liveness(circuit: &NamedCircuit) -> Result<Vec<bool>> {
    let _timing = timing::span("gather_static_liveness_nested");
    timing::add("static_liveness_gate_slots", circuit.circuit.gates.len());
    let net = &circuit.circuit;
    if net.input_bits == 0 || net.input_bits % 64 != 0 || net.outputs.len() % 64 != 0 {
        return Err(invalid("raw input/output word shape"));
    }
    let total = net
        .input_bits
        .checked_add(net.gates.len())
        .ok_or_else(|| invalid("wire count overflow"))?;
    let mut live = vec![false; total];
    let pure = circuit.sends.is_empty() && circuit.receives.is_empty();
    let returns = circuit
        .returns
        .unwrap_or(if pure { net.outputs.len() / 64 } else { 0 });
    let returned_bits = returns
        .checked_mul(64)
        .ok_or_else(|| invalid("return count overflow"))?;
    if returned_bits > net.outputs.len() {
        return Err(invalid("return prefix outside outputs"));
    }
    for &wire in &net.outputs[..returned_bits] {
        *live
            .get_mut(wire)
            .ok_or_else(|| invalid("return wire index"))? = true;
    }
    for &at in &circuit.zero_outputs {
        let wire = *net
            .outputs
            .get(at)
            .ok_or_else(|| invalid("zeroOutputs index"))?;
        *live
            .get_mut(wire)
            .ok_or_else(|| invalid("zeroOutputs wire index"))? = true;
    }
    for &bit in &circuit.zero_inputs {
        if bit >= net.input_bits {
            return Err(invalid("zeroInputs index"));
        }
        live[bit] = true;
    }
    for port in circuit
        .sends
        .iter()
        .chain(&circuit.receives)
        .flatten()
        .chain(
            circuit
                .calls
                .iter()
                .flat_map(|call| call.arguments.iter().chain(&call.results)),
        )
    {
        mark_port(circuit, port, &mut live)?;
    }
    for (index, gate) in net.gates.iter().enumerate().rev() {
        if let Gate::Xor { left, right } | Gate::And { left, right } = gate {
            if *left >= net.input_bits + index || *right >= net.input_bits + index {
                return Err(invalid("forward netlist gate reference"));
            }
            if live[net.input_bits + index] {
                live[*left] = true;
                live[*right] = true;
            }
        }
    }
    live.truncate(net.input_bits);
    Ok(live)
}

/// One round's immutable raw-input snapshot. Expressions are computed only on
/// demand, and nothing is retained when propagation starts the next round.
/// Static graph/port checks still run through input_liveness before this cache.
struct RoundExpressions<'a> {
    circuit: &'a NamedCircuit,
    known: Vec<Option<bool>>,
    cache: Vec<Option<Expr>>,
    pending: Vec<usize>,
    computed_gates: usize,
    lazy_fills: usize,
}
impl RoundExpressions<'_> {
    fn len(&self) -> usize {
        self.cache.len()
    }

    fn get(&mut self, at: usize) -> Result<Option<&Expr>> {
        if at >= self.cache.len() {
            return Ok(None);
        }
        if self.cache[at].is_none() {
            // A fill is one iterative dependency walk, not a gather round.
            // Count only gates actually computed, never nominal cache slots.
            let _timing = timing::span("gather_dynamic_evaluate_nested");
            self.lazy_fills += 1;
            self.pending.push(at);
            while let Some(&wire) = self.pending.last() {
                if self.cache[wire].is_some() {
                    self.pending.pop();
                    continue;
                }
                let value = if wire < self.known.len() {
                    self.known[wire].map_or_else(|| Expr::atom(wire), Expr::constant)
                } else {
                    let gate = &self.circuit.circuit.gates[wire - self.known.len()];
                    let value = match gate {
                        Gate::Constant { value } => Expr::constant(*value),
                        Gate::Xor { left, right } | Gate::And { left, right } => {
                            if *left >= wire || *right >= wire {
                                return Err(invalid("forward netlist reference"));
                            }
                            if self.cache[*left].is_none() {
                                self.pending.push(*left);
                                continue;
                            }
                            if self.cache[*right].is_none() {
                                self.pending.push(*right);
                                continue;
                            }
                            let left = self.cache[*left].as_ref()
                                .ok_or_else(|| invalid("missing evaluated left dependency"))?;
                            let right = self.cache[*right].as_ref()
                                .ok_or_else(|| invalid("missing evaluated right dependency"))?;
                            if matches!(gate, Gate::Xor { .. }) {
                                left.xor(right)
                            } else {
                                // Keep the original global opaque-AND wire ID.
                                left.and(right, wire)
                            }
                        }
                    };
                    self.computed_gates += 1;
                    value
                };
                self.cache[wire] = Some(value);
                self.pending.pop();
            }
        }
        Ok(self.cache[at].as_ref())
    }
}
impl Drop for RoundExpressions<'_> {
    fn drop(&mut self) {
        // Aggregate counters once per round, without a timing-map update on
        // every requested wire. Fill spans may nest inside partial liveness.
        timing::add("dynamic_evaluate_gate_slots", self.computed_gates);
        timing::add("dynamic_evaluate_lazy_fills", self.lazy_fills);
    }
}

fn evaluate<'a>(circuit: &'a NamedCircuit, known: &[Option<bool>]) -> Result<RoundExpressions<'a>> {
    let _timing = timing::span("gather_dynamic_evaluate_setup_nested");
    let total = known.len().checked_add(circuit.circuit.gates.len())
        .ok_or_else(|| invalid("wire count overflow"))?;
    Ok(RoundExpressions {
        circuit,
        known: known.to_vec(),
        cache: vec![None; total],
        pending: vec![],
        computed_gates: 0,
        lazy_fills: 0,
    })
}

fn port_bit(
    circuit: &NamedCircuit,
    wires: &mut RoundExpressions<'_>,
    port: &PortWord,
    bit: usize,
) -> Result<Option<Expr>> {
    Ok(match port {
        PortWord::Constant { word } => Some(Expr::constant(word >> bit & 1 != 0)),
        PortWord::Input { word } => wires.get(64 * word + bit)?.cloned(),
        PortWord::Output { word } => wires.get(output_wire(circuit, *word, bit)?)?.cloned(),
        PortWord::Select { selector, yes, no } => {
            let flag = wires
                .get(output_wire(circuit, *selector, 0)?)?
                .and_then(Expr::known);
            match flag {
                Some(true) => port_bit(circuit, wires, yes, bit)?,
                Some(false) => port_bit(circuit, wires, no, bit)?,
                None => {
                    let yes = port_bit(circuit, wires, yes, bit)?;
                    let no = port_bit(circuit, wires, no, bit)?;
                    if yes == no { yes } else { None }
                }
            }
        }
    })
}

fn known_word(
    circuit: &NamedCircuit,
    wires: &mut RoundExpressions<'_>,
    port: &PortWord,
) -> Result<Option<u64>> {
    let mut word = 0;
    for bit in 0..64 {
        let Some(value) = port_bit(circuit, wires, port, bit)?.and_then(|value| value.known())
        else {
            return Ok(None);
        };
        word |= u64::from(value) << bit;
    }
    Ok(Some(word))
}

/// Equality is a proof in the current partial expressions, not an equality of
/// missing values. Equal raw structures are also exact, even for an unknown
/// Select. Its whole-word Boolean check is retained separately below.
fn same_port_word(
    circuit: &NamedCircuit,
    wires: &mut RoundExpressions<'_>,
    left: &PortWord,
    right: &PortWord,
) -> Result<bool> {
    if left == right {
        return Ok(true);
    }
    for bit in 0..64 {
        match (
            port_bit(circuit, wires, left, bit)?,
            port_bit(circuit, wires, right, bit)?,
        ) {
            (Some(left), Some(right)) if left == right => (),
            _ => return Ok(false),
        }
    }
    Ok(true)
}

fn cancel_resource_pairs(
    circuit: &NamedCircuit,
    wires: &mut RoundExpressions<'_>,
    pairs: &mut BTreeMap<usize, usize>,
    used_sends: &mut [bool],
) -> Result<()> {
    for (receive_index, receive) in circuit.receives.iter().enumerate() {
        if pairs.contains_key(&receive_index)
            || !matches!(receive.len(), 9 | 15)
            || known_word(circuit, wires, &receive[0])? != Some(1)
        {
            continue;
        }
        for (send_index, send) in circuit.sends.iter().enumerate() {
            if used_sends[send_index]
                || receive.len() != send.len()
                || known_word(circuit, wires, &send[0])? != Some(1)
            {
                continue;
            }
            let mut equal = true;
            for (left, right) in receive.iter().zip(send) {
                if !same_port_word(circuit, wires, left, right)? {
                    equal = false;
                    break;
                }
            }
            if equal {
                // Proven equal for every remaining unknown raw assignment.
                // Keep the pair locked as known bindings monotonically grow.
                pairs.insert(receive_index, send_index);
                used_sends[send_index] = true;
                break;
            }
        }
    }
    Ok(())
}

fn mark_expression(expression: &Expr, needed: &mut [bool]) -> Result<()> {
    for &term in &expression.terms {
        *needed
            .get_mut(term)
            .ok_or_else(|| invalid("partial dependency term index"))? = true;
    }
    Ok(())
}

fn mark_partial_value(
    circuit: &NamedCircuit,
    wires: &mut RoundExpressions<'_>,
    port: &PortWord,
    bit: usize,
    needed: &mut [bool],
) -> Result<()> {
    if let Some(expression) = port_bit(circuit, wires, port, bit)? {
        return mark_expression(&expression, needed);
    }
    // An unresolved Select is NOT a missing dependency: both possible values
    // remain live. ALL selector-word constraints are rooted independently.
    let PortWord::Select { yes, no, .. } = port else {
        return Err(invalid("unresolved non-Select port dependency"));
    };
    mark_partial_value(circuit, wires, yes, bit, needed)?;
    mark_partial_value(circuit, wires, no, bit, needed)
}

fn mark_selector_checks(
    circuit: &NamedCircuit,
    wires: &mut RoundExpressions<'_>,
    port: &PortWord,
    needed: &mut [bool],
) -> Result<()> {
    if let PortWord::Select { selector, yes, no } = port {
        for bit in 0..64 {
            let wire = output_wire(circuit, *selector, bit)?;
            let expression = wires
                .get(wire)?
                .ok_or_else(|| invalid("selector dependency wire"))?;
            mark_expression(expression, needed)?;
        }
        // The compiler asserts these checks even in an unselected branch or
        // an exactly canceled tuple. Do not condition their traversal.
        mark_selector_checks(circuit, wires, yes, needed)?;
        mark_selector_checks(circuit, wires, no, needed)?;
    }
    Ok(())
}

/// Exact simplification may remove dependencies, but opaque ANDs are expanded
/// conservatively through BOTH operands. No nonlinear equation is inverted.
/// A false output bit here means independence under ALL remaining raw inputs,
/// holding every already-known binding fixed.
fn partial_input_liveness(
    circuit: &NamedCircuit,
    wires: &mut RoundExpressions<'_>,
    pairs: &BTreeMap<usize, usize>,
    used_sends: &[bool],
) -> Result<Vec<bool>> {
    let _timing = timing::span("gather_dynamic_liveness_nested");
    timing::add("dynamic_liveness_gate_slots", circuit.circuit.gates.len());
    let net = &circuit.circuit;
    let mut needed = vec![false; wires.len()];
    let pure = circuit.sends.is_empty() && circuit.receives.is_empty();
    let returned_bits = circuit
        .returns
        .unwrap_or(if pure { net.outputs.len() / 64 } else { 0 })
        .checked_mul(64)
        .ok_or_else(|| invalid("partial return count overflow"))?;
    let returns = net
        .outputs
        .get(..returned_bits)
        .ok_or_else(|| invalid("partial return prefix"))?;
    for &wire in returns
        .iter()
        .chain(circuit.zero_outputs.iter().map(|&at| &net.outputs[at]))
    {
        mark_expression(
            wires
                .get(wire)?
                .ok_or_else(|| invalid("partial output dependency wire"))?,
            &mut needed,
        )?;
    }
    for &bit in &circuit.zero_inputs {
        needed[bit] = true;
    }
    let noncanceled_ports = circuit
        .receives
        .iter()
        .enumerate()
        .filter(|(index, _)| !pairs.contains_key(index))
        .map(|(_, tuple)| tuple)
        .chain(
            circuit
                .sends
                .iter()
                .enumerate()
                .filter(|(index, _)| !used_sends[*index])
                .map(|(_, tuple)| tuple),
        );
    for port in noncanceled_ports.flatten().chain(
        circuit
            .calls
            .iter()
            .flat_map(|call| call.arguments.iter().chain(&call.results)),
    ) {
        for bit in 0..64 {
            mark_partial_value(circuit, wires, port, bit, &mut needed)?;
        }
    }
    for port in circuit
        .receives
        .iter()
        .chain(&circuit.sends)
        .flatten()
        .chain(
            circuit
                .calls
                .iter()
                .flat_map(|call| call.arguments.iter().chain(&call.results)),
        )
    {
        mark_selector_checks(circuit, wires, port, &mut needed)?;
    }
    for (index, gate) in net.gates.iter().enumerate().rev() {
        let at = net.input_bits + index;
        if !needed[at] {
            continue;
        }
        // Only unsimplified ANDs introduce opaque dependency atoms.
        let Gate::And { left, right } = gate else {
            return Err(invalid("non-AND opaque dependency atom"));
        };
        if *left >= at || *right >= at {
            return Err(invalid("forward partial dependency"));
        }
        mark_expression(
            wires.get(*left)?.ok_or_else(|| invalid("partial left dependency wire"))?,
            &mut needed,
        )?;
        mark_expression(
            wires.get(*right)?.ok_or_else(|| invalid("partial right dependency wire"))?,
            &mut needed,
        )?;
    }
    needed.truncate(net.input_bits);
    Ok(needed)
}

fn pair_report(pairs: &BTreeMap<usize, usize>) -> Vec<CanceledResourcePair> {
    pairs
        .iter()
        .map(|(&receive_index, &send_index)| CanceledResourcePair {
            receive_index,
            send_index,
        })
        .collect()
}

fn choice_report(
    explicit: &[usize],
    static_dead: &[usize],
    partial_dead: &[usize],
) -> Vec<CanonicalZeroChoice> {
    [
        (explicit, "explicit zeroInputs constraint"),
        (static_dead, "statically dead under the full compiler dependency roots"),
        (partial_dead, "checked partial independence after exact resource cancellation; all returns/calls/zero constraints/whole-word Select checks retained"),
    ]
    .into_iter()
    .filter(|(bits, _)| !bits.is_empty())
    .map(|(bits, reason)| {
        let mut bits = bits.to_vec();
        bits.sort_unstable();
        bits.dedup();
        CanonicalZeroChoice { bits, reason: reason.into() }
    })
    .collect()
}

fn bind_tuple(
    circuit: &NamedCircuit,
    wires: &mut RoundExpressions<'_>,
    port: &[PortWord],
    values: &[u64],
    equations: &mut Vec<Expr>,
) -> Result<bool> {
    if port.len() != values.len() {
        return Err(invalid("received tuple width mismatch"));
    }
    let mut complete = true;
    for (word, &value) in port.iter().zip(values) {
        for bit in 0..64 {
            match port_bit(circuit, wires, word, bit)? {
                Some(mut expression)
                    if expression
                        .terms
                        .iter()
                        .all(|&term| term < circuit.circuit.input_bits) =>
                {
                    expression.constant ^= value >> bit & 1 != 0;
                    equations.push(expression);
                }
                _ => complete = false,
            }
        }
    }
    Ok(complete)
}

/// Exact GF(2) elimination of received affine equations, never opaque ANDs or
/// zeroOutputs predicates. Only uniquely determined raw bits are assigned.
fn propagate(equations: Vec<Expr>, known: &mut [Option<bool>]) -> Result<bool> {
    let _timing = timing::span("gather_dynamic_propagate_nested");
    timing::add("propagation_equations", equations.len());
    let mut basis = BTreeMap::<usize, Expr>::new();
    for mut row in equations {
        for &bit in &row.terms.clone() {
            if let Some(value) = known[bit] {
                row.terms.remove(&bit);
                row.constant ^= value;
            }
        }
        while let Some(&pivot) = row.terms.first() {
            if let Some(previous) = basis.get(&pivot) {
                row = row.xor(previous);
            } else {
                basis.insert(pivot, row.clone());
                break;
            }
        }
        if row.terms.is_empty() && row.constant {
            return Err(invalid("received affine binding contradiction"));
        }
    }
    // Control/resource aliases normally yield independent singleton rows.
    // Their distinct pivots cannot occur in another singleton, so the reverse
    // pair scan has no effect. Keep exact back-substitution for coupled rows.
    if basis.values().any(|row| row.terms.len() != 1) {
        let pivots: Vec<_> = basis.keys().copied().collect();
        for &pivot in pivots.iter().rev() {
            let row = basis[&pivot].clone();
            for &earlier in pivots.iter().take_while(|&&at| at < pivot) {
                if basis[&earlier].terms.contains(&pivot) {
                    let reduced = basis[&earlier].xor(&row);
                    basis.insert(earlier, reduced);
                }
            }
        }
    }
    let mut changed = false;
    for row in basis.values() {
        if row.terms.len() == 1 {
            let bit = *row.terms.first().unwrap();
            match known[bit] {
                Some(value) if value != row.constant => {
                    return Err(invalid("raw input binding contradiction"));
                }
                None => {
                    known[bit] = Some(row.constant);
                    changed = true;
                }
                _ => (),
            }
        }
    }
    Ok(changed)
}

fn resource_key(
    circuit: &NamedCircuit,
    wires: &mut RoundExpressions<'_>,
    port: &[PortWord],
) -> Result<Option<ResourceKey>> {
    if !matches!(port.len(), 9 | 15) {
        return Ok(None);
    }
    let prefix = if port.len() == 9 { 4 } else { 10 };
    let mut values = Vec::with_capacity(prefix);
    for word in &port[..prefix] {
        let Some(value) = known_word(circuit, wires, word)? else {
            return Ok(None);
        };
        values.push(value);
    }
    if values[0] != 1 {
        return Ok(None);
    }
    Ok(Some(if port.len() == 9 {
        ResourceKey::Memory {
            namespace: values[1],
            owner: values[2],
            index: values[3],
        }
    } else {
        ResourceKey::Kv {
            kind: values[1],
            owner: values[2..5].try_into().unwrap(),
            scope: values[5],
            key: values[6..10].try_into().unwrap(),
        }
    }))
}

fn tuple_key(tuple: &[u64]) -> Option<ResourceKey> {
    if tuple.first() != Some(&1) {
        return None;
    }
    match tuple.len() {
        9 => Some(ResourceKey::Memory {
            namespace: tuple[1],
            owner: tuple[2],
            index: tuple[3],
        }),
        15 => Some(ResourceKey::Kv {
            kind: tuple[1],
            owner: tuple[2..5].try_into().ok()?,
            scope: tuple[5],
            key: tuple[6..10].try_into().ok()?,
        }),
        _ => None,
    }
}

/// Verify the entire raw call closure before treating any reply as pure
/// advice. In particular, a missing Rust/native descriptor is NOT purity.
fn pure_signature(
    name: &str,
    directory: &BTreeMap<String, NamedCircuit>,
    compiled: Option<&CompiledPureDirectory<'_>>,
    visiting: &mut BTreeSet<String>,
    verified: &mut BTreeMap<String, (usize, usize)>,
) -> std::result::Result<(usize, usize), String> {
    let checked = compiled
        .map(|compiled| {
            compiled
                .entry(name)
                .ok_or_else(|| format!("callee {name} has no certified compiled entry"))
        })
        .transpose()?;
    if let Some(&signature) = verified.get(name) {
        return Ok(signature);
    }
    if !directory.contains_key(name) {
        let Some(checked) = checked else {
            return Err(format!("no raw pure-callee descriptor for {name}"));
        };
        let signature = (checked.arguments, checked.results);
        verified.insert(name.to_owned(), signature);
        return Ok(signature);
    }
    if !visiting.insert(name.to_owned()) {
        return Err(format!("pure call closure has a cycle at {name}"));
    }
    let result = (|| {
        let callee = directory
            .get(name)
            .ok_or_else(|| format!("no raw pure-callee descriptor for {name}"))?;
        if callee.name != name {
            return Err(format!("pure-callee directory name mismatch for {name}"));
        }
        if !callee.sends.is_empty() || !callee.receives.is_empty() {
            return Err(format!("callee {name} has resource ports"));
        }
        let net = &callee.circuit;
        if net.input_bits == 0 || net.input_bits % 64 != 0 || net.outputs.len() % 64 != 0 {
            return Err(format!("callee {name} has invalid raw word shape"));
        }
        let inputs = net.input_bits / 64;
        let results = callee.returns.unwrap_or(net.outputs.len() / 64);
        if results > net.outputs.len() / 64 {
            return Err(format!("callee {name} has an invalid return prefix"));
        }
        if checked.is_some_and(|checked| (checked.arguments, checked.results) != (inputs, results))
        {
            return Err(format!("raw/compiled pure signature mismatch for {name}"));
        }
        for (index, call) in callee.calls.iter().enumerate() {
            let (arguments, outputs) =
                pure_signature(&call.callee, directory, compiled, visiting, verified)?;
            if call.arguments.len() != arguments || call.results.len() != outputs {
                return Err(format!(
                    "callee {name} nested call {index} ({}) arity {}/{} differs from {arguments}/{outputs}",
                    call.callee,
                    call.arguments.len(),
                    call.results.len()
                ));
            }
        }
        Ok((inputs, results))
    })();
    visiting.remove(name);
    if let Ok(signature) = &result {
        verified.insert(name.to_owned(), *signature);
    }
    result
}

/// Callback is read-only and returns an exact existing unpacked RAM9/KV15
/// tuple, including its current timestamp and value. None remains unresolved;
/// no initial-zero, inactive-port or missing-history authority is synthesized.
/// The initial target is calls-empty optimistic opcode families. Other calls
/// or live nonlinear advice produce Unresolved rather than a fabricated value.
/// Exact one-to-one held resource pairs are reported and need no lookup. A
/// canonical raw zero choice never manufactures a resource row; all remaining
/// dependencies and whole-word Select checks must first be proved unaffected.
pub fn gather(
    circuit: &NamedCircuit,
    control: &ExecutionControl,
    lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<GatherOutcome> {
    gather_impl(
        circuit,
        control,
        lookup,
        |_| Ok(None),
        None,
        None,
        |_, _| Err(invalid("pure advice is disabled in gather")),
    )
}

/// Forward-only pure-call advice. Every argument must already be known, and
/// the supplied original raw directory must prove that the entire callee
/// closure has no resource ports. Missing descriptors, cycles and incompatible
/// arities are explicit Unresolved outcomes. Replies bind only exact affine
/// result aliases; no nonlinear predicate or unknown argument is solved.
///
/// The evaluator must resolve this SAME descriptor to the fixed compiled
/// program, execute actual Program::run, validate its local frames, and return
/// its exact returned prefix. Those frames are advice-only: do not append them
/// as visits. The subsequent actual caller Program::run emits/checks its own
/// nested frames. The caller still owns all local and resource-closure checks.
pub fn gather_with_calls(
    circuit: &NamedCircuit,
    control: &ExecutionControl,
    lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
    pure_callees: &BTreeMap<String, NamedCircuit>,
    mut evaluate_pure: impl FnMut(&NamedCircuit, &[u64]) -> Result<Vec<u64>>,
) -> Result<GatherOutcome> {
    gather_impl(
        circuit,
        control,
        lookup,
        |_| Ok(None),
        Some(pure_callees),
        None,
        |name, arguments| {
            let callee = pure_callees
                .get(name)
                .ok_or_else(|| invalid("verified raw pure-callee descriptor missing"))?;
            evaluate_pure(callee, arguments)
        },
    )
}

/// Checked Rust integer advice in addition to the original raw pure directory.
/// Every invoked name/ID/arity and static transitive call must be certified by
/// this exact Program directory; a failing raw purity check is never overridden.
/// The callback MUST run compiled.program().run with the supplied certified ID,
/// validate the local frames, and discard advice-only visits. Actual caller
/// execution still records/checks all nested calls and native Mul256 frames.
pub fn gather_with_program_calls(
    circuit: &NamedCircuit,
    control: &ExecutionControl,
    lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
    pure_callees: &BTreeMap<String, NamedCircuit>,
    compiled: &CompiledPureDirectory<'_>,
    mut evaluate_pure: impl FnMut(u32, &[u64]) -> Result<Vec<u64>>,
) -> Result<GatherOutcome> {
    gather_impl(
        circuit,
        control,
        lookup,
        |_| Ok(None),
        Some(pure_callees),
        Some(compiled),
        |name, arguments| {
            let entry = compiled
                .entry(name)
                .ok_or_else(|| invalid("pure callback has no certified component ID"))?;
            evaluate_pure(entry.component, arguments)
        },
    )
}

/// As gather_with_program_calls, with a read-only lookup of the ACTUAL owned
/// journal head21=[21,run,frontier,top] or runless allocator27=[27,nextOwner].
/// These are the only two admitted owned schemas, once each per candidate.
/// None stays unresolved; no synthetic counter or initial history is supplied.
/// The caller must audit every matched tuple against actual kernel receives
/// and apply the real owned packet transition only after local validation.
pub fn gather_with_owned(
    circuit: &NamedCircuit,
    control: &ExecutionControl,
    lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
    lookup_owned: impl FnMut(u64) -> Result<Option<Vec<u64>>>,
    pure_callees: &BTreeMap<String, NamedCircuit>,
    compiled: &CompiledPureDirectory<'_>,
    mut evaluate_pure: impl FnMut(u32, &[u64]) -> Result<Vec<u64>>,
) -> Result<GatherOutcome> {
    gather_impl(
        circuit,
        control,
        lookup,
        lookup_owned,
        Some(pure_callees),
        Some(compiled),
        |name, arguments| {
            let entry = compiled
                .entry(name)
                .ok_or_else(|| invalid("pure callback has no certified component ID"))?;
            evaluate_pure(entry.component, arguments)
        },
    )
}

fn gather_impl(
    circuit: &NamedCircuit,
    control: &ExecutionControl,
    lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
    lookup_owned: impl FnMut(u64) -> Result<Option<Vec<u64>>>,
    pure_callees: Option<&BTreeMap<String, NamedCircuit>>,
    compiled: Option<&CompiledPureDirectory<'_>>,
    evaluate_pure: impl FnMut(&str, &[u64]) -> Result<Vec<u64>>,
) -> Result<GatherOutcome> {
    let template = GatherTemplate::prepare(circuit, pure_callees, compiled);
    gather_prepared_impl(&template, control, lookup, lookup_owned, evaluate_pure)
}

fn gather_prepared_impl(
    template: &GatherTemplate<'_, '_>,
    control: &ExecutionControl,
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
    mut lookup_owned: impl FnMut(u64) -> Result<Option<Vec<u64>>>,
    mut evaluate_pure: impl FnMut(&str, &[u64]) -> Result<Vec<u64>>,
) -> Result<GatherOutcome> {
    let _timing = timing::span("gather_dynamic_inclusive_nested");
    timing::add("gather_calls", 1);
    control.to_tuple()?;
    let circuit = template.circuit;
    let pure_callees = template.pure_callees;
    let live = template
        .live
        .as_ref()
        .map_err(|error| error.clone())?
        .as_ref();
    let mut known = vec![None; live.len()];
    for &bit in &circuit.zero_inputs {
        known[bit] = Some(false);
    }
    if (!circuit.calls.is_empty() && pure_callees.is_none())
        || circuit.name.contains("pessimistic")
        || control.dispatch > 255
    {
        return Ok(GatherOutcome::Unresolved(UnresolvedInputs {
            raw_input_bits: (0..known.len())
                .filter(|&bit| live[bit] && known[bit].is_none())
                .collect(),
            blocked: vec![],
            reasons: vec![
                "requires an explicit pure-call/advice or pessimistic-handler provider".into(),
            ],
            owned_reads: vec![],
            canceled_pairs: vec![],
            canonical_choices: choice_report(&circuit.zero_inputs, &[], &[]),
        }));
    }
    let raw_control = [
        2,
        control.dispatch,
        control.run,
        control.clock,
        control.frame,
        control.code,
        control.pc,
        u64::from(control.gas),
        u64::from(control.height),
        control.code_size,
        u64::from(control.memory_words),
    ];
    let mut matched = BTreeMap::<usize, MatchedRead>::new();
    let mut matched_owned = BTreeMap::<usize, MatchedOwnedRead>::new();
    let mut cache = BTreeMap::<ResourceKey, Vec<u64>>::new();
    let mut owned_cache = BTreeMap::<u64, Vec<u64>>::new();
    let mut pairs = BTreeMap::<usize, usize>::new();
    let mut used_sends = vec![false; circuit.sends.len()];
    let mut static_choices = Vec::new();
    let mut partial_choices = Vec::new();
    let mut pure_cache = BTreeMap::<(String, Vec<u64>), Vec<u64>>::new();
    let call_checks = &template.call_checks;
    loop {
        timing::add("gather_rounds", 1);
        let mut wires = evaluate(circuit, &known)?;
        cancel_resource_pairs(circuit, &mut wires, &mut pairs, &mut used_sends)?;
        matched.retain(|receive, _| !pairs.contains_key(receive));
        let mut equations = Vec::new();
        let mut blocked = Vec::new();
        let mut call_reasons = Vec::new();
        let mut controls = 0;
        let mut owned_receives = BTreeSet::new();
        for (index, port) in circuit.receives.iter().enumerate() {
            if pairs.contains_key(&index) {
                continue;
            }
            if port.len() == 11 && known_word(circuit, &mut wires, &port[0])? == Some(2) {
                controls += 1;
                if !bind_tuple(circuit, &mut wires, port, &raw_control, &mut equations)? {
                    blocked.push(BlockedReceive {
                        receive_index: index,
                        key: None,
                        reason: "control contains an unresolved selector or nonlinear binding"
                            .into(),
                    });
                }
                continue;
            }
            let owned_flag = if matches!(port.len(), 2 | 4) {
                known_word(circuit, &mut wires, &port[0])?
            } else {
                None
            };
            if matches!(owned_flag, Some(21 | 27)) {
                let flag = owned_flag.unwrap();
                let width = if flag == 21 { 4 } else { 2 };
                if port.len() != width || !owned_receives.insert(flag) {
                    return Err(invalid(
                        "candidate has a repeated or malformed owned packet",
                    ));
                }
                let tuple = if let Some(tuple) = owned_cache.get(&flag) {
                    Some(tuple.clone())
                } else {
                    lookup_owned(flag)?
                };
                let Some(tuple) = tuple else {
                    blocked.push(BlockedReceive {
                        receive_index: index,
                        key: None,
                        reason: format!("no actual owned tuple for flag {flag}"),
                    });
                    continue;
                };
                if tuple.len() != width
                    || tuple[0] != flag
                    || (flag == 21 && tuple[1] != control.run)
                {
                    return Err(invalid(
                        "owned callback returned a different schema/flag/run",
                    ));
                }
                owned_cache.insert(flag, tuple.clone());
                if bind_tuple(circuit, &mut wires, port, &tuple, &mut equations)? {
                    matched_owned.insert(
                        index,
                        MatchedOwnedRead {
                            receive_index: index,
                            flag,
                            tuple,
                        },
                    );
                } else {
                    blocked.push(BlockedReceive {
                        receive_index: index,
                        key: None,
                        reason: format!(
                            "owned flag {flag} contains an unresolved selector/nonlinear binding"
                        ),
                    });
                }
                continue;
            }
            let Some(key) = resource_key(circuit, &mut wires, port)? else {
                blocked.push(BlockedReceive {
                    receive_index: index,
                    key: None,
                    reason: "resource tag/complete key unresolved or unsupported receive schema"
                        .into(),
                });
                continue;
            };
            let tuple = if let Some(tuple) = cache.get(&key) {
                Some(tuple.clone())
            } else {
                lookup(&key)?
            };
            let Some(tuple) = tuple else {
                blocked.push(BlockedReceive {
                    receive_index: index,
                    key: Some(key),
                    reason: "no actual owned history row".into(),
                });
                continue;
            };
            if tuple_key(&tuple).as_ref() != Some(&key) || tuple.len() != port.len() {
                return Err(invalid("resource callback returned a different key/schema"));
            }
            cache.insert(key.clone(), tuple.clone());
            if bind_tuple(circuit, &mut wires, port, &tuple, &mut equations)? {
                matched.insert(
                    index,
                    MatchedRead {
                        receive_index: index,
                        key,
                        tuple,
                    },
                );
            } else {
                blocked.push(BlockedReceive {
                    receive_index: index,
                    key: Some(key),
                    reason: "resource value contains unresolved nonlinear/selector binding".into(),
                });
            }
        }
        if controls != 1 {
            return Err(invalid(
                "candidate must have exactly one known raw11 control receive",
            ));
        }
        for (index, (call, check)) in circuit.calls.iter().zip(call_checks.iter()).enumerate() {
            let context = format!("pure call {index} ({})", call.callee);
            if let Err(reason) = check {
                call_reasons.push(format!("{context}: {reason}"));
                continue;
            }
            let mut arguments = Vec::with_capacity(call.arguments.len());
            let mut missing_arguments = Vec::new();
            for (word, port) in call.arguments.iter().enumerate() {
                if let Some(value) = known_word(circuit, &mut wires, port)? {
                    arguments.push(value);
                } else {
                    missing_arguments.push(word);
                }
            }
            if !missing_arguments.is_empty() {
                call_reasons.push(format!(
                    "{context}: unresolved argument words {missing_arguments:?}"
                ));
                continue;
            }
            let key = (call.callee.clone(), arguments);
            if !pure_cache.contains_key(&key) {
                // Either the entire raw closure or the explicit compiled pure
                // directory was checked above. No name-only native fallback.
                let reply = evaluate_pure(&call.callee, &key.1).map_err(|error| {
                    invalid(format!("{context}: pure advice evaluation failed: {error}"))
                })?;
                pure_cache.insert(key.clone(), reply);
            }
            let reply = &pure_cache[&key];
            if reply.len() != call.results.len() {
                call_reasons.push(format!(
                    "{context}: reply has {} words, expected {}",
                    reply.len(),
                    call.results.len()
                ));
                continue;
            }
            let mut missing_results = Vec::new();
            for (word, (port, value)) in call.results.iter().zip(reply).enumerate() {
                let affine = bind_tuple(
                    circuit,
                    &mut wires,
                    std::slice::from_ref(port),
                    std::slice::from_ref(value),
                    &mut equations,
                )?;
                if !affine || known_word(circuit, &mut wires, port)?.is_none() {
                    missing_results.push(word);
                }
            }
            if !missing_results.is_empty() {
                call_reasons.push(format!(
                    "{context}: unresolved result words {missing_results:?}; only affine aliases may be propagated"
                ));
            }
        }
        if propagate(equations, &mut known)? {
            continue;
        }
        // Bindings from real control/resources/pure calls have priority.
        // Only after they stop changing may independent unknown bits receive
        // a canonical value. Fixed known bits are never overwritten.
        let partial_live = partial_input_liveness(circuit, &mut wires, &pairs, &used_sends)?;
        let mut chose_zero = false;
        for (bit, value) in known.iter_mut().enumerate() {
            if value.is_none() && !partial_live[bit] {
                *value = Some(false);
                if live[bit] {
                    partial_choices.push(bit);
                } else {
                    static_choices.push(bit);
                }
                chose_zero = true;
            }
        }
        if chose_zero {
            continue;
        }
        let missing: Vec<_> = (0..known.len())
            .filter(|&bit| known[bit].is_none() && (live[bit] || partial_live[bit]))
            .collect();
        if !missing.is_empty() || !blocked.is_empty() || !call_reasons.is_empty() {
            call_reasons.push(if pure_callees.is_some() {
                "only exact received/pure-result affine aliases were propagated; guards/nonlinear predicates were not solved".into()
            } else {
                "only exact received affine aliases were propagated; guards/nonlinear predicates were not solved".into()
            });
            return Ok(GatherOutcome::Unresolved(UnresolvedInputs {
                raw_input_bits: missing,
                blocked,
                reasons: call_reasons,
                owned_reads: matched_owned.into_values().collect(),
                canceled_pairs: pair_report(&pairs),
                canonical_choices: choice_report(
                    &circuit.zero_inputs,
                    &static_choices,
                    &partial_choices,
                ),
            }));
        }
        let mut inputs = vec![0; known.len() / 64];
        let mut canonical_zero_bits = circuit.zero_inputs.clone();
        canonical_zero_bits.extend(&static_choices);
        canonical_zero_bits.extend(&partial_choices);
        for (bit, value) in known.iter().enumerate() {
            match value {
                Some(value) => inputs[bit / 64] |= u64::from(*value) << (bit % 64),
                None => return Err(invalid("Ready retained an unbound raw input bit")),
            }
        }
        canonical_zero_bits.sort_unstable();
        canonical_zero_bits.dedup();
        return Ok(GatherOutcome::Ready(GatheredInputs {
            inputs,
            reads: matched.into_values().collect(),
            owned_reads: matched_owned.into_values().collect(),
            canonical_zero_bits,
            canceled_pairs: pair_report(&pairs),
            canonical_choices: choice_report(
                &circuit.zero_inputs,
                &static_choices,
                &partial_choices,
            ),
        }));
    }
}
