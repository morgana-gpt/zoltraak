//! Certified N = Q*M + R and R < M in private native-frame banks.
//! The coordinator executes the real product first, consumes its qualified
//! completion once, and preserves the same actual RAM history throughout.
use super::{
    copy::MemoryWord,
    wide_products::{self, Coordinator, ProductExecution, ProductJob},
    wide_rect_products::{self, RectProductJob},
};
use crate::{Error, ErrorPath, Result, dsl::Program};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemainderJob {
    pub product: ProductJob,
    pub numerator_bank: u64,
    pub remainder_bank: u64,
}

#[derive(Serialize)]
pub struct RemainderReport {
    pub product_request: Vec<u64>,
    pub request: Vec<u64>,
    pub completion: Vec<u64>,
    pub remainder_digits: Vec<[u64; 4]>,
    pub initial_memory: Vec<MemoryWord>,
    pub final_memory: Vec<MemoryWord>,
    pub component_visits: BTreeMap<String, usize>,
}

pub struct RemainderExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: RemainderReport,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RectRemainderJob {
    pub product: RectProductJob,
    pub numerator_bank: u64,
    pub remainder_bank: u64,
}

fn certify(
    program: &Program,
    names: &[String],
    memory: Vec<MemoryWord>,
    product: ProductExecution,
    numerator_bank: u64,
    remainder_bank: u64,
    rectangular: bool,
) -> Result<RemainderExecution> {
    let product_request = product.report.request;
    let product_completion = product.report.completion;
    let run = product_completion[1];
    let frame = product_completion[2];
    let start_clock = product_completion[3];
    let quotient_count = product_completion[4];
    let modulus_count = if rectangular {
        product_completion[5]
    } else {
        quotient_count
    };
    let bank_index = if rectangular { 6 } else { 5 };
    let quotient_bank = product_completion[bank_index];
    let modulus_bank = product_completion[bank_index + 1];
    let product_bank = product_completion[bank_index + 2];
    let product_end_clock = *product_completion.last().unwrap();
    let banks = [numerator_bank, modulus_bank, remainder_bank, product_bank];
    if banks.iter().any(|&bank| bank > 7) || banks.into_iter().collect::<BTreeSet<_>>().len() != 4 {
        return Err(invalid(
            "remainder scan requires four distinct bounded data banks",
        ));
    }
    let mut machine = Coordinator::resume_readonly(
        program,
        names,
        frame,
        memory,
        product.report.initial_memory,
        product.report.final_memory,
        product.frames,
    )?;
    let mut request = vec![
        if rectangular { 132 } else { 126 },
        run,
        frame,
        start_clock,
        modulus_count,
        numerator_bank,
        quotient_bank,
        modulus_bank,
        remainder_bank,
        product_bank,
    ];
    if rectangular {
        request.insert(4, quotient_count);
    }
    let mut begin_inputs = request[1..].to_vec();
    begin_inputs.push(product_end_clock);
    let mut cursor = machine.invoke(
        if rectangular {
            "wide_remainder_rect_begin"
        } else {
            "wide_remainder_begin"
        },
        &begin_inputs,
    )?;
    for _ in 0..quotient_count + modulus_count {
        if cursor.len() != 6 || cursor[0] != 127 {
            return Err(invalid("remainder cursor shape"));
        }
        let packed = cursor[5];
        let digit_index = packed >> 8 & 63;
        let lower = digit_index < modulus_count;
        let last = digit_index == quotient_count + modulus_count - 1;
        let increment = packed & 1 != 0;
        let numerator = machine.word(64 * numerator_bank + digit_index);
        let product = machine.word(64 * product_bank + digit_index);
        let mut inputs = cursor[1..].to_vec();
        inputs.extend(product.value);
        if lower {
            let remainder = machine.word(64 * remainder_bank + digit_index);
            let modulus = machine.word(64 * modulus_bank + digit_index);
            inputs.extend(remainder.value);
            inputs.extend(modulus.value);
            inputs.extend([
                numerator.timestamp,
                product.timestamp,
                remainder.timestamp,
                modulus.timestamp,
            ]);
        } else {
            inputs.extend([numerator.timestamp, product.timestamp]);
        }
        let component = if lower {
            "wide_remainder_lower".to_owned()
        } else {
            format!(
                "wide_remainder_{}_{}",
                if last { "finish" } else { "upper" },
                u8::from(increment)
            )
        };
        cursor = machine.invoke(&component, &inputs)?;
    }
    let end_clock = product_end_clock
        .checked_add(quotient_count + modulus_count)
        .ok_or_else(|| invalid("remainder clock overflow"))?;
    let mut expected = vec![
        if rectangular { 133 } else { 128 },
        run,
        frame,
        start_clock,
        modulus_count,
        numerator_bank,
        quotient_bank,
        modulus_bank,
        remainder_bank,
        product_bank,
        end_clock,
    ];
    if rectangular {
        expected.push(quotient_count);
    }
    if cursor != expected {
        return Err(invalid("remainder full completion identity/clock mismatch"));
    }
    machine.close(
        &[product_request.clone(), request.clone()],
        &[cursor.clone()],
    )?;
    let (initial_memory, final_memory) = machine.endpoints();
    let remainder_digits = (0..modulus_count)
        .map(|index| machine.word(64 * remainder_bank + index).value)
        .collect();
    let component_visits = machine.visits();
    Ok(RemainderExecution {
        frames: machine.into_frames(),
        report: RemainderReport {
            product_request,
            request,
            completion: cursor,
            remainder_digits,
            initial_memory,
            final_memory,
            component_visits,
        },
    })
}

pub fn execute(
    program: &Program,
    names: &[String],
    job: RemainderJob,
) -> Result<RemainderExecution> {
    let memory = job.product.memory.clone();
    let product = wide_products::execute(program, names, job.product)?;
    certify(
        program,
        names,
        memory,
        product,
        job.numerator_bank,
        job.remainder_bank,
        false,
    )
}

pub fn execute_rectangular(
    program: &Program,
    names: &[String],
    job: RectRemainderJob,
) -> Result<RemainderExecution> {
    let memory = job.product.memory.clone();
    let product = wide_rect_products::execute(program, names, job.product)?;
    certify(
        program,
        names,
        memory,
        product,
        job.numerator_bank,
        job.remainder_bank,
        true,
    )
}

pub fn execute_rectangular_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<RemainderExecution> {
    execute_rectangular(program, names, serde_json::from_str(json)?)
}

pub fn execute_json(program: &Program, names: &[String], json: &str) -> Result<RemainderExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
