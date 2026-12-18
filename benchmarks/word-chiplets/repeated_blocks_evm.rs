//! Matched connected EVM proofs for repeated blocks and existing dyadic modes.
#[path = "evm_loop_trace.rs"]
mod trace;
use rcs::{
    dsl::word::{self, Compiled, link},
    word_chiplets::{
        primary::PrimaryLayout,
        protocol::{KECCAK_F_BE, WordProgram},
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path, time::Instant};

const MODES: [&str; 4] = [
    "direct_default",
    "direct_factored",
    "staged",
    "repeated_blocks",
];
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}
fn key(
    compiled: &[Compiled],
    counts: &[u32],
    boundary: &link::Boundary,
    mode: &str,
) -> trace::Outcome<WordProgram> {
    let direct = link::program(compiled, counts, boundary)?;
    Ok(match mode {
        "direct_default" => direct,
        "direct_factored" => direct.with_factored_opening(),
        "staged" => direct.with_staged_native_bypass(),
        "repeated_blocks" => direct.with_repeated_blocks()?,
        _ => return Err(format!("unknown transport {mode}").into()),
    })
}

fn frame_digest(frames: &trace::Frames) -> String {
    let mut hash = Sha256::new();
    hash.update((frames.len() as u64).to_le_bytes());
    for component in frames {
        hash.update((component.len() as u64).to_le_bytes());
        for frame in component {
            hash.update((frame.len() as u64).to_le_bytes());
            for word in frame {
                hash.update(word.to_le_bytes());
            }
        }
    }
    format!("{:x}", hash.finalize())
}

fn negative_controls(
    compiled: &[Compiled],
    counts: &[u32],
    witness: &trace::Trace,
    mode: &str,
    output: &Path,
) -> trace::Outcome<Vec<Value>> {
    let mut cases = vec![];
    let mut frames = witness.frames.clone();
    let (component, visit) = witness.first_add;
    let column = compiled[component]
        .layout()
        .iter()
        .find(|word| word.name.as_deref() == Some("arithmetic_result_0"))
        .unwrap()
        .column as usize;
    frames[component][visit][column] ^= 1;
    cases.push(("wrong_add", frames, witness.boundary.clone()));
    let mut boundary = witness.boundary.clone();
    boundary
        .resources
        .receives
        .iter_mut()
        .find(|tuple| tuple[0] == 1 && tuple[1] == 3 && tuple[3] == 0)
        .unwrap()[5] ^= 1;
    cases.push(("wrong_final_output", witness.frames.clone(), boundary));
    let mut frames = witness.frames.clone();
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
    frames[jump][0][column] ^= 1;
    cases.push(("wrong_branch", frames, witness.boundary.clone()));
    let mut results = vec![];
    for (reason, frames, boundary) in cases {
        let program = key(compiled, counts, &boundary, mode)?;
        match program.prove(&frames) {
            Ok(proof) => {
                assert!(!program.verify(&proof), "accepted {reason} under {mode}");
                let file = format!("false-{mode}-{reason}.proof");
                std::fs::write(output.join(&file), &proof)?;
                results.push(json!({"mode":mode,"reason":reason,"generated_false_proof":true,
                    "rejected":true,"proof_file":file,"proof_bytes":proof.len()}));
            }
            Err(error) => results.push(json!({"mode":mode,"reason":reason,
                "generated_false_proof":false,"rejected_before_proof":true,"error":format!("{error:?}")})),
        }
    }
    Ok(results)
}

