//! Witness coordination for the private EXP arithmetic job.
//! Every transition runs its finite component and all fixed-target product
//! callees. The only external messages are initialized Ready103 and Result106.
use crate::dsl::Program;
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExponentiationJob {
    pub run: u64,
    pub frame: u64,
    pub ticket: u64,
    pub base: [u64; 4],
    pub exponent: [u64; 4],
}

#[derive(Serialize)]
pub struct ExponentiationReport {
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub result: [u64; 4],
    pub exponent_bits: usize,
    pub exponent_set_bits: usize,
    pub protocol_visits: usize,
    pub product_visits_by_width: BTreeMap<usize, usize>,
    pub component_visits: BTreeMap<String, usize>,
}

pub struct ExponentiationExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: ExponentiationReport,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

/// CPU hint only. The selected product's actual call receipt and equations
/// constrain every returned bit. Each accumulator fits u128 exactly.
fn product_hint(first: &[u64], second: &[u64]) -> [u64; 4] {
    let mut product = [0u64; 4];
    for first_index in 0..4 {
        let mut carry = 0u128;
        for second_index in 0..4 - first_index {
            let index = first_index + second_index;
            let sum = u128::from(first[first_index]) * u128::from(second[second_index])
                + u128::from(product[index])
                + carry;
            product[index] = sum as u64;
            carry = sum >> 64;
        }
    }
    product
}

struct Coordinator<'a> {
    program: &'a Program,
    ids: BTreeMap<&'a str, u32>,
    frames: Vec<Vec<Vec<u64>>>,
    product_visits_by_width: BTreeMap<usize, usize>,
}

impl Coordinator<'_> {
    fn invoke(&mut self, name: &str, inputs: &[u64], cursor: &[u64]) -> Result<Vec<u64>> {
        let &id = self
            .ids
            .get(name)
            .ok_or_else(|| invalid("missing EXP arithmetic component"))?;
        let execution = self.program.run(id, inputs, |_, _, _, _| {
            Err(invalid("unexpected EXP arithmetic advice"))
        })?;
        super::validate::local_frames(&self.program.source, &execution.frames)?;
        let messages = super::validate::word_messages(&self.program.source, &execution.frames)?;
        let private_incoming: Vec<_> = messages
            .receives
            .iter()
            .filter(|tuple| tuple.first() != Some(&0))
            .collect();
        let private_outgoing: Vec<_> = messages
            .sends
            .iter()
            .filter(|tuple| tuple.first() != Some(&0))
            .collect();
        if private_incoming.len() != 1 || private_incoming[0].as_slice() != cursor {
            return Err(invalid(
                "EXP arithmetic must consume its exact private cursor",
            ));
        }
        if private_outgoing.len() != 1
            || !matches!(private_outgoing[0].first(), Some(103 | 105 | 106))
        {
            return Err(invalid("EXP arithmetic must emit one private continuation"));
        }
        let next = private_outgoing[0].clone();
        for (saved, produced) in self.frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        Ok(next)
    }

    fn step(&mut self, cursor: &[u64]) -> Result<Vec<u64>> {
        if cursor.len() != 18 || cursor[4] > 1 || cursor[17] > 1 {
            return Err(invalid("invalid EXP arithmetic cursor shape"));
        }
        let identity = &cursor[1..4];
        let remaining = &cursor[5..9];
        let accumulator = &cursor[9..13];
        let power = &cursor[13..17];
        if cursor[0] == 105 {
            let square = cursor[4] == 1;
            let first_factor = if square { power } else { accumulator };
            let width = if first_factor[1..].iter().chain(&power[1..]).all(|&x| x == 0) {
                64
            } else if first_factor[2..].iter().chain(&power[2..]).all(|&x| x == 0) {
                128
            } else {
                256
            };
            let mut inputs = cursor[1..].to_vec();
            let product = product_hint(first_factor, power);
            inputs.extend_from_slice(&product[..if width == 64 { 2 } else { 4 }]);
            let next = self.invoke(
                &format!("helper_EXP_0x0A_multiply_{width}"),
                &inputs,
                cursor,
            )?;
            *self.product_visits_by_width.entry(width).or_default() += 1;
            return Ok(next);
        }
        if cursor[0] != 103 {
            return Err(invalid("unknown EXP arithmetic cursor"));
        }
        let mut inputs = identity.to_vec();
        let name;
        if cursor[4] == 0 {
            if remaining.iter().all(|&x| x == 0) {
                return Err(invalid("zero EXP exponent at pre-bit stage"));
            }
            inputs.extend_from_slice(remaining);
            if remaining[0] & 1 == 0 {
                name = "helper_EXP_0x0A_bit_even";
                inputs.extend_from_slice(accumulator);
                inputs.extend_from_slice(power);
                inputs.push(cursor[17]);
            } else if cursor[17] == 0 {
                name = "helper_EXP_0x0A_bit_seed";
                inputs.extend_from_slice(power);
            } else {
                name = "helper_EXP_0x0A_bit_multiply";
                inputs.extend_from_slice(accumulator);
                inputs.extend_from_slice(power);
            }
        } else if remaining.iter().all(|&x| x == 0) {
            name = "helper_EXP_0x0A_after_finish";
            inputs.extend_from_slice(accumulator);
            inputs.extend_from_slice(power);
        } else {
            name = "helper_EXP_0x0A_after_continue";
            inputs.extend_from_slice(remaining);
            inputs.extend_from_slice(accumulator);
            inputs.extend_from_slice(power);
            inputs.push(cursor[17]);
        }
        self.invoke(name, &inputs, cursor)
    }
}

