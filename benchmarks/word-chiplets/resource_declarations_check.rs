//! Authenticate real opcode histories through the zero-initialized provider.
use rcs::dsl::word::{
    self, Compiled,
    link::{self, Boundary},
};
use serde_json::json;
use std::collections::BTreeMap;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

fn checked(source: &Compiled, input: &[u64]) -> rcs::Result<Vec<u64>> {
    source.generate(input).map(|run| run.frame)
}
fn accepted(
    sources: &[Compiled],
    counts: &[u32],
    boundary: &Boundary,
    frames: &[Vec<Vec<u64>>],
) -> Outcome<usize> {
    let program = link::program(sources, counts, boundary)?;
    let proof = program.prove(frames)?;
    assert!(program.verify(&proof));
    let mut extra = proof.clone();
    extra.push(0);
    assert!(!program.verify(&extra));
    Ok(proof.len())
}
fn rejected(
    sources: &[Compiled],
    counts: &[u32],
    boundary: &Boundary,
    frames: &[Vec<Vec<u64>>],
) -> Outcome<()> {
    let program = link::program(sources, counts, boundary)?;
    if let Ok(proof) = program.prove(frames) {
        assert!(!program.verify(&proof));
    }
    Ok(())
}
fn declaration_input(
    cursor: u64,
    limit: u64,
    clock: u64,
    namespace: u64,
    keys: &[u64],
    times: &[u64],
) -> Vec<u64> {
    let mut input = vec![3, 5, cursor, limit, clock, namespace];
    for (&key, &time) in keys.iter().zip(times) {
        input.extend([key, time, 0, 0, 0, 0]);
    }
    input
}
fn hot(gas: u64, height: u64) -> u64 {
    gas | height << 32
}
fn cell(space: u64, owner: u64, index: u64, time: u64, value: [u64; 4]) -> Vec<u64> {
    let mut tuple = vec![1, space, owner, index, time];
    tuple.extend(value);
    tuple
}
fn native_guards(declarations: &[Compiled]) -> Outcome<usize> {
    let mut cases = 0;
    let anchor = &declarations[0];
    for namespace in [0, 1, 2, 3, 4, 5, 11, 21, 256, 1u64 << 63, u64::MAX] {
        assert_eq!(
            anchor.evaluate(&[3, 5, 0, 16, 17, namespace])?.admitted,
            [0, 3, 4, 21].contains(&namespace)
        );
        cases += 1;
    }
    for (source, count) in [(&declarations[1], 1usize), (&declarations[2], 16usize)] {
        for base in [0, 1, u64::MAX - 64] {
            let keys = (0..count).map(|i| base + i as u64).collect::<Vec<_>>();
            let times = (0..count).map(|i| i as u64 % 5).collect::<Vec<_>>();
            for limit in [0, 1, 32, u64::MAX] {
                for cursor in [0, base, base + 1] {
                    for clock in [0, 10, u64::MAX] {
                        let expected = keys[0] >= cursor
                            && keys.iter().all(|&key| key < limit)
                            && times.iter().all(|&time| time <= clock);
                        let input = declaration_input(cursor, limit, clock, 3, &keys, &times);
                        assert_eq!(source.evaluate(&input)?.admitted, expected);
                        cases += 1;
                    }
                }
            }
        }
    }
    Ok(cases)
}

