//! Persistent, benchmark-only access to the maintained witness APIs.
//! Acceptance remains MessagePlan's actual matrix/permutation validation.
use rcs::programs::evm::{
    circuit, control::ExecutionControl, declarations, hash_slices, integers,
    message_plan, root_auxiliary, root_public, trie_accounts, validate,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::{self, BufRead, Write}};

/// Named scalar advice for the Python recipe. Actual stored frames/validation
/// retain the canonical nine-word packed control tuple.
fn advice_messages(messages: Vec<Vec<u64>>) -> Vec<Vec<u64>> {
    messages.into_iter().map(|tuple| {
        if tuple.len() == 9 && tuple.first() == Some(&2) {
            let control = ExecutionControl::from_tuple(&tuple).unwrap();
            vec![2, control.dispatch, control.run, control.clock, control.frame,
                control.code, control.pc, u64::from(control.gas),
                u64::from(control.height), control.code_size,
                u64::from(control.memory_words)]
        } else {
            tuple
        }
    }).collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source_path = std::env::args().nth(1).ok_or("SOURCE.json required")?;
    let (program, names) = circuit::compile(&std::fs::read_to_string(source_path)?, 0)?;
    println!("{}", json!({"ready": true, "components": names.len()}));
    io::stdout().flush()?;
    for line in io::stdin().lock().lines() {
        let command: Value = serde_json::from_str(&line?)?;
        let result = (|| -> Result<Value, Box<dyn std::error::Error>> {
            let operation = command["op"].as_str().ok_or("missing operation")?;
            if operation == "plan" {
                let plan: message_plan::MessagePlan = serde_json::from_slice(
                    &std::fs::read(command["path"].as_str().ok_or("plan path")?)?)?;
                let execution = message_plan::execute(&program, &names, plan)?;
                std::fs::write(command["witness_path"].as_str().ok_or("witness path")?,
                    serde_json::to_vec(&execution.witness)?)?;
                return Ok(serde_json::to_value(execution.report)?);
            }
            let job = serde_json::to_string(&command["job"])?;
            let (frames, outputs, report) = match operation {
                "run" => {
                    let name = command["name"].as_str().ok_or("component name")?;
                    let id = names.iter().position(|candidate| candidate == name)
                        .ok_or_else(|| format!("missing component {name}"))?;
                    let inputs: Vec<u64> = serde_json::from_value(command["args"].clone())?;
                    let execution = program.run(id as u32, &inputs,
                        |_, site, context, count| integers::witness_advice(site, context, count))?;
                    (execution.frames, execution.outputs, Value::Null)
                }
                "hash" => {
                    let execution = hash_slices::execute_json(&program, &names, &job)?;
                    (execution.frames, vec![], serde_json::to_value(execution.report)?)
                }
                "accounts" => {
                    let execution = trie_accounts::execute_json(&program, &names, &job)?;
                    (execution.frames, vec![], serde_json::to_value(execution.report)?)
                }
                "public" => {
                    let execution = root_public::execute_json(&program, &names, &job)?;
                    (execution.frames, vec![], serde_json::to_value(execution.report)?)
                }
                "auxiliary" => {
                    let execution = root_auxiliary::execute_json(&program, &names, &job)?;
                    (execution.frames, vec![], serde_json::to_value(execution.report)?)
                }
                "scratch" => {
                    let job: declarations::ScratchDeclarationJob = serde_json::from_value(command["job"].clone())?;
                    let execution = declarations::execute(&program, &names, &job)?;
                    (execution.frames, vec![], serde_json::to_value(execution.report)?)
                }
                _ => return Err(format!("unknown fixture operation {operation}").into()),
            };
            validate::local_frames(&program.source, &frames)?;
            let messages = validate::word_messages(&program.source, &frames)?;
            let visits: BTreeMap<_, _> = names.iter().zip(&frames)
                .filter(|(_, instances)| !instances.is_empty())
                .map(|(name, instances)| (name.clone(), instances.len())).collect();
            Ok(json!({"sends": advice_messages(messages.sends),
                "receives": advice_messages(messages.receives),
                "outputs": outputs, "report": report, "visits": visits}))
        })();
        match result {
            Ok(value) => println!("{}", value),
            Err(error) => println!("{}", json!({"error": error.to_string()})),
        }
        io::stdout().flush()?;
    }
    Ok(())
}
