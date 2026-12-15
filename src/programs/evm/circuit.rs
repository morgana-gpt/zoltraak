//! Lower the finite Boolean netlists exported by Lean to actual RCS matrices.
//! Every gate has an explicit operation. References may only point backwards.
use crate::dsl::{Bit, Builder, Definition, Program, Word};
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
    pub calls: Vec<HashCall>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HashCallKind {
    Permutation,
    FinalBlock,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HashCall {
    pub kind: HashCallKind,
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
    pub fn compile(&self, keccak_id: u32, final_id: u32) -> Result<Definition> {
        let net = &self.circuit;
        if net.input_bits == 0 || net.input_bits % 64 != 0 || net.outputs.len() % 64 != 0 {
            return Err(invalid("ports must contain a whole number of 64-bit words"));
        }
        let mut used = vec![false; net.input_bits + net.gates.len()];
        for &output in &net.outputs {
            *used
                .get_mut(output)
                .ok_or_else(|| invalid("output reference"))? = true;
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
            let (target, arity, returns) = match call.kind {
                HashCallKind::Permutation => (keccak_id, 25, 25),
                HashCallKind::FinalBlock => (final_id, 43, 4),
            };
            if call.arguments.len() != arity || call.results.len() != returns {
                return Err(invalid("hash call arity"));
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
            Ok(builder.finish(&outputs))
        } else {
            for tuple in sends? {
                builder.left_mat(&tuple);
            }
            for tuple in receives? {
                builder.right_mat(&tuple);
            }
            Ok(builder.finish_permutation(&outputs))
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
    let builtins = super::hash_words::definitions();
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
    let final_id = keccak_id - 1;
    let definitions: Result<Vec<_>> = circuits
        .iter()
        .map(|c| c.compile(keccak_id, final_id))
        .collect();
    let entry = u32::try_from(entry).map_err(|_| invalid("entry index"))?;
    let mut definitions = definitions?;
    let mut builtin_names = Vec::new();
    for (name, definition) in builtins {
        builtin_names.push(name.to_owned());
        definitions.push(definition);
    }
    let target = u32::try_from(definitions.len() + 2).map_err(|_| invalid("component count"))?;
    definitions.push(super::hash::full_block(target));
    definitions.push(super::hash::final_block(target));
    let program =
        Program::compile_with_natives(entry, definitions, vec![super::hash::permutation()])?;
    let mut names: Vec<_> = circuits.into_iter().map(|c| c.name).collect();
    names.extend(builtin_names);
    names.extend(["keccak_absorb136", "keccak_final", "keccak_f"].map(str::to_owned));
    Ok((program, names))
}
