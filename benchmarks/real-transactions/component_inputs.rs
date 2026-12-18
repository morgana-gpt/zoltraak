//! Conservative witness-input gathering from the original public circuit data.
//! This is not an interpreter or proof authority. Run the actual kernel and
//! validate its local relations and complete resource closure after Ready.
use rcs::programs::evm::{
    circuit::{Gate, NamedCircuit, PortWord},
    control::ExecutionControl,
};
use rcs::{Error, ErrorPath, ErrorType, Result};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResourceKey {
    Memory {
        namespace: u64,
        owner: u64,
        index: u64,
    },
    Kv {
        kind: u64,
        owner: [u64; 3],
        scope: u64,
        key: [u64; 4],
    },
}

#[derive(Clone, Debug)]
pub struct MatchedRead {
    pub receive_index: usize,
    pub key: ResourceKey,
    pub tuple: Vec<u64>,
}

#[derive(Clone, Debug)]
pub struct BlockedReceive {
    pub receive_index: usize,
    pub key: Option<ResourceKey>,
    pub reason: String,
}

#[derive(Debug)]
pub struct GatheredInputs {
    pub inputs: Vec<u64>,
    pub reads: Vec<MatchedRead>,
    /// Only explicit zeroInputs and otherwise-unbound statically dead bits.
    pub canonical_zero_bits: Vec<usize>,
}

#[derive(Debug)]
pub struct UnresolvedInputs {
    pub raw_input_bits: Vec<usize>,
    pub blocked: Vec<BlockedReceive>,
    pub reasons: Vec<String>,
}

#[derive(Debug)]
pub enum GatherOutcome {
    Ready(GatheredInputs),
    Unresolved(UnresolvedInputs),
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

fn evaluate(circuit: &NamedCircuit, known: &[Option<bool>]) -> Result<Vec<Expr>> {
    let mut wires: Vec<_> = known
        .iter()
        .enumerate()
        .map(|(bit, value)| value.map_or_else(|| Expr::atom(bit), Expr::constant))
        .collect();
    for (index, gate) in circuit.circuit.gates.iter().enumerate() {
        let read = |at: usize| {
            wires
                .get(at)
                .ok_or_else(|| invalid("forward netlist reference"))
        };
        let value = match gate {
            Gate::Constant { value } => Expr::constant(*value),
            Gate::Xor { left, right } => read(*left)?.xor(read(*right)?),
            Gate::And { left, right } => read(*left)?.and(read(*right)?, known.len() + index),
        };
        wires.push(value);
    }
    Ok(wires)
}

fn port_bit(
    circuit: &NamedCircuit,
    wires: &[Expr],
    port: &PortWord,
    bit: usize,
) -> Result<Option<Expr>> {
    Ok(match port {
        PortWord::Constant { word } => Some(Expr::constant(word >> bit & 1 != 0)),
        PortWord::Input { word } => wires.get(64 * word + bit).cloned(),
        PortWord::Output { word } => wires.get(output_wire(circuit, *word, bit)?).cloned(),
        PortWord::Select { selector, yes, no } => {
            let flag = wires
                .get(output_wire(circuit, *selector, 0)?)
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

fn known_word(circuit: &NamedCircuit, wires: &[Expr], port: &PortWord) -> Result<Option<u64>> {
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

fn bind_tuple(
    circuit: &NamedCircuit,
    wires: &[Expr],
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
    wires: &[Expr],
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

/// Callback is read-only and returns an exact existing unpacked RAM9/KV15
/// tuple, including its current timestamp and value. None remains unresolved;
/// no initial-zero, inactive-port or missing-history authority is synthesized.
/// The initial target is calls-empty optimistic opcode families. Other calls
/// or live nonlinear advice produce Unresolved rather than a fabricated value.
pub fn gather(
    circuit: &NamedCircuit,
    control: &ExecutionControl,
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<GatherOutcome> {
    control.to_tuple()?;
    let live = input_liveness(circuit)?;
    let mut known = vec![None; live.len()];
    for &bit in &circuit.zero_inputs {
        known[bit] = Some(false);
    }
    if !circuit.calls.is_empty() || circuit.name.contains("pessimistic") || control.dispatch > 255 {
        return Ok(GatherOutcome::Unresolved(UnresolvedInputs {
            raw_input_bits: (0..known.len())
                .filter(|&bit| live[bit] && known[bit].is_none())
                .collect(),
            blocked: vec![],
            reasons: vec![
                "requires an explicit pure-call/advice or pessimistic-handler provider".into(),
            ],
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
    let mut cache = BTreeMap::<ResourceKey, Vec<u64>>::new();
    loop {
        let wires = evaluate(circuit, &known)?;
        let mut equations = Vec::new();
        let mut blocked = Vec::new();
        let mut controls = 0;
        for (index, port) in circuit.receives.iter().enumerate() {
            if port.len() == 11 && known_word(circuit, &wires, &port[0])? == Some(2) {
                controls += 1;
                if !bind_tuple(circuit, &wires, port, &raw_control, &mut equations)? {
                    blocked.push(BlockedReceive {
                        receive_index: index,
                        key: None,
                        reason: "control contains an unresolved selector or nonlinear binding"
                            .into(),
                    });
                }
                continue;
            }
            let Some(key) = resource_key(circuit, &wires, port)? else {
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
            if bind_tuple(circuit, &wires, port, &tuple, &mut equations)? {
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
        if propagate(equations, &mut known)? {
            continue;
        }
        let missing: Vec<_> = (0..known.len())
            .filter(|&bit| live[bit] && known[bit].is_none())
            .collect();
        if !missing.is_empty() || !blocked.is_empty() {
            return Ok(GatherOutcome::Unresolved(UnresolvedInputs { raw_input_bits: missing, blocked,
                reasons: vec!["only exact received affine aliases were propagated; guards/nonlinear predicates were not solved".into()] }));
        }
        let mut inputs = vec![0; known.len() / 64];
        let mut canonical_zero_bits = circuit.zero_inputs.clone();
        for (bit, value) in known.iter().enumerate() {
            match value {
                Some(value) => inputs[bit / 64] |= u64::from(*value) << (bit % 64),
                None => {
                    debug_assert!(!live[bit]);
                    canonical_zero_bits.push(bit);
                }
            }
        }
        canonical_zero_bits.sort_unstable();
        canonical_zero_bits.dedup();
        return Ok(GatherOutcome::Ready(GatheredInputs {
            inputs,
            reads: matched.into_values().collect(),
            canonical_zero_bits,
        }));
    }
}
