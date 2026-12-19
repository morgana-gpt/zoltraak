//! Complete actual initialized EXP103 + saved104 with the existing arithmetic
//! coordinator and real resume kernel. No opcode/math interpreter or RAM hint.
use crate::{Error, ErrorPath, ErrorType, Result};
use crate::{
    dsl::Program,
    programs::evm::{control::ExecutionControl, exponentiation, validate},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn require(ok: bool, reason: &'static str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            reason,
        ))
    }
}
fn unique(rows: &[Vec<u64>], flag: u64) -> Result<Vec<u64>> {
    let selected: Vec<_> = rows
        .iter()
        .filter(|row| row.first() == Some(&flag))
        .collect();
    require(selected.len() == 1, "EXP phase packet is not unique")?;
    Ok(selected[0].clone())
}
pub struct ExpFragment {
    pub steps: Vec<Value>,
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: Value,
}

pub fn execute(
    program: &Program,
    names: &[String],
    request: &[u64],
    pending: &[u64],
) -> Result<ExpFragment> {
    require(
        request.len() == 18
            && request[0] == 103
            && request[4] == 0
            && request[9..13] == [1, 0, 0, 0]
            && request[17] == 0
            && pending.len() == 12
            && pending[0] == 104
            && request[1..4] == pending[1..4]
            && request[3] != 0
            && Some(pending[5]) == request[3].checked_add(1)
            && pending[7] <= u64::from(u32::MAX)
            && (1..=1024).contains(&pending[8])
            && pending[10] < 1 << 21
            && (pending[11] <= 255 || pending[11] == 65536),
        "EXP needs actual initialized103 and matching saved104 widths/identity",
    )?;
    let job = exponentiation::ExponentiationJob {
        run: request[1],
        frame: request[2],
        ticket: request[3],
        base: request[13..17].try_into().unwrap(),
        exponent: request[5..9].try_into().unwrap(),
    };
    let job_value = serde_json::to_value(&job)?;
    let arithmetic = exponentiation::execute(program, names, job)?;
    require(
        arithmetic.report.request == request
            && arithmetic.report.completion.len() == 8
            && arithmetic.report.completion[..4] == [106, request[1], request[2], request[3]],
        "EXP arithmetic coordinator did not consume/complete the actual request",
    )?;
    let name = "helper_EXP_0x0A_resume";
    let ids: Vec<_> = names
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate.as_str() == name)
        .map(|(id, _)| id)
        .collect();
    require(ids.len() == 1, "EXP resume source is missing/ambiguous")?;
    let mut inputs = pending[1..].to_vec();
    inputs.extend(arithmetic.report.result);
    require(inputs.len() == 15, "EXP resume raw ABI differs")?;
    let resume = program.run(ids[0] as u32, &inputs, |_, _, _, _| {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "unexpected EXP resume advice",
        ))
    })?;
    validate::local_frames(&program.source, &resume.frames)?;
    let messages = validate::word_messages(&program.source, &resume.frames)?;
    require(
        unique(&messages.receives, 104)? == pending
            && unique(&messages.receives, 106)? == arithmetic.report.completion,
        "EXP resume did not consume exact saved/result packets",
    )?;
    let control = ExecutionControl {
        dispatch: pending[11],
        run: pending[1],
        clock: pending[5],
        frame: pending[2],
        code: pending[4],
        pc: pending[6],
        gas: pending[7] as u32,
        height: pending[8] as u16,
        code_size: pending[9],
        memory_words: pending[10] as u32,
    }
    .to_tuple()?;
    let mut result_row = vec![1, 3, pending[2], pending[8] - 1, request[3]];
    result_row.extend(arithmetic.report.result);
    require(
        messages.sends.len() == 2
            && unique(&messages.sends, 2)? == control
            && messages.sends.iter().any(|row| *row == result_row),
        "EXP resume emitted a different hot/result-stack transition",
    )?;
    let mut frames = arithmetic.frames;
    require(
        frames.len() == resume.frames.len(),
        "EXP physical frame table differs",
    )?;
    for (saved, produced) in frames.iter_mut().zip(resume.frames) {
        saved.extend(produced);
    }
    let all = validate::word_messages(&program.source, &frames)?;
    let mut delta = BTreeMap::<Vec<u64>, i64>::new();
    for (rows, sign) in [(&all.sends, 1), (&all.receives, -1)] {
        for row in rows
            .iter()
            .filter(|row| matches!(row.first(), Some(103 | 104 | 105 | 106)))
        {
            *delta.entry(row.clone()).or_default() += sign;
        }
    }
    *delta.entry(request.to_vec()).or_default() += 1;
    *delta.entry(pending.to_vec()).or_default() += 1;
    require(
        delta.values().all(|value| *value == 0),
        "EXP private arithmetic/saved phase failed closure",
    )?;
    let report = json!({"request":request,"pending":pending,"arithmetic":arithmetic.report,
        "resume_control":control,"result_stack":result_row,
        "scope":"actual initialized EXP arithmetic and source resume; caller must combine entry and apply strict resources once"});
    let steps = vec![
        json!({"replacement_key":null,"operation":{"kind":"exponentiation","job":job_value}}),
        json!({"replacement_key":null,"operation":{"kind":"kernel","component":name,"inputs":inputs}}),
    ];
    Ok(ExpFragment {
        steps,
        frames,
        report,
    })
}
