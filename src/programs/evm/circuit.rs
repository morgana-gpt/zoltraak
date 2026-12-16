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
        let mut wires: Vec<Bit> = (0..net.input_bits)
            .map(|i| builder.input(i / 64).bit((i % 64) as u8))
            .collect();
        for &i in &self.zero_inputs {
            let bit = wires
                .get(i)
                .copied()
                .ok_or_else(|| invalid("input constraint"))?;
            builder.assert_bit_eq(bit, Word::constant(0).bit(0));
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
                    .collect()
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
                    .collect()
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
    builtins.extend(super::hash_words::definitions().into_iter().map(dsl));
    builtins.extend(super::ripemd::definitions().into_iter().map(dsl));
    builtins.extend(super::blake2::definitions().into_iter().map(dsl));
    builtins.extend(super::division_buckets::native_definitions(integer_id + 3).into_iter().map(dsl));
    let permutation_id =
        u32::try_from(circuits.len() + builtins.len() + super::trie_keys::NAMES.len() + 2)
            .map_err(|_| invalid("component count"))?;
    builtins.extend(super::trie_keys::definitions(permutation_id).into_iter().map(dsl));
    for name in builtins.iter().map(|(name, _)| *name).chain([
        "keccak_absorb136",
        "keccak_final",
        "keccak_f",
    ]) {
        if !names.insert(name) {
            return Err(invalid("reserved component name"));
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
    let program = Program::link(entry, definitions)?;
    let mut names: Vec<_> = circuits.into_iter().map(|c| c.name).collect();
    names.extend(builtin_names);
    names.extend(["keccak_absorb136", "keccak_final", "keccak_f"].map(str::to_owned));
    Ok((program, names))
}
