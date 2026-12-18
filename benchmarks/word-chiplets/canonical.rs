//! Direct schema-v2 source generation and local arithmetic protocol integration.
//! Resource/call tuples remain metadata in this local-source harness.
use rcs::{dsl::word, word_chiplets::protocol::WordProgram};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn input(name: &str, index: u64) -> u64 {
    match name {
        "run" => 3,
        "frame" => 5,
        "code" => 7,
        "clock" => index + 10,
        "pc" => index & 31,
        "hot" => 1_000_000 | ((2 + index % 8) << 32) | (31 << 43),
        "code_size" => 4096,
        "top_time" => 1,
        "lower_time" => 2,
        "code_time" => 3,
        "gas" => 1_000_000,
        "old_extent" => index / 4,
        "input_word" => (index + 1).wrapping_mul(0x9e3779b97f4a7c15),
        "shift_amount" => index & 63,
        "offset_0" => 64 * index + 1,
        "count_0" => 32 + index % 31,
        n if n.starts_with("offset_") || n.starts_with("count_") => 0,
        n if n.starts_with("code_word_") => {
            let limb: u32 = n.rsplit('_').next().unwrap().parse().unwrap();
            (index + 17)
                .wrapping_mul(0x9e3779b97f4a7c15)
                .rotate_left(11 * limb)
        }
        n if n.starts_with("stack_top_") || n.starts_with("stack_lower_") => {
            let limb: u64 = n.rsplit('_').next().unwrap().parse().unwrap();
            (index + 31 + 17 * limb).wrapping_mul(if n.starts_with("stack_top_") {
                0xd1b54a32d192ed03
            } else {
                0x9e3779b97f4a7c15
            })
        }
        _ => panic!("unrecognized canonical source input: {name}"),
    }
}

pub fn run(source_json: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let mut descriptions: Vec<Value> = serde_json::from_str(source_json)?;
    let expression = |name: &str| json!({"constant":0,"terms":[{"register":name,"coefficient":1}]});
    for direction in ["left", "right"] {
        descriptions.push(json!({"schemaVersion":2,"name":format!("word_shift_{direction}"),
            "inputs":[{"name":"input_word","role":"Word to shift"},{"name":"shift_amount","role":"Checked shift amount below 64"}],
            "instructions":[{"results":[{"name":"shifted_word","role":"Shift result"},{"name":"shift_mask","role":"Mask used by the shift"},{"name":"selected_bits","role":"Conjunction before field scaling"}],
                "operation":{"shift64":{"value":expression("input_word"),"amount":expression("shift_amount"),"direction":direction}}}],
            "assertions":[],"outputs":[{"name":"result","role":"Shifted word","value":expression("shifted_word")}],
            "sends":[],"receives":[],"calls":[],"returns":[]}));
    }
    let sources = word::compile_library(&serde_json::to_string(&descriptions)?, &BTreeMap::new())?;
    let mut cases = Vec::new();
    for source in sources {
        let frames: Vec<_> = (0..65u64)
            .map(|index| {
                let inputs = source
                    .source()
                    .inputs
                    .iter()
                    .map(|word| input(&word.name, index))
                    .collect::<Vec<_>>();
                source.generate(&inputs).map(|run| run.frame)
            })
            .collect::<rcs::Result<_>>()?;
        let program = WordProgram::new(vec![source.images()?], vec![65])?;
        let (proof, profile) = program.prove_profiled(&[frames.clone()])?;
        assert!(
            program.verify(&proof),
            "canonical local arithmetic rejected: {}",
            source.source().name
        );
        let trace_words = source.source_trace(&frames[0])?.len();
        assert_eq!(
            trace_words,
            source.source().inputs.len()
                + source
                    .source()
                    .instructions
                    .iter()
                    .map(|instruction| instruction.results.len())
                    .sum::<usize>()
        );
        assert!(source.source_trace(&frames[0][1..]).is_err());
        let mut internal_carry_checks = 0;
        for word in source
            .layout()
            .iter()
            .filter(|word| word.auxiliary_kind == Some(word::AuxiliaryKind::DiscardedCarry))
        {
            let mut upper = frames.clone();
            upper[0][word.column as usize] ^= 1u64 << 63;
            assert_eq!(
                source.source_trace(&upper[0])?,
                source.source_trace(&frames[0])?
            );
            let proof = program.prove(&[upper])?;
            assert!(
                program.verify(&proof),
                "unused carry upper bit was constrained"
            );
            let mut lower = frames.clone();
            lower[0][word.column as usize] ^= 1;
            if let Ok(proof) = program.prove(&[lower]) {
                assert!(!program.verify(&proof), "wrong internal carry accepted");
            }
            internal_carry_checks += 1;
        }
        // A message-only source has no local result relation. Changing an
        // input may produce another valid message until its resource bus is
        // linked, so only mutate an explicitly computed result here.
        let computed_result = source
            .source()
            .instructions
            .iter()
            .rev()
            .flat_map(|instruction| instruction.results.iter().rev())
            .next();
        if let Some(result) = computed_result {
            let column = source
                .layout()
                .iter()
                .find(|word| word.name.as_deref() == Some(result.name.as_str()))
                .expect("computed result has a physical word")
                .column as usize;
            let mut wrong = frames;
            wrong[0][column] ^= 1;
            if let Ok(proof) = program.prove(&[wrong]) {
                assert!(!program.verify(&proof), "changed canonical result accepted");
            }
        }
        cases.push(json!({"source":source.source().name,"count":65,
            "primary_words_per_visit":source.witness_words(),
            "source_trace_words_per_visit":trace_words,"internal_carry_checks":internal_carry_checks,
            "computed_result_control":computed_result.is_some(),
            "chiplet_calls_per_visit":source.chiplets().len(),
            "sends":source.sends().len(),"receives":source.receives().len(),
            "proof_bytes":proof.len(),"profile":profile}));
    }
    Ok(
        json!({"scope":"direct canonical word-DSL generation plus local arithmetic/WHIR; resource and call matching and the admitted EVM statement are not included",
        "verified_cases":cases}),
    )
}
