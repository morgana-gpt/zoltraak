//! Full linked proofs for actual direct-word EVM loop execution.
#[path = "evm_loop_trace.rs"]
mod trace;
use rcs::dsl::word::{self, Compiled, link};
use serde_json::json;
use std::{collections::BTreeMap, path::Path, time::Instant};

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn main() -> trace::Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let arguments = std::env::args().collect::<Vec<_>>();
    if arguments.len() < 6 {
        return Err(
            "usage: evm_loop CATALOGUE OUTPUT ITERATIONS SALT direct|staged [trace-only|controls]"
                .into(),
        );
    }
    let output = Path::new(&arguments[2]);
    std::fs::create_dir_all(output)?;
    let iterations: u32 = arguments[3].parse()?;
    let salt: u64 = arguments[4].parse()?;
    let mode = &arguments[5];
    let extra = arguments.get(6).map(String::as_str);
    let start = Instant::now();
    let sources = std::fs::read_to_string(&arguments[1])?;
    let compiled = word::compile_library(&sources, &BTreeMap::new())?;
    let compile_ms = ms(start);
    let start = Instant::now();
    let witness = trace::generate(&compiled, iterations, salt)?;
    let witness_ms = ms(start);
    let counts = witness
        .frames
        .iter()
        .map(|frames| frames.len() as u32)
        .collect::<Vec<_>>();
    let inventory = compiled.iter().zip(&counts).map(|(component, count)| json!({
        "name":component.source().name,"visits":count,"primary_words_per_visit":component.witness_words(),
        "primary_words":component.witness_words()*(*count as usize),
    })).collect::<Vec<_>>();
    let mut result = json!({
        "scope":"Actual arithmetic/stack/PUSH/JUMPI EVM loop with fixed public initial/final resource snapshots; transaction/signature/state/code authentication and root frame admission are external.",
        "iterations":iterations,"salt":salt,"mode":mode,"opcode_visits":witness.opcode_visits,"gas_used":witness.gas_used,
        "opcode_counts":witness.opcode_counts,"final_result_little_endian_limbs":witness.final_result,
        "bytecode_hex":witness.bytecode.iter().map(|byte|format!("{byte:02x}")).collect::<String>(),
        "compile_ms":compile_ms,"witness_generation_ms":witness_ms,"component_inventory":inventory,
        "source_count":compiled.len(),"live_components":counts.iter().filter(|&&count|count!=0).count(),
        "initial_boundary_tuples":witness.boundary.resources.sends.len(),"final_boundary_tuples":witness.boundary.resources.receives.len(),
    });
    if extra == Some("trace-only") {
        result["trace_checked"] = json!(true);
    } else {
        let start = Instant::now();
        let direct = link::program(&compiled, &counts, &witness.boundary)?;
        let program = match mode.as_str() {
            "direct" => direct,
            "staged" => direct.with_staged_native_bypass(),
            #[cfg(has_fused)]
            "fused" => direct.with_fused_frontier_secondary(),
            _ => return Err(format!("unsupported transport mode {mode}").into()),
        };
        result["key_prepare_ms"] = json!(ms(start));
        let start = Instant::now();
        let (proof, profile) = program.prove_profiled(&witness.frames)?;
        result["prove_ms"] = json!(ms(start));
        let start = Instant::now();
        assert!(program.verify(&proof));
        result["verify_ms"] = json!(ms(start));
        result["proof_bytes"] = json!(proof.len());
        result["accepted"] = json!(true);
        result["profile"] = serde_json::to_value(profile)?;
        std::fs::write(output.join("execution.proof"), &proof)?;
        if extra == Some("controls") {
            let mut controls = vec![];
            let mut bad = witness.frames.clone();
            let (component, visit) = witness.first_add;
            let column = compiled[component]
                .layout()
                .iter()
                .find(|word| word.name.as_deref() == Some("arithmetic_result_0"))
                .unwrap()
                .column as usize;
            bad[component][visit][column] ^= 1;
            controls.push(reject(
                "changed ADD result",
                &compiled,
                &counts,
                &bad,
                &witness.boundary,
                mode,
            )?);
            let mut bad_boundary = witness.boundary.clone();
            let final_result = bad_boundary
                .resources
                .receives
                .iter_mut()
                .find(|tuple| tuple[0] == 1 && tuple[1] == 3 && tuple[3] == 0)
                .unwrap();
            final_result[5] ^= 1;
            controls.push(reject(
                "changed public final accumulator",
                &compiled,
                &counts,
                &witness.frames,
                &bad_boundary,
                mode,
            )?);
            let mut bad = witness.frames.clone();
            let jump = compiled
                .iter()
                .position(|component| component.source().name == "opcode_JUMPI_0x57_variant_1")
                .unwrap();
            let column = compiled[jump]
                .layout()
                .iter()
                .find(|word| word.name.as_deref() == Some("condition_zero"))
                .unwrap()
                .column as usize;
            bad[jump][0][column] ^= 1;
            controls.push(reject(
                "changed JUMPI taken flag",
                &compiled,
                &counts,
                &bad,
                &witness.boundary,
                mode,
            )?);
            result["negative_controls"] = json!(controls);
        }
    }
    std::fs::write(
        output.join("report.json"),
        serde_json::to_string_pretty(&result)? + "\n",
    )?;
    println!(
        "{}",
        json!({"iterations":iterations,"mode":mode,"opcode_visits":witness.opcode_visits,
        "gas_used":witness.gas_used,"prove_ms":result.get("prove_ms"),"verify_ms":result.get("verify_ms"),
        "trace_only":extra==Some("trace-only")})
    );
    Ok(())
}

fn reject(
    label: &str,
    compiled: &[Compiled],
    counts: &[u32],
    frames: &trace::Frames,
    boundary: &link::Boundary,
    mode: &str,
) -> trace::Outcome<serde_json::Value> {
    let direct = link::program(compiled, counts, boundary)?;
    let key = match mode {
        "direct" => direct,
        "staged" => direct.with_staged_native_bypass(),
        #[cfg(has_fused)]
        "fused" => direct.with_fused_frontier_secondary(),
        _ => return Err(format!("unsupported negative-control mode {mode}").into()),
    };
    match key.prove(frames) {
        Ok(proof) => {
            assert!(!key.verify(&proof), "accepted false EVM execution: {label}");
            Ok(
                json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len()}),
            )
        }
        Err(error) => Ok(
            json!({"label":label,"generated_false_proof":false,"rejected_before_proof":true,"error":format!("{error:?}")}),
        ),
    }
}