pub fn execute(
    program: &Program,
    names: &[String],
    job: ExponentiationJob,
) -> Result<ExponentiationExecution> {
    if job.ticket == 0 || (job.exponent[1..].iter().all(|&x| x == 0) && job.exponent[0] < 2) {
        return Err(invalid(
            "EXP arithmetic job requires a positive ticket and exponent at least two",
        ));
    }
    if names.len() != program.source.components.len() {
        return Err(invalid("EXP component names do not match the program"));
    }
    let exponent_bits = job
        .exponent
        .iter()
        .enumerate()
        .rev()
        .find(|(_, word)| **word != 0)
        .map(|(index, word)| index * 64 + 64 - word.leading_zeros() as usize)
        .ok_or_else(|| invalid("zero EXP arithmetic exponent"))?;
    let exponent_set_bits = job
        .exponent
        .iter()
        .map(|word| word.count_ones() as usize)
        .sum::<usize>();
    let expected_products = exponent_bits + exponent_set_bits - 2;
    let expected_protocol_visits = 2 * exponent_bits + expected_products;
    let mut request = vec![103, job.run, job.frame, job.ticket, 0];
    request.extend(job.exponent);
    request.extend([1, 0, 0, 0]);
    request.extend(job.base);
    request.push(0);
    let mut coordinator = Coordinator {
        program,
        ids: names
            .iter()
            .enumerate()
            .map(|(id, name)| (name.as_str(), id as u32))
            .collect(),
        frames: vec![vec![]; names.len()],
        product_visits_by_width: BTreeMap::new(),
    };
    let mut cursor = request.clone();
    let mut protocol_visits = 0;
    while cursor.first() != Some(&106) {
        if protocol_visits >= expected_protocol_visits {
            return Err(invalid("EXP arithmetic exceeds its exact visit bound"));
        }
        cursor = coordinator.step(&cursor)?;
        protocol_visits += 1;
    }
    if cursor.len() != 8
        || cursor[1..4] != request[1..4]
        || protocol_visits != expected_protocol_visits
        || coordinator.product_visits_by_width.values().sum::<usize>() != expected_products
    {
        return Err(invalid("EXP arithmetic completion identity or work count"));
    }
    let messages = super::validate::word_messages(&program.source, &coordinator.frames)?;
    let tuple_width = program
        .source
        .components
        .iter()
        .flat_map(|component| component.left.iter().chain(&component.right))
        .map(Vec::len)
        .max()
        .unwrap_or(18);
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    for (tuples, delta) in [
        (messages.sends, 1),
        (messages.receives, -1),
        (vec![request.clone()], 1),
        (vec![cursor.clone()], -1),
    ] {
        for mut tuple in tuples {
            tuple.resize(tuple_width, 0);
            *balance.entry(tuple).or_default() += delta;
        }
    }
    if balance.values().any(|&count| count != 0) {
        return Err(invalid(
            "EXP arithmetic permutation boundary does not close",
        ));
    }
    let component_visits = names
        .iter()
        .zip(&coordinator.frames)
        .filter(|(_, frames)| !frames.is_empty())
        .map(|(name, frames)| (name.clone(), frames.len()))
        .collect();
    Ok(ExponentiationExecution {
        frames: coordinator.frames,
        report: ExponentiationReport {
            request,
            result: cursor[4..8].try_into().unwrap(),
            completion: cursor,
            exponent_bits,
            exponent_set_bits,
            protocol_visits,
            product_visits_by_width: coordinator.product_visits_by_width,
            component_visits,
        },
    })
}

pub fn execute_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<ExponentiationExecution> {
    execute(program, names, serde_json::from_str(json)?)
}

impl ExponentiationExecution {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.report)?)
    }
}