fn main() -> trace::Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let arguments = std::env::args().collect::<Vec<_>>();
    if arguments.len() != 4 {
        return Err("usage: repeated_blocks_evm CATALOGUE OUTPUT ITERATIONS".into());
    }
    let output = Path::new(&arguments[2]);
    std::fs::create_dir_all(output)?;
    let iterations: u32 = arguments[3].parse()?;
    let start = Instant::now();
    let source = std::fs::read_to_string(&arguments[1])?;
    let compiled = word::compile_library(&source, &BTreeMap::new())?;
    let compile_ms = ms(start);
    assert_eq!(
        compiled.len(),
        379,
        "this experiment requires the complete current catalogue"
    );
    let be_sources = compiled
        .iter()
        .enumerate()
        .filter(|(_, source)| {
            source
                .chiplets()
                .iter()
                .any(|call| call.signature.builtin_id() == KECCAK_F_BE)
        })
        .map(|(index, source)| (index, source.source().name.clone()))
        .collect::<Vec<_>>();
    assert!(
        !be_sources.is_empty(),
        "the declared zero-visit BE family must remain in the program"
    );
    let mut rounds: Vec<Value> = vec![];
    let mut diagnostics = vec![];
    let mut controls = vec![];
    let mut reference_inventory: Option<Vec<Value>> = None;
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
        for &(index, _) in &be_sources {
            assert_eq!(counts[index], 0);
        }
        let frames_sha256 = frame_digest(&witness.frames);
        let boundary_bytes = serde_json::to_vec(&witness.boundary)?;
        let boundary_sha256 = format!("{:x}", Sha256::digest(&boundary_bytes));
        let boundary_file = format!("round-{round}-boundary.json");
        std::fs::write(output.join(&boundary_file), &boundary_bytes)?;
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
                            "chiplets_per_visit":component.chiplets().iter().map(|call|
                                json!({"id":call.signature.builtin_id().0,"ports":call.signature.ports()}))
                                .collect::<Vec<_>>(),
                        })
                    })
                    .collect::<Vec<_>>(),
            );
        }
        let mut keys = vec![];
        let mut prepare = vec![];
        for mode in MODES {
            let start = Instant::now();
            keys.push(key(&compiled, &counts, &witness.boundary, mode)?);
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
            if index == 0 || index == 3 {
                let other = if index == 0 { 3 } else { 0 };
                assert!(!keys[other].verify(&proof), "wrong layout key");
            }
            let verify_ms = ms(start);
            let mut trailing = proof.clone();
            trailing.push(0);
            assert!(!keys[index].verify(&trailing));
            let file = format!("round-{round}-{mode}.proof");
            std::fs::write(output.join(&file), &proof)?;
            samples.push(
                json!({"mode":mode,"position":position,"salt":salt,"warmup":round==0,
                "accepted":true,"prove_ms":prove_ms,"verify_ms":verify_ms,
                "key_prepare_ms":prepare[index],"proof_bytes":proof.len(),"proof_file":file,
                "profile":profile}),
            );
        }
        if round == 4 {
            for (index, mode) in MODES.iter().enumerate() {
                let plain = keys[index].prove(&witness.frames)?;
                let file = format!("round-{round}-{mode}.proof");
                assert_eq!(
                    plain,
                    std::fs::read(output.join(&file))?,
                    "profiling changed the proof stream"
                );
                diagnostics.push(
                    json!({"mode":mode,"salt":salt,"plain_profiled_byte_identical":true,
                    "proof_file":file}),
                );
            }
            for mode in MODES {
                controls.extend(negative_controls(
                    &compiled, &counts, &witness, mode, output,
                )?);
            }
        }
        rounds.push(json!({"round":round,"salt":salt,"warmup":round==0,
            "witness_generation_ms":witness_ms,"opcode_visits":witness.opcode_visits,
            "frames_sha256":frames_sha256,"boundary_sha256":boundary_sha256,"boundary_file":boundary_file,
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
    let reference_counts = reference_inventory
        .as_ref()
        .unwrap()
        .iter()
        .map(|entry| entry["visits"].as_u64().unwrap() as u32)
        .collect::<Vec<_>>();
    let widths = compiled
        .iter()
        .map(|source| source.witness_words() as u32)
        .collect::<Vec<_>>();
    let primary = PrimaryLayout::compile(&widths, &reference_counts)?;
    let report = json!({"iterations":iterations,"compile_ms":compile_ms,"source_count":compiled.len(),
        "component_inventory":reference_inventory,"modes":MODES,"warmups_per_mode":1,"measurements_per_mode":4,
        "native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),"allocator":"System",
        "declared_zero_visit_be_sources":be_sources,"baseline_primary_tiles":primary.tiles().len(),
        "repeated_verifier_time":"deliberately linear; no succinctness claim","wrong_layout_key_rejections":10,
        "diagnostics":diagnostics,"negative_controls":controls,
        "measured_order_balanced":true,"rounds":rounds,"summary":summary,
        "scope":"Connected EVM arithmetic/stack/control execution; same frames and boundaries, repeated blocks versus three dyadic modes. No signed transaction, authenticated roots or old-RCS comparison.",
        "timing_scope":"Complete prove_profiled including packing, commitment/OOD, active local chiplets, both permutation lanes, the selected linking protocol and WHIR. Witness generation and source/key preparation are separate."});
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
