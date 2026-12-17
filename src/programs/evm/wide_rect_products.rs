//! Rectangular full products using actual native product frames and RAM histories.
use super::{
    copy::MemoryWord,
    wide_products::{Coordinator, ProductExecution, ProductReport},
};
use crate::{Error, ErrorPath, Result, dsl::Program};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RectProductJob {
    pub run: u64,
    pub frame: u64,
    pub clock: u64,
    pub digits_a: u64,
    pub digits_b: u64,
    pub bank_a: u64,
    pub bank_b: u64,
    pub bank_out: u64,
    pub memory: Vec<MemoryWord>,
}
fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}
pub fn execute(
    program: &Program,
    names: &[String],
    job: RectProductJob,
) -> Result<ProductExecution> {
    if job.clock == 0
        || !(1..=32).contains(&job.digits_a)
        || !(1..=32).contains(&job.digits_b)
        || job.bank_a > 7
        || job.bank_b > 7
        || job.bank_out > 7
        || job.bank_a == job.bank_b
        || job.bank_out == job.bank_a
        || job.bank_out == job.bank_b
    {
        return Err(invalid("invalid rectangular product domain"));
    }
    let request = vec![
        129,
        job.run,
        job.frame,
        job.clock,
        job.digits_a,
        job.digits_b,
        job.bank_a,
        job.bank_b,
        job.bank_out,
    ];
    let output_count = job.digits_a + job.digits_b;
    let mut machine = Coordinator::start_product(
        program,
        names,
        job.frame,
        job.memory,
        64 * job.bank_out,
        64 * job.bank_out + output_count,
    )?;
    let mut cursor = machine.invoke("wide_rect_begin", &request[1..])?;
    let steps = job.digits_a * job.digits_b + output_count;
    for _ in 0..steps {
        if cursor.len() != 14 || cursor[0] != 130 {
            return Err(invalid("rectangular product cursor shape"));
        }
        let packed = cursor[13];
        let column = packed >> 18 & 63;
        let term = packed >> 24 & 63;
        let end = packed >> 30 & 63;
        let mut inputs = cursor[1..].to_vec();
        let component;
        if term <= end {
            let other = column
                .checked_sub(term)
                .ok_or_else(|| invalid("negative rectangular product term"))?;
            let a = machine.word(64 * job.bank_a + term);
            let b = machine.word(64 * job.bank_b + other);
            let mut arguments = a.value.to_vec();
            arguments.extend(b.value);
            let product = machine.cache_product(arguments)?;
            inputs.extend(a.value);
            inputs.extend(b.value);
            inputs.extend([a.timestamp, b.timestamp]);
            inputs.extend(product);
            component = "wide_rect_term";
        } else {
            let previous = machine.word(64 * job.bank_out + column);
            inputs.extend(previous.value);
            inputs.push(previous.timestamp);
            component = if column == output_count - 1 {
                "wide_rect_finish"
            } else {
                "wide_rect_column"
            };
        }
        cursor = machine.invoke(component, &inputs)?;
    }
    let end_clock = job
        .clock
        .checked_add(steps)
        .ok_or_else(|| invalid("rectangular product clock overflow"))?;
    if cursor
        != [
            131,
            job.run,
            job.frame,
            job.clock,
            job.digits_a,
            job.digits_b,
            job.bank_a,
            job.bank_b,
            job.bank_out,
            end_clock,
        ]
    {
        return Err(invalid("rectangular product completion identity mismatch"));
    }
    machine.close(&[request.clone()], &[cursor.clone()])?;
    let output_digits = (0..output_count)
        .map(|index| machine.word(64 * job.bank_out + index).value)
        .collect();
    let (initial_memory, final_memory) = machine.endpoints();
    let component_visits = machine.visits();
    Ok(ProductExecution {
        frames: machine.into_frames(),
        report: ProductReport {
            request,
            completion: cursor,
            output_digits,
            initial_memory,
            final_memory,
            component_visits,
        },
    })
}
pub fn execute_json(program: &Program, names: &[String], json: &str) -> Result<ProductExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
