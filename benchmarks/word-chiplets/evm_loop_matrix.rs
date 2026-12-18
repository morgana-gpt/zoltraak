//! Balanced full-prover transport comparison on connected EVM execution.
#[path = "evm_loop_trace.rs"]
mod trace;
use rcs::{
    dsl::word::{self, Compiled, link},
    word_chiplets::protocol::WordProgram,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, time::Instant};

const MODES: [&str; 4] = ["direct_default", "direct_factored", "staged", "fused"];
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}
fn key(
    compiled: &[Compiled],
    counts: &[u32],
    trace: &trace::Trace,
    mode: &str,
) -> trace::Outcome<WordProgram> {
    let direct = link::program(compiled, counts, &trace.boundary)?;
    Ok(match mode {
        "direct_default" => direct,
        "direct_factored" => direct.with_factored_opening(),
        "staged" => direct.with_staged_native_bypass(),
        "fused" => direct.with_fused_frontier_secondary(),
        _ => return Err(format!("unknown transport {mode}").into()),
    })
}

fn main() -> trace::Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let arguments = std::env::args().collect::<Vec<_>>();
    if arguments.len() != 4 {
        return Err("usage: evm_loop_matrix CATALOGUE OUTPUT ITERATIONS".into());
    }
    let output = Path::new(&arguments[2]);
    std::fs::create_dir_all(output)?;
    let iterations: u32 = arguments[3].parse()?;
    let start = Instant::now();
    let source = std::fs::read_to_string(&arguments[1])?;
    let compiled = word::compile_library(&source, &BTreeMap::new())?;
    let compile_ms = ms(start);
    let mut rounds: Vec<Value> = vec![];
    let mut reference_inventory = None;
    for round in 0..=4 {
        let salt = 101 + round;
        let start = Instant::now();
        let witness = trace::generate(&compiled, iterations, salt)?;
        let witness_ms = ms(start);
        let counts = witness
            .frames
            .iter()
            .map(|frames| frames.len() as u32)
            .collect::<Vec<_>>();
        if reference_inventory.is_none() {
            reference_inventory = Some(
                compiled
                    .iter()
                    .zip(&counts)
                    .map(|(component, count)| {
                        json!({
                            "name":component.source().name,"visits":count,
                            "primary_words_per_visit":component.witness_words(),
                            "primary_words":component.witness_words()*(*count as usize),
                        })
                    })
                    .collect::<Vec<_>>(),
            );
        }
        let mut keys = vec![];
        let mut prepare = vec![];
        for mode in MODES {
            let start = Instant::now();
            keys.push(key(&compiled, &counts, &witness, mode)?);
            prepare.push(ms(start));
        }
        let mut samples = vec![];
        for position in 0..MODES.len() {
            let index = (position + if round == 0 { 0 } else { round as usize - 1 }) % MODES.len();
            let mode = MODES[index];
            let start = Instant::now();
            let (proof, profile) = keys[index].prove_profiled(&witness.frames)?;
            let prove_ms = ms(start);
            let start = Instant::now();
            assert!(keys[index].verify(&proof));
            let verify_ms = ms(start);
            let file = format!("round-{round}-{mode}.proof");
            std::fs::write(output.join(&file), &proof)?;
            samples.push(
                json!({"mode":mode,"position":position,"salt":salt,"warmup":round==0,
                "accepted":true,"prove_ms":prove_ms,"verify_ms":verify_ms,
                "key_prepare_ms":prepare[index],"proof_bytes":proof.len(),"proof_file":file,
                "profile":profile}),
            );
        }
        rounds.push(json!({"round":round,"salt":salt,"warmup":round==0,
            "witness_generation_ms":witness_ms,"opcode_visits":witness.opcode_visits,
            "gas_used":witness.gas_used,"opcode_counts":witness.opcode_counts,
            "bytecode_hex":witness.bytecode.iter().map(|byte|format!("{byte:02x}")).collect::<String>(),
            "final_result_little_endian_limbs":witness.final_result,"samples":samples}));
    }
    let mut summary = vec![];
    for mode in MODES {
        let samples = rounds
            .iter()
            .skip(1)
            .flat_map(|round| round["samples"].as_array().unwrap())
            .filter(|sample| sample["mode"] == mode)
            .collect::<Vec<_>>();
        assert_eq!(samples.len(), 4);
        let mut positions = samples
            .iter()
            .map(|sample| sample["position"].as_u64().unwrap())
            .collect::<Vec<_>>();
        positions.sort_unstable();
        assert_eq!(positions, [0, 1, 2, 3]);
        let stats = |field: &str| {
            let mut values = samples
                .iter()
                .map(|sample| sample[field].as_f64().unwrap())
                .collect::<Vec<_>>();
            values.sort_by(f64::total_cmp);
            json!({"median":(values[1]+values[2])/2.0,"min":values[0],"max":values[3],"all_sorted":values})
        };
        summary
            .push(json!({"mode":mode,"prove_ms":stats("prove_ms"),"verify_ms":stats("verify_ms")}));
    }
    let report = json!({"iterations":iterations,"compile_ms":compile_ms,"source_count":compiled.len(),
        "component_inventory":reference_inventory,"modes":MODES,"warmups_per_mode":1,"measurements_per_mode":4,
        "measured_order_balanced":true,"rounds":rounds,"summary":summary,
        "scope":"Connected direct-word EVM arithmetic/stack/control execution with explicit initial/final snapshots; no signed transaction, authenticated roots or old-RCS comparison.",
        "timing_scope":"Complete prove_profiled including packing, commitment/OOD, active local chiplets, both permutation lanes, transport and WHIR. Witness generation and source/key preparation are separate."});
    std::fs::write(
        output.join("report.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    println!(
        "{}",
        json!({"iterations":iterations,"summary":report["summary"]})
    );
    Ok(())
}