fn opcode_chain(all: &[Compiled], declarations: &[Compiled]) -> Outcome<serde_json::Value> {
    let find = |needle: &str| {
        all.iter()
            .find(|source| source.source().name.contains(needle))
            .cloned()
            .expect("opcode in catalogue")
    };
    let sources = vec![
        find("opcode_family_CODESIZE"),
        find("opcode_ADD_0x01_variant_1"),
        find("opcode_STOP_0x00_variant_1"),
        declarations[0].clone(),
        declarations[1].clone(),
    ];
    let code = [0, 0, 0, 0x5f5f5f5f01010100u64];
    let mut times = [0u64; 4];
    let mut code_time = 0;
    let mut push_frames = vec![];
    for step in 0..4usize {
        let input = sources[0]
            .source()
            .inputs
            .iter()
            .map(|input| match input.name.as_str() {
                "run" => 3,
                "frame" => 5,
                "code" => 7,
                "clock" => 10 + step as u64,
                "pc" => 1 + step as u64,
                "hot" => hot(100 - 2 * step as u64, step as u64),
                "code_size" => 8,
                "source_opcode" => 0x5f,
                "destination_time" => times[step],
                "code_time" => code_time,
                name if name.starts_with("code_word_") => {
                    code[name.rsplit('_').next().unwrap().parse::<usize>().unwrap()]
                }
                name if name.starts_with("stack_destination_") => 0,
                name => panic!("unexpected PUSH0 input {name}"),
            })
            .collect::<Vec<_>>();
        let run = sources[0].generate(&input)?;
        assert_eq!(run.outputs, vec![0; 4]);
        times[step] = 10 + step as u64;
        code_time = 10 + step as u64;
        push_frames.push(run.frame);
    }
    let mut add_frames = vec![];
    for step in 0..3usize {
        let height = 4 - step;
        let input = sources[1]
            .source()
            .inputs
            .iter()
            .map(|input| match input.name.as_str() {
                "run" => 3,
                "frame" => 5,
                "code" => 7,
                "clock" => 14 + step as u64,
                "pc" => 5 + step as u64,
                "hot" => hot(92 - 3 * step as u64, height as u64),
                "code_size" => 8,
                "top_time" => times[height - 1],
                "lower_time" => times[height - 2],
                "code_time" => code_time,
                name if name.starts_with("code_word_") => {
                    code[name.rsplit('_').next().unwrap().parse::<usize>().unwrap()]
                }
                name if name.starts_with("stack_top_") || name.starts_with("stack_lower_") => 0,
                name => panic!("unexpected ADD input {name}"),
            })
            .collect::<Vec<_>>();
        let run = sources[1].generate(&input)?;
        assert_eq!(run.outputs, vec![0; 4]);
        times[height - 1] = 14 + step as u64;
        times[height - 2] = 14 + step as u64;
        code_time = 14 + step as u64;
        add_frames.push(run.frame);
    }
    let stop_input = sources[2]
        .source()
        .inputs
        .iter()
        .map(|input| match input.name.as_str() {
            "run" => 3,
            "frame" => 5,
            "code" => 7,
            "clock" => 17,
            "pc" => 8,
            "hot" => hot(83, 1),
            "code_size" => 8,
            name => panic!("unexpected STOP input {name}"),
        })
        .collect::<Vec<_>>();
    let declaration_inputs = (0..4usize)
        .map(|i| declaration_input(i as u64, 4, 17, 3, &[i as u64], &[times[i]]))
        .collect::<Vec<_>>();
    let frames = vec![
        push_frames,
        add_frames,
        vec![checked(&sources[2], &stop_input)?],
        vec![checked(&sources[3], &[3, 5, 4, 4, 17, 3])?],
        declaration_inputs
            .iter()
            .map(|input| checked(&sources[4], input))
            .collect::<rcs::Result<Vec<_>>>()?,
    ];
    let mut boundary = Boundary::default();
    boundary.resources.sends = vec![
        vec![2, 0x5f, 3, 10, 5, 7, 1, hot(100, 0), 8],
        vec![5, 3, 3, 5, 4, 17],
        cell(5, 7, 0, 0, code),
    ];
    boundary.resources.receives = vec![vec![16, 3, 5, 17, 0, 83, 0, 0, 0], cell(5, 7, 0, 16, code)];
    let counts = [4, 3, 1, 1, 4];
    let bytes = accepted(&sources, &counts, &boundary, &frames)?;
    // Duplicate a declared key while keeping that individual source relation
    // valid: the owned cursor/history multiset must reject it.
    let mut duplicate = frames.clone();
    duplicate[4][1] = checked(
        &sources[4],
        &declaration_input(0, 4, 17, 3, &[0], &[times[0]]),
    )?;
    assert!(sources[4].check_native_relations(&duplicate[4][1])?);
    rejected(&sources, &counts, &boundary, &duplicate)?;
    let mut changed = frames.clone();
    changed[4][0][8] = 1;
    assert!(sources[4].check_native_relations(&changed[4][0])?);
    rejected(&sources, &counts, &boundary, &changed)?;
    let mut missing = frames.clone();
    missing[4].pop();
    rejected(&sources, &[4, 3, 1, 1, 3], &boundary, &missing)?;
    Ok(
        json!({"proof_bytes":bytes,"opcodes":["PUSH0","PUSH0","PUSH0","PUSH0","ADD","ADD","ADD","STOP"],
        "initial_gas":100,"final_gas":83,"initial_stack_height":0,"final_stack_height":1,
        "public_initial_tuples":3,"public_final_tuples":2,"external_stack_endpoints":0,
        "private_declared_keys":4,"wrong_linked_proofs_rejected":3}),
    )
}

fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 3 {
        return Err("DECLARATIONS_JSON OPCODE_CATALOGUE_JSON OUTPUT_JSON".into());
    }
    let declarations =
        word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    assert_eq!(declarations.len(), 3);
    let all = word::compile_library(&std::fs::read_to_string(&args[1])?, &BTreeMap::new())?;
    let native_cases = native_guards(&declarations)?;
    let chain = opcode_chain(&all, &declarations)?;
    let keys = (0..16u64).collect::<Vec<_>>();
    let batch = declaration_input(0, 16, 17, 0, &keys, &[0; 16]);
    let sources = vec![declarations[0].clone(), declarations[2].clone()];
    let frames = vec![
        vec![checked(&sources[0], &[3, 5, 16, 16, 17, 0])?],
        vec![checked(&sources[1], &batch)?],
    ];
    let mut boundary = Boundary::default();
    boundary.resources.sends = vec![vec![5, 0, 3, 5, 16, 17]];
    let untouched_bytes = accepted(&sources, &[1, 1], &boundary, &frames)?;
    let report = json!({"scope":"direct scratch declaration provider plus linked real opcode histories; not full resource-frame/KV/transaction integration",
        "native_guard_cases":native_cases,"complete_linked_proofs_accepted":2,"malformed_linked_proofs_rejected":3,
        "trailing_proofs_rejected":2,"opcode_chain":chain,"sixteen_untouched_keys_proof_bytes":untouched_bytes,
        "layouts":declarations.iter().map(|source|json!({"name":source.source().name,"physical_words":source.witness_words(),
            "chiplet_calls":source.chiplets().len(),"sends":source.sends().len(),"receives":source.receives().len()})).collect::<Vec<_>>()});
    std::fs::write(&args[2], serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
