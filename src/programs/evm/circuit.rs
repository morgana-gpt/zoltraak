//! Lower the finite Boolean netlists exported by Lean to actual RCS matrices.
//! Every gate has an explicit operation. References may only point backwards.
use crate::dsl::{Bit, Builder, Definition, LinkComponent, Program, Word};
use crate::{Error, Result};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedCircuit {
    pub name: String,
    pub circuit: Netlist,
    #[serde(rename = "zeroInputs", default)]
    pub zero_inputs: Vec<usize>,
    #[serde(rename = "zeroOutputs", default)]
    pub zero_outputs: Vec<usize>,
    #[serde(default)]
    pub sends: Vec<Vec<PortWord>>,
    #[serde(default)]
    pub receives: Vec<Vec<PortWord>>,
    #[serde(default)]
    pub calls: Vec<CircuitCall>,
    #[serde(default)]
    pub returns: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CircuitCall {
    pub callee: String,
    pub arguments: Vec<PortWord>,
    pub results: Vec<PortWord>,
}

#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PortWord {
    Input {
        word: usize,
    },
    Output {
        word: usize,
    },
    Constant {
        word: u64,
    },
    Select {
        selector: usize,
        yes: Box<PortWord>,
        no: Box<PortWord>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Netlist {
    pub input_bits: usize,
    pub gates: Vec<Gate>,
    pub outputs: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gate {
    Constant { value: bool },
    Xor { left: usize, right: usize },
    And { left: usize, right: usize },
}

fn invalid(reason: &str) -> Error {
    Error::description_must_not_happen(format!("EVM netlist: {reason}"))
}

// CALL entry multiplexes one port between execution control (tag2) and the
// eight-word native request (tag30). Its three native padding fields are zero,
// so the same compact map preserves that request after bus zero-padding.
fn uses_compact_control(tuple: &[PortWord]) -> Result<bool> {
    fn contains_control(word: &PortWord) -> bool {
        match word {
            PortWord::Constant { word: 2 } => true,
            PortWord::Select { yes, no, .. } => contains_control(yes) || contains_control(no),
            _ => false,
        }
    }
    let Some(tag) = tuple.first() else { return Ok(false) };
    if !contains_control(tag) {
        return Ok(false);
    }
    if tuple.len() != super::control::LEGACY_WORDS {
        return Err(invalid("execution-control tuple shape"));
    }
    if matches!(tag, PortWord::Constant { word: 2 }) {
        return Ok(true);
    }
    let PortWord::Select { selector, yes, no } = tag else { unreachable!() };
    let native_yes = match (yes.as_ref(), no.as_ref()) {
        (PortWord::Constant { word: 30 }, PortWord::Constant { word: 2 }) => true,
        (PortWord::Constant { word: 2 }, PortWord::Constant { word: 30 }) => false,
        _ => return Err(invalid("unsupported mixed execution-control tag")),
    };
    for word in &tuple[8..11] {
        let native = match word {
            PortWord::Select { selector: at, yes, no } if at == selector => {
                if native_yes { yes.as_ref() } else { no.as_ref() }
            }
            _ => word,
        };
        if !matches!(native, PortWord::Constant { word: 0 }) {
            return Err(invalid("mixed native-request padding"));
        }
    }
    Ok(true)
}

impl NamedCircuit {
    pub fn compile(
        &self,
        callees: &std::collections::BTreeMap<&str, (u32, usize, usize)>,
    ) -> Result<Definition> {
        let net = &self.circuit;
        if net.input_bits == 0 || net.input_bits % 64 != 0 || net.outputs.len() % 64 != 0 {
            return Err(invalid("ports must contain a whole number of 64-bit words"));
        }
        let pure = self.sends.is_empty() && self.receives.is_empty();
        let returns = self
            .returns
            .unwrap_or(if pure { net.outputs.len() / 64 } else { 0 });
        if returns > net.outputs.len() / 64 {
            return Err(invalid("returned word count"));
        }
        let mut live_outputs = vec![false; net.outputs.len()];
        live_outputs[..64 * returns].fill(true);
        for &bit in &self.zero_outputs {
            *live_outputs
                .get_mut(bit)
                .ok_or_else(|| invalid("output constraint"))? = true;
        }
        fn mark_port(word: &PortWord, live: &mut [bool]) -> Result<()> {
            fn mark_word(word: usize, live: &mut [bool]) -> Result<()> {
                let first = word.checked_mul(64).ok_or_else(|| invalid("port output"))?;
                let last = first
                    .checked_add(64)
                    .ok_or_else(|| invalid("port output"))?;
                live.get_mut(first..last)
                    .ok_or_else(|| invalid("port output"))?
                    .fill(true);
                Ok(())
            }
            match word {
                PortWord::Output { word } => mark_word(*word, live),
                PortWord::Select { selector, yes, no } => {
                    mark_word(*selector, live)?;
                    mark_port(yes, live)?;
                    mark_port(no, live)
                }
                _ => Ok(()),
            }
        }
        for word in self.sends.iter().chain(&self.receives).flatten().chain(
            self.calls
                .iter()
                .flat_map(|call| call.arguments.iter().chain(&call.results)),
        ) {
            mark_port(word, &mut live_outputs)?;
        }
        let mut used = vec![false; net.input_bits + net.gates.len()];
        for (index, &output) in net.outputs.iter().enumerate() {
            *used
                .get_mut(output)
                .ok_or_else(|| invalid("output reference"))? |= live_outputs[index];
        }
        for (i, gate) in net.gates.iter().enumerate().rev() {
            let operands = match *gate {
                Gate::Constant { .. } => None,
                Gate::Xor { left, right } | Gate::And { left, right } => Some((left, right)),
            };
            if let Some((left, right)) = operands {
                if left >= net.input_bits + i || right >= net.input_bits + i {
                    return Err(invalid("forward gate reference"));
                }
                if used[net.input_bits + i] {
                    used[left] = true;
                    used[right] = true;
                }
            }
        }
        let mut builder = Builder::new(net.input_bits / 64);
        // Inbound compact execution control canonically carries these fields
        // in one word. Keep the source argument ABI but avoid materializing
        // three zero-extended scalar witness words and their zero-bit pins.
        let mut fields = std::collections::BTreeMap::<usize, u8>::new();
        for tuple in &self.receives {
            if uses_compact_control(tuple)? {
                for (position, width) in [(7, 32), (8, 11), (10, 21)] {
                    if let PortWord::Input { word } = tuple[position] {
                        if word >= net.input_bits / 64 {
                            return Err(invalid("execution-control input"));
                        }
                        fields
                            .entry(word)
                            .and_modify(|w| *w = (*w).min(width))
                            .or_insert(width);
                    }
                }
            }
        }
        let mut chunk = Vec::new();
        let mut chunk_bits = 0;
        for field in fields {
            if chunk_bits + field.1 > 64 {
                builder.pack_input_fields(&chunk);
                chunk.clear();
                chunk_bits = 0;
            }
            chunk_bits += field.1;
            chunk.push(field);
        }
        if !chunk.is_empty() {
            builder.pack_input_fields(&chunk);
        }
        let mut wires: Vec<Bit> = (0..net.input_bits)
            .map(|i| builder.input(i / 64).bit((i % 64) as u8))
            .collect();
        let zero_inputs: std::collections::BTreeSet<_> = self.zero_inputs.iter().copied().collect();
        if zero_inputs.iter().any(|&bit| bit >= net.input_bits) {
            return Err(invalid("input constraint"));
        }
        for word in 0..net.input_bits / 64 {
            let mut width = 64;
            while width > 0 && zero_inputs.contains(&(64 * word + width - 1)) {
                width -= 1;
            }
            // Preserve the constraints and also make their width fact available
            // to later affine views and transport packing.
            builder.assert_unsigned(builder.input(word), width as u8);
            for bit in 0..width {
                if zero_inputs.contains(&(64 * word + bit)) {
                    builder.assert_bit_eq(wires[64 * word + bit], Word::constant(0).bit(0));
                }
            }
        }
        for (i, gate) in net.gates.iter().enumerate() {
            if !used[net.input_bits + i] {
                wires.push(Word::constant(0).bit(0));
                continue;
            }
            let read = |i: usize| {
                wires
                    .get(i)
                    .copied()
                    .ok_or_else(|| invalid("forward gate reference"))
            };
            let result = match *gate {
                Gate::Constant { value } => Word::constant(u64::from(value)).bit(0),
                Gate::Xor { left, right } => builder.xor_bits(read(left)?, read(right)?),
                Gate::And { left, right } => builder.and_bits(read(left)?, read(right)?),
            };
            wires.push(result);
        }
        let outputs: Result<Vec<_>> = net
            .outputs
            .chunks_exact(64)
            .map(|chunk| {
                let bits: Result<Vec<_>> = chunk
                    .iter()
                    .map(|&i| {
                        wires
                            .get(i)
                            .copied()
                            .ok_or_else(|| invalid("output reference"))
                    })
                    .collect();
                Ok(builder.pack_bits(&bits?))
            })
            .collect();
        let outputs = outputs?;
        for &i in &self.zero_outputs {
            let reference = net
                .outputs
                .get(i)
                .ok_or_else(|| invalid("output constraint"))?;
            builder.assert_bit_eq(wires[*reference], Word::constant(0).bit(0));
        }
        fn port_word(
            builder: &mut Builder,
            word: &PortWord,
            input_words: usize,
            outputs: &[Word],
            cache: &mut std::collections::HashMap<PortWord, Word>,
        ) -> Result<Word> {
            if let Some(&result) = cache.get(word) {
                return Ok(result);
            }
            let result = match word {
                PortWord::Input { word } => {
                    if *word >= input_words {
                        return Err(invalid("port input"));
                    }
                    builder.input(*word)
                }
                PortWord::Output { word } => {
                    *outputs.get(*word).ok_or_else(|| invalid("port output"))?
                }
                PortWord::Constant { word } => Word::constant(*word),
                PortWord::Select { selector, yes, no } => {
                    let selector = *outputs
                        .get(*selector)
                        .ok_or_else(|| invalid("port selector"))?;
                    builder.assert_unsigned(selector, 1);
                    let yes = port_word(builder, yes, input_words, outputs, cache)?;
                    let no = port_word(builder, no, input_words, outputs, cache)?;
                    let difference = builder.xor(yes, no);
                    let selected = builder.mask(selector.bit(0), difference);
                    builder.xor(no, selected)
                }
            };
            cache.insert(word.clone(), result);
            Ok(result)
        }
        let mut port_cache = std::collections::HashMap::new();
        let sends: Result<Vec<Vec<Word>>> = self
            .sends
            .iter()
            .map(|tuple| {
                tuple
                    .iter()
                    .map(|word| {
                        port_word(
                            &mut builder,
                            word,
                            net.input_bits / 64,
                            &outputs,
                            &mut port_cache,
                        )
                    })
                    .collect::<Result<Vec<_>>>()
                    .and_then(|words| {
                        if uses_compact_control(tuple)? {
                            super::control::pack_words(&mut builder, words)
                        } else {
                            Ok(words)
                        }
                    })
            })
            .collect();
        let receives: Result<Vec<Vec<Word>>> = self
            .receives
            .iter()
            .map(|tuple| {
                tuple
                    .iter()
                    .map(|word| {
                        port_word(
                            &mut builder,
                            word,
                            net.input_bits / 64,
                            &outputs,
                            &mut port_cache,
                        )
                    })
                    .collect::<Result<Vec<_>>>()
                    .and_then(|words| {
                        if uses_compact_control(tuple)? {
                            super::control::pack_words(&mut builder, words)
                        } else {
                            Ok(words)
                        }
                    })
            })
            .collect();
        for call in &self.calls {
            let &(target, arity, returns) = callees
                .get(call.callee.as_str())
                .ok_or_else(|| invalid("unknown or non-callable component"))?;
            if call.arguments.len() != arity || call.results.len() != returns {
                return Err(invalid("component call arity"));
            }
            let arguments: Result<Vec<_>> = call
                .arguments
                .iter()
                .map(|word| {
                    port_word(
                        &mut builder,
                        word,
                        net.input_bits / 64,
                        &outputs,
                        &mut port_cache,
                    )
                })
                .collect();
            let results: Result<Vec<_>> = call
                .results
                .iter()
                .map(|word| {
                    port_word(
                        &mut builder,
                        word,
                        net.input_bits / 64,
                        &outputs,
                        &mut port_cache,
                    )
                })
                .collect();
            builder.assert_call(Word::constant(u64::from(target)), &arguments?, &results?);
        }
        if self.sends.is_empty() && self.receives.is_empty() {
            Ok(builder.finish(&outputs[..returns]))
        } else {
            for tuple in sends? {
                builder.left_mat(&tuple);
            }
            for tuple in receives? {
                builder.right_mat(&tuple);
            }
            Ok(builder.finish_permutation(&outputs[..returns]))
        }
    }
}

pub fn compile(json: &str, entry: usize) -> Result<(Program, Vec<String>)> {
    compile_components(json,entry,Vec::new())
}

/// Link owned resource workers after the complete historical Lean+Rust table.
/// Unlike concatenating Lean JSON, this preserves all existing builtin IDs.
/// The extension cannot introduce pure callees or change an existing call ABI.
pub fn compile_with_appended_workers(json:&str,entry:usize,workers_json:&str) -> Result<(Program,Vec<String>)> {
    let workers:Vec<NamedCircuit>=serde_json::from_str(workers_json)?;
    if workers.iter().any(|w|(w.sends.is_empty()&&w.receives.is_empty()) || !w.calls.is_empty() || w.returns.is_some_and(|n|n!=0)) {
        return Err(invalid("appended workers must be noncallable resources without additional calls"));
    }
    compile_components(json,entry,workers)
}

fn compile_components(json: &str, entry: usize, appended:Vec<NamedCircuit>) -> Result<(Program, Vec<String>)> {
    let circuits: Vec<NamedCircuit> = serde_json::from_str(json)?;
    let mut names = std::collections::BTreeSet::<&str>::new();
    for circuit in &circuits {
        if circuit.name.is_empty() || !names.insert(circuit.name.as_str()) {
            return Err(invalid("empty or duplicate component name"));
        }
    }
    let integer_id = u32::try_from(circuits.len()).map_err(|_| invalid("component count"))?;
    let mut builtins = super::integers::native_definitions(integer_id);
    let dsl = |(name, definition)| (name, LinkComponent::Dsl(definition));
    builtins.extend(super::modular_integers::definitions(integer_id + 1, integer_id + 3).into_iter().map(dsl));
    let mut after_hash = Vec::new();
    after_hash.extend(super::blake2::definitions().into_iter().map(dsl));
    after_hash.extend(super::division_buckets::native_definitions(integer_id + 3).into_iter().map(dsl));
    let permutation_id =
        u32::try_from(circuits.len() + builtins.len() + 2 + after_hash.len() + super::trie_keys::NAMES.len() + 2)
            .map_err(|_| invalid("component count"))?;
    // Append shared hash kernels after Keccak, preserving every historical ID
    // and the public compression call ABI. The wrapper binds their full receipts.
    let first_sha_internal = permutation_id.checked_add(1)
        .ok_or_else(|| invalid("component count"))?;
    builtins.extend(super::hash_words::definitions(first_sha_internal).into_iter().map(dsl));
    let first_ripemd_internal = first_sha_internal.checked_add(2)
        .ok_or_else(|| invalid("component count"))?;
    builtins.extend(super::ripemd::definitions(first_ripemd_internal).into_iter().map(dsl));
    builtins.extend(after_hash);
    builtins.extend(super::trie_keys::definitions(permutation_id).into_iter().map(dsl));
    let mut hash_internals: Vec<_> = super::hash_words::internal_definitions().into_iter().map(dsl).collect();
    hash_internals.extend(super::ripemd::internal_definitions().into_iter().map(dsl));
    for name in builtins.iter().chain(&hash_internals).map(|(name, _)| *name).chain([
        "keccak_absorb136",
        "keccak_final",
        "keccak_f",
    ]) {
        if !names.insert(name) {
            return Err(invalid("reserved component name"));
        }
    }
    for worker in &appended {
        if worker.name.is_empty() || !names.insert(worker.name.as_str()) {
            return Err(invalid("empty or colliding appended worker name"));
        }
    }
    let keccak_id = u32::try_from(circuits.len() + builtins.len() + 2)
        .map_err(|_| invalid("component count"))?;
    if keccak_id != permutation_id {
        return Err(invalid("secure-key permutation index"));
    }
    let final_id = keccak_id - 1;
    let mut callees = std::collections::BTreeMap::new();
    for (id, circuit) in circuits.iter().enumerate() {
        if circuit.sends.is_empty() && circuit.receives.is_empty() {
            callees.insert(
                circuit.name.as_str(),
                (
                    id as u32,
                    circuit.circuit.input_bits / 64,
                    circuit
                        .returns
                        .unwrap_or(circuit.circuit.outputs.len() / 64),
                ),
            );
        }
    }
    for (index, (name, definition)) in builtins.iter().enumerate() {
        if let Some((arguments, returns)) = definition.call_signature() {
            callees.insert(*name, ((circuits.len() + index) as u32, arguments, returns));
        }
    }
    for (index, (name, definition)) in hash_internals.iter().enumerate() {
        if let Some((arguments, returns)) = definition.call_signature() {
            callees.insert(*name, (first_sha_internal + index as u32, arguments, returns));
        }
    }
    callees.insert("keccak_f", (keccak_id, 25, 25));
    callees.insert("keccak_final", (final_id, 43, 4));
    let definitions: Result<Vec<_>> = circuits.iter().map(|c| c.compile(&callees).map(LinkComponent::Dsl)).collect();
    let entry = u32::try_from(entry).map_err(|_| invalid("entry index"))?;
    let mut definitions = definitions?;
    let mut builtin_names = Vec::new();
    for (name, definition) in builtins {
        builtin_names.push(name.to_owned());
        definitions.push(definition);
    }
    let target = u32::try_from(definitions.len() + 2).map_err(|_| invalid("component count"))?;
    definitions.push(LinkComponent::Dsl(super::hash::full_block(target)));
    definitions.push(LinkComponent::Dsl(super::hash::final_block(target)));
    definitions.push(LinkComponent::Native(super::hash::permutation()));
    let mut internal_names = Vec::new();
    for (name, definition) in hash_internals {
        internal_names.push(name.to_owned());
        definitions.push(definition);
    }
    let mut appended_names=Vec::new();
    for worker in appended {
        definitions.push(LinkComponent::Dsl(worker.compile(&callees)?));
        appended_names.push(worker.name);
    }
    let program = Program::link(entry, definitions)?;
    let mut names: Vec<_> = circuits.into_iter().map(|c| c.name).collect();
    names.extend(builtin_names);
    names.extend(["keccak_absorb136", "keccak_final", "keccak_f"].map(str::to_owned));
    names.extend(internal_names);
    names.extend(appended_names);
    Ok((program, names))
}
