//! Complete proofs of explicit callable receipts and a direct ADD/STOP chain.
use rcs::{
    dsl::word::{
        self,
        link::{self, Boundary, PublicCall},
    },
    word_chiplets::protocol::WordProgram,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type AnyResult<T> = Result<T, Box<dyn std::error::Error>>;
fn expression(name: &str) -> Value {
    json!({"constant":0,"terms":[{"register":name,"coefficient":1}]})
}
fn named(name: &str) -> Value {
    json!({"name":name,"role":name})
}
fn helper(name: &str, extra_advice: bool) -> Value {
    let mut inputs = vec![named("left"), named("right"), named("advice")];
    if extra_advice {
        inputs.push(named("other_advice"));
    }
    json!({"schemaVersion":2,"name":name,"inputs":inputs,
        "instructions":[{"results":[named("sum")],"operation":{"add64":{
            "left":expression("left"),"right":expression("right"),"carryOut":false}}}],
        "assertions":[],"outputs":[],"sends":[],"receives":[],"calls":[],
        "callable":{"name":"checked_add","arguments":[expression("left"),expression("right")]},
        "returns":[expression("sum")]})
}
fn caller() -> Value {
    json!({"schemaVersion":2,"name":"caller","inputs":[named("left"),named("right"),named("claimed_sum"),named("advice")],
        "instructions":[],"assertions":[],"outputs":[],"sends":[],"receives":[],
        "callable":{"name":"root","arguments":[expression("left"),expression("right")]},
        "calls":[{"callee":"checked_add","arguments":[expression("left"),expression("right")],"results":[expression("claimed_sum")]}],
        "returns":[expression("claimed_sum")]})
}
fn accepted(program: &WordProgram, frames: &[Vec<Vec<u64>>]) -> AnyResult<usize> {
    let proof = program.prove(frames)?;
    assert!(program.verify(&proof), "valid linked DSL proof rejected");
    Ok(proof.len())
}
fn rejected(program: &WordProgram, frames: &[Vec<Vec<u64>>]) -> AnyResult<()> {
    if let Ok(proof) = program.prove(frames) {
        assert!(!program.verify(&proof), "invalid linked DSL proof accepted");
    }
    Ok(())
}

fn call_receipts() -> AnyResult<Value> {
    let descriptions = vec![
        caller(),
        helper("add_conformation_a", false),
        helper("add_conformation_b", true),
    ];
    let sources = word::compile_library(&serde_json::to_string(&descriptions)?, &BTreeMap::new())?;
    let boundary = Boundary {
        calls: (0..3u64)
            .map(|index| PublicCall {
                callee: "root".into(),
                arguments: vec![11 + index, 29 + index],
                results: vec![40 + 2 * index],
            })
            .collect(),
        ..Boundary::default()
    };
    let counts = [3, 1, 2];
    let program = link::program(&sources, &counts, &boundary)?;
    let frames = vec![
        (0..3u64)
            .map(|index| {
                sources[0]
                    .generate(&[11 + index, 29 + index, 40 + 2 * index, 97 + index])
                    .map(|run| run.frame)
            })
            .collect::<rcs::Result<Vec<_>>>()?,
        vec![sources[1].generate(&[11, 29, 71])?.frame],
        (1..3u64)
            .map(|index| {
                sources[2]
                    .generate(&[11 + index, 29 + index, 117 + index, 907 + index])
                    .map(|run| run.frame)
            })
            .collect::<rcs::Result<Vec<_>>>()?,
    ];
    let bytes = accepted(&program, &frames)?;
    let mut advice = frames.clone();
    advice[1][0][2] ^= u64::MAX;
    advice[2][0][3] ^= u64::MAX;
    accepted(&program, &advice)?;
    let mut wrong = frames.clone();
    wrong[1][0] = sources[1].generate(&[12, 29, 71])?.frame;
    assert!(sources[1].check_native_relations(&wrong[1][0])?);
    rejected(&program, &wrong)?;
    // All local source relations remain valid, but the public root now claims
    // an answer different from the callee's checked arithmetic result.
    let mut wrong_boundary = boundary.clone();
    wrong_boundary.calls[0].results[0] ^= 1;
    let wrong_program = link::program(&sources, &counts, &wrong_boundary)?;
    let mut wrong = frames.clone();
    wrong[0][0][2] ^= 1;
    assert!(sources[0].check_native_relations(&wrong[0][0])?);
    rejected(&wrong_program, &wrong)?;
    let missing = link::program(&sources, &[3, 0, 2], &boundary)?;
    rejected(&missing, &[frames[0].clone(), vec![], frames[2].clone()])?;
    // Neither compile_library's external signature nor a zero visit count is
    // an authenticated private producer.
    let unresolved = word::compile_library(
        &serde_json::to_string(&vec![caller()])?,
        &BTreeMap::from([("checked_add".into(), (2, 1))]),
    )?;
    assert!(link::program(&unresolved, &[0], &Boundary::default()).is_err());
    let mut ambiguous = descriptions;
    ambiguous[2]["returns"] = json!([]);
    assert!(word::compile_library(&serde_json::to_string(&ambiguous)?, &BTreeMap::new()).is_err());
    Ok(
        json!({"accepted_full_proofs":2,"rejected_full_proofs":3,"rejected_invalid_directories":2,
        "private_advice_can_vary":true,"caller_visits":3,"callee_conformation_visits":[1,2],"proof_bytes":bytes}),
    )
}

fn hot(gas: u64, height: u64) -> u64 {
    gas | height << 32
}
fn control(dispatch: u64, clock: u64, pc: u64, gas: u64, height: u64) -> Vec<u64> {
    vec![2, dispatch, 3, clock, 5, 7, pc, hot(gas, height), 4]
}
fn cell(space: u64, owner: u64, index: u64, clock: u64, value: [u64; 4]) -> Vec<u64> {
    let mut fields = vec![1, space, owner, index, clock];
    fields.extend(value);
    fields
}

fn opcode_chain(source_json: &str) -> AnyResult<Value> {
    let all = word::compile_library(source_json, &BTreeMap::new())?;
    let find = |name: &str| {
        all.iter()
            .find(|source| source.source().name == name)
            .cloned()
            .expect("direct source in export")
    };
    let sources = vec![
        find("opcode_ADD_0x01_variant_1"),
        find("opcode_STOP_0x00_variant_1"),
    ];
    let code = [0, 0, 0, 0x0101010000000000u64];
    let mut stack = [1u64, 2, 3, 4];
    let mut times = [0u64; 4];
    let mut code_time = 0;
    let mut add_frames = vec![];
    for step in 0..3usize {
        let height = 4 - step;
        let inputs = sources[0]
            .source()
            .inputs
            .iter()
            .map(|input| match input.name.as_str() {
                "run" => 3,
                "frame" => 5,
                "code" => 7,
                "clock" => 10 + step as u64,
                "pc" => 1 + step as u64,
                "hot" => hot(100 - 3 * step as u64, height as u64),
                "code_size" => 4,
                "top_time" => times[height - 1],
                "lower_time" => times[height - 2],
                "code_time" => code_time,
                name if name.starts_with("code_word_") => {
                    code[name.rsplit('_').next().unwrap().parse::<usize>().unwrap()]
                }
                "stack_top_0" => stack[height - 1],
                "stack_lower_0" => stack[height - 2],
                name if name.starts_with("stack_top_") || name.starts_with("stack_lower_") => 0,
                name => panic!("unexpected ADD source input {name}"),
            })
            .collect::<Vec<_>>();
        let generated = sources[0].generate(&inputs)?;
        stack[height - 2] += stack[height - 1];
        assert_eq!(generated.outputs, vec![stack[height - 2], 0, 0, 0]);
        times[height - 1] = 10 + step as u64;
        times[height - 2] = 10 + step as u64;
        code_time = 10 + step as u64;
        add_frames.push(generated.frame);
    }
    assert_eq!(stack, [10, 9, 7, 4]);
    let stop_inputs = sources[1]
        .source()
        .inputs
        .iter()
        .map(|input| match input.name.as_str() {
            "run" => 3,
            "frame" => 5,
            "code" => 7,
            "clock" => 13,
            "pc" => 4,
            "hot" => hot(91, 1),
            "code_size" => 4,
            name => panic!("unexpected STOP input {name}"),
        })
        .collect::<Vec<_>>();
    let stop = sources[1].generate(&stop_inputs)?.frame;
    let frames = vec![add_frames, vec![stop]];
    let mut boundary = Boundary::default();
    boundary.resources.sends.push(control(1, 10, 1, 100, 4));
    for index in 0..4 {
        boundary
            .resources
            .sends
            .push(cell(3, 5, index as u64, 0, [1 + index as u64, 0, 0, 0]));
        boundary.resources.receives.push(cell(
            3,
            5,
            index as u64,
            times[index],
            [stack[index], 0, 0, 0],
        ));
    }
    boundary.resources.sends.push(cell(5, 7, 0, 0, code));
    boundary.resources.receives.push(cell(5, 7, 0, 12, code));
    boundary
        .resources
        .receives
        .push(vec![16, 3, 5, 13, 0, 91, 0, 0, 0]);
    let program = link::program(&sources, &[3, 1], &boundary)?;
    let bytes = accepted(&program, &frames)?;
    let mut wrong = frames.clone();
    let mut first_inputs = frames[0][0][..sources[0].source().inputs.len()].to_vec();
    let top_column = sources[0]
        .source()
        .inputs
        .iter()
        .position(|input| input.name == "stack_top_0")
        .unwrap();
    first_inputs[top_column] = 5;
    wrong[0][0] = sources[0].generate(&first_inputs)?.frame;
    assert!(sources[0].check_native_relations(&wrong[0][0])?);
    rejected(&program, &wrong)?;
    let mut wrong_final = boundary.clone();
    wrong_final.resources.receives[0][5] ^= 1;
    let wrong_statement = link::program(&sources, &[3, 1], &wrong_final)?;
    rejected(&wrong_statement, &frames)?;
    let missing = link::program(&sources, &[2, 1], &boundary)?;
    rejected(&missing, &[frames[0][..2].to_vec(), frames[1].clone()])?;
    Ok(
        json!({"accepted_full_proofs":1,"rejected_full_proofs":3,"proof_bytes":bytes,
        "opcodes":["ADD","ADD","ADD","STOP"],"initial_gas":100,"final_gas":91,
        "initial_stack":[1,2,3,4],"final_active_stack":[10],"public_initial_tuples":6,"public_final_tuples":6,
        "internal_control_and_stack_code_histories_matched":true}),
    )
}

pub fn run(source_json: &str) -> AnyResult<Value> {
    Ok(
        json!({"scope":"complete local arithmetic plus linked DSL resource/call tuples and WHIR; explicit public fragment boundaries, no transaction/world-state or termination theorem",
        "call_receipts":call_receipts()?,"opcode_chain":opcode_chain(source_json)?}),
    )
}
