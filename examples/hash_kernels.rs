//! Compile and inspect the SHA and RIPEMD compression families and their actual
//! matrices and complete call receipts. No host digest is part of the relation.
//! Usage: cargo run --release --no-default-features --example hash_kernels [CIRCUITS.json]
use rcs::{
    dsl::{Execution, Program, Request},
    programs::evm::{hash_words, ripemd, validate},
};
use serde_json::json;
use std::collections::BTreeMap;

fn program() -> rcs::Result<Program> {
    let mut definitions = hash_words::definitions(1);
    definitions.extend(hash_words::internal_definitions());
    Program::compile(
        0,
        definitions
            .into_iter()
            .map(|(_, definition)| definition)
            .collect(),
    )
}

fn initial_state() -> Vec<u64> {
    let words: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    words
        .chunks_exact(2)
        .map(|pair| u64::from(pair[0]) | (u64::from(pair[1]) << 32))
        .collect()
}

fn blocks(message: &[u8]) -> Vec<Vec<u64>> {
    let mut padded = message.to_vec();
    padded.push(0x80);
    padded.resize(padded.len() + (56 + 64 - padded.len() % 64) % 64, 0);
    padded.extend((8 * message.len() as u64).to_be_bytes());
    padded
        .chunks_exact(64)
        .map(|block| {
            block
                .chunks_exact(8)
                .map(|pair| {
                    u64::from(u32::from_be_bytes(pair[..4].try_into().unwrap()))
                        | (u64::from(u32::from_be_bytes(pair[4..].try_into().unwrap())) << 32)
                })
                .collect()
        })
        .collect()
}

fn digest(state: &[u64]) -> String {
    state
        .iter()
        .flat_map(|&word| [word as u32, (word >> 32) as u32])
        .map(|word| format!("{word:08x}"))
        .collect()
}

/// This is an exact multiset check on the tuples evaluated from the compiled
/// matrices, including the independently supplied public compression receipt.
fn receipts_balance(program: &Program, run: &Execution, arguments: &[u64]) -> rcs::Result<bool> {
    let messages = validate::word_messages(&program.source, &run.frames)?;
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    for tuple in messages.sends {
        *balance.entry(tuple).or_default() += 1;
    }
    for tuple in messages.receives {
        *balance.entry(tuple).or_default() -= 1;
    }
    let mut public_receipt = vec![0, 0];
    public_receipt.extend_from_slice(arguments);
    public_receipt.extend_from_slice(&run.outputs);
    *balance.entry(public_receipt).or_default() += 1;
    Ok(balance.values().all(|&multiplicity| multiplicity == 0))
}

fn malformed_receipt(program: &Program, arguments: &[u64], kind: &str) -> rcs::Result<()> {
    let mut changed = false;
    let run = program.run_with(0, arguments, |_, request, _, frames| {
        let Request::Call { target, arguments } = request else {
            unreachable!()
        };
        let target_matches = match kind {
            "schedule" => *target == 1,
            "constant" | "result" => *target == 2,
            _ => unreachable!(),
        };
        if changed || !target_matches {
            return Ok(None);
        }
        changed = true;
        // Re-execute a locally valid child on altered inputs, or return an
        // altered result while retaining its honest locally valid child frame.
        // Rejection must therefore come from the full caller/callee receipt.
        let mut inputs = arguments.clone();
        match kind {
            "constant" => inputs[8] ^= 1,
            "schedule" => inputs[0] ^= 1,
            "result" => (),
            _ => unreachable!(),
        }
        let mut child = program.run(*target, &inputs, |_, _, _, _| unreachable!())?;
        for (saved, produced) in frames.iter_mut().zip(child.frames) {
            saved.extend(produced);
        }
        if kind == "result" {
            child.outputs[0] ^= 1;
        }
        Ok(Some(child.outputs))
    })?;
    assert!(changed);
    validate::local_frames(&program.source, &run.frames)?;
    assert!(!receipts_balance(program, &run, arguments)?);
    Ok(())
}

fn costs(
    program: &Program,
    names: &[&str],
    visits_per_block: &[usize],
    public_receipt_words: usize,
) -> serde_json::Value {
    let mut static_rows = 0;
    let mut static_terms = 0;
    let mut dynamic_rows = 0;
    let mut dynamic_terms = 0;
    let mut dynamic_words = 0;
    let mut dynamic_port_words = 0;
    let costs: Vec<_> = program
        .source
        .components
        .iter()
        .enumerate()
        .map(|(id, component)| {
            let rows = component.local_r1cs().unwrap();
            let terms: usize = rows
                .left
                .iter()
                .chain(&rows.right)
                .chain(&rows.add)
                .map(|form| form.terms.len() + usize::from(form.constant))
                .sum();
            let port_words: usize = component
                .left
                .iter()
                .chain(&component.right)
                .map(Vec::len)
                .sum();
            static_rows += rows.left.len();
            static_terms += terms;
            dynamic_rows += visits_per_block[id] * rows.left.len();
            dynamic_terms += visits_per_block[id] * terms;
            dynamic_words += visits_per_block[id] * component.witness_words as usize;
            dynamic_port_words += visits_per_block[id] * port_words;
            json!({"id":id,"name":names[id],"witness_words":component.witness_words,
            "boolean_rows":rows.left.len(),"boolean_terms":terms,"port_words":port_words,
            "visits_per_block":visits_per_block[id]})
        })
        .collect();
    json!({
        "components":costs,"static_boolean_rows":static_rows,"static_boolean_terms":static_terms,
        "per_block":{"boolean_rows":dynamic_rows,"boolean_terms":dynamic_terms,
            "witness_words":dynamic_words,"component_visits":visits_per_block.iter().sum::<usize>(),
            "port_words_including_public_callee_receipt":dynamic_port_words,
            "internal_port_words_both_directions":dynamic_port_words-public_receipt_words}
    })
}

fn sha256_report() -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let program = program()?;
    let mut report = costs(
        &program,
        &["sha256_compress", "sha256_schedule16", "sha256_rounds8"],
        &[1, 3, 8],
        18,
    );
    // Expected digests are independent published/hashlib SHA values. The
    // circuit executes the padding blocks; the host expected value is only an
    // audit comparison, never a witness shortcut or an acceptance predicate.
    let fixtures: Vec<(Vec<u8>, &str)> = vec![
        (
            vec![],
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        ),
        (
            b"abc".to_vec(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            (0..55).collect(),
            "463eb28e72f82e0a96c0a4cc53690c571281131f672aa229e0d45ae59b598b59",
        ),
        (
            (0..56).collect(),
            "da2ae4d6b36748f2a318f23e7ab1dfdf45acdc9d049bd80e59de82a60895f562",
        ),
        (
            (0..64).collect(),
            "fdeab9acf3710362bd2658cdc9a29e8f9c757fcf9811603a8c447cd1d9151108",
        ),
        (
            (0..100).collect(),
            "bce0aff19cf5aa6a7469a30d61d04e4376e4bbf6381052ee9e7f33925c954d52",
        ),
        (
            (0..1016).map(|i| (i * 37 + 11) as u8).collect(),
            "5a79a24475cfeafc794876e0155038505dcfb78ba06154c3e6665e9a34f4527f",
        ),
    ];
    let mut results = Vec::new();
    for (message, expected) in fixtures {
        let mut state = initial_state();
        let padded = blocks(&message);
        let mut visits = vec![0usize; program.source.components.len()];
        for block in &padded {
            let mut arguments = state;
            arguments.extend_from_slice(block);
            let run = program.run(0, &arguments, |_, _, _, _| unreachable!())?;
            validate::local_frames(&program.source, &run.frames)?;
            assert!(receipts_balance(&program, &run, &arguments)?);
            for (count, frames) in visits.iter_mut().zip(&run.frames) {
                *count += frames.len();
            }
            state = run.outputs;
        }
        assert_eq!(digest(&state), expected);
        results.push(
            json!({"bytes":message.len(),"blocks":padded.len(),"digest":expected,"visits":visits}),
        );
    }
    let mut arguments = initial_state();
    arguments.extend_from_slice(&blocks(b"abc")[0]);
    for kind in ["constant", "schedule", "result"] {
        malformed_receipt(&program, &arguments, kind)?;
    }
    report["known_values"] = results.into();
    report["malformed_receipts_rejected"] = json!(["constant", "schedule", "result"]);
    Ok(report)
}

fn ripemd_blocks(message: &[u8]) -> Vec<Vec<u64>> {
    let mut padded = message.to_vec();
    padded.push(0x80);
    padded.resize(padded.len() + (56 + 64 - padded.len() % 64) % 64, 0);
    padded.extend((8 * message.len() as u64).to_le_bytes());
    padded
        .chunks_exact(64)
        .map(|block| {
            block
                .chunks_exact(8)
                .map(|pair| u64::from_le_bytes(pair.try_into().unwrap()))
                .collect()
        })
        .collect()
}

fn ripemd_initial() -> Vec<u64> {
    ripemd::RIPEMD160_INITIAL_STATE
        .chunks(2)
        .map(|pair| u64::from(pair[0]) | (u64::from(*pair.get(1).unwrap_or(&0)) << 32))
        .collect()
}

fn malformed_phase_receipt(program: &Program, arguments: &[u64], kind: &str) -> rcs::Result<()> {
    let mut changed = false;
    let run = program.run_with(0, arguments, |_, request, _, frames| {
        let Request::Call { target, arguments } = request else {
            unreachable!()
        };
        if changed || *target != 2 {
            return Ok(None);
        }
        changed = true;
        let mut inputs = arguments.clone();
        // Phase 1 and phase 2 have the same ABI but fix different constants,
        // message permutations and rotations. Calling the other valid body
        // still cannot match the wrapper's literal phase component ID.
        let actual_target = if kind == "phase_constants" {
            3
        } else {
            *target
        };
        match kind {
            "state" => inputs[0] ^= 1,
            "message" => inputs[5] ^= 1,
            "phase_constants" | "result" => (),
            _ => unreachable!(),
        }
        let mut child = program.run(actual_target, &inputs, |_, _, _, _| unreachable!())?;
        for (saved, produced) in frames.iter_mut().zip(child.frames) {
            saved.extend(produced);
        }
        if kind == "result" {
            child.outputs[0] ^= 1;
        }
        Ok(Some(child.outputs))
    })?;
    assert!(changed);
    validate::local_frames(&program.source, &run.frames)?;
    assert!(!receipts_balance(program, &run, arguments)?);
    Ok(())
}

fn ripemd160_report() -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let mut definitions = ripemd::definitions(1);
    definitions.extend(ripemd::internal_definitions());
    let names: Vec<_> = definitions.iter().map(|(name, _)| *name).collect();
    let program = Program::compile(
        0,
        definitions
            .into_iter()
            .map(|(_, definition)| definition)
            .collect(),
    )?;
    let mut report = costs(&program, &names, &[1; 6], 16);
    let fixtures: Vec<(Vec<u8>, &str)> = vec![
        (vec![], "9c1185a5c5e9fc54612808977ee8f548b2258d31"),
        (b"abc".to_vec(), "8eb208f7e05d987a9b044a8e98c6b087f15a0bfc"),
        (
            (0..55).collect(),
            "3c86963b3ff646a65ae42996e9664c747cc7e5e6",
        ),
        (
            (0..56).collect(),
            "ebdd79cfd4fd9949ef8089673d2620427f487cfb",
        ),
        (
            (0..64).collect(),
            "2581f5e9f957b44b0fa24d31996de47409dd1e0f",
        ),
        (
            (0..100).collect(),
            "8ae5d2e6b1f3a514257f2469b637454931844aeb",
        ),
        (
            (0..1016).map(|i| (i * 37 + 11) as u8).collect(),
            "09dcf9ffbea33f998e829e9e5cace35372ac80cf",
        ),
    ];
    let mut results = Vec::new();
    for (message, expected) in fixtures {
        let mut state = ripemd_initial();
        let padded = ripemd_blocks(&message);
        let mut visits = vec![0; names.len()];
        for block in &padded {
            let mut arguments = state;
            arguments.extend_from_slice(block);
            let run = program.run(0, &arguments, |_, _, _, _| unreachable!())?;
            validate::local_frames(&program.source, &run.frames)?;
            assert!(receipts_balance(&program, &run, &arguments)?);
            for (count, frames) in visits.iter_mut().zip(&run.frames) {
                *count += frames.len();
            }
            state = run.outputs;
        }
        let bytes: Vec<_> = state
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .take(20)
            .collect();
        let actual: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(actual, expected);
        results.push(
            json!({"bytes":message.len(),"blocks":padded.len(),"digest":actual,"visits":visits}),
        );
    }
    let mut arguments = ripemd_initial();
    arguments.extend_from_slice(&ripemd_blocks(b"abc")[0]);
    for kind in ["phase_constants", "state", "message", "result"] {
        malformed_phase_receipt(&program, &arguments, kind)?;
    }
    arguments[2] ^= 1 << 32;
    let run = program.run(0, &arguments, |_, _, _, _| unreachable!())?;
    assert!(validate::local_frames(&program.source, &run.frames).is_err());
    report["known_values"] = results.into();
    report["malformed_receipts_rejected"] =
        json!(["phase_constants", "state", "message", "result"]);
    report["noncanonical_initial_state_rejected"] = true.into();
    Ok(report)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut report = json!({
            "sha256":sha256_report()?, "ripemd160":ripemd160_report()?,
            "validation":"actual local matrices and complete receipt multiset; no proof generated"
    });
    if let Some(path) = std::env::args().nth(1) {
        report["library"] = library_report(&std::fs::read_to_string(path)?)?;
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn library_report(json_source: &str) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    use rcs::description::Relation;
    use rcs::programs::evm::{circuit, copy::MemoryWord, hash_precompiles};
    let (program, names) = circuit::compile(json_source, 0)?;
    let tuple_words = program
        .source
        .components
        .iter()
        .flat_map(|component| component.left.iter().chain(&component.right))
        .map(Vec::len)
        .max()
        .unwrap();
    let tuple_stride = tuple_words.next_power_of_two();
    let mut spans = Vec::new();
    for (id, component) in program.source.components.iter().enumerate() {
        let input_span = match component.relation {
            Relation::Keccak => 4096 + 1600,
            Relation::MixedR1cs { boolean_words, .. } => {
                boolean_words as usize * 64 + (component.witness_words - boolean_words) as usize
            }
            Relation::FieldR1cs { .. } | Relation::Mul256 => component.witness_words as usize,
            _ => component.witness_words as usize * 64,
        };
        let boolean_rows = component.local_r1cs().map_or(0, |rows| rows.left.len());
        let native_rows = match &component.relation {
            Relation::FieldR1cs { rows } | Relation::MixedR1cs { rows, .. } => rows.len(),
            _ => 0,
        };
        let output_span = boolean_rows
            .max(native_rows)
            .max(component.left.len().max(component.right.len()) * tuple_stride);
        spans.push((id, input_span, output_span, component.witness_words));
    }
    let input_max = spans.iter().map(|(_, input, _, _)| *input).max().unwrap();
    let output_max = spans.iter().map(|(_, _, output, _)| *output).max().unwrap();
    let frame_max = spans.iter().map(|(_, _, _, words)| *words).max().unwrap();
    let log = |span: usize| span.next_power_of_two().ilog2();
    let input_axis: Vec<_> = spans.iter().filter(|(_, input, _, _)| log(*input) == log(input_max))
        .map(|(id, input, _, words)| json!({"id":id,"name":names[*id],"input_span":input,"witness_words":words})).collect();
    let output_axis: Vec<_> = spans
        .iter()
        .filter(|(_, _, output, _)| log(*output) == log(output_max))
        .map(|(id, _, output, _)| json!({"id":id,"name":names[*id],"output_span":output}))
        .collect();
    let mut driver_values = Vec::new();
    for (address, expected) in [
        (
            2,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            3,
            "0000000000000000000000008eb208f7e05d987a9b044a8e98c6b087f15a0bfc",
        ),
    ] {
        let execution = hash_precompiles::execute(
            &program,
            &names,
            hash_precompiles::HashPrecompileJob {
                run: 1,
                frame: 2,
                clock: 1,
                gas: 100_000,
                address,
                source_namespace: 0,
                source_owner: 1,
                source_address: 0,
                byte_count: 3,
                descriptor_timestamp: 0,
                memory: vec![MemoryWord {
                    namespace: 0,
                    owner: 1,
                    index: 0,
                    timestamp: 0,
                    value: [0, 0, 0, 0x6162630000000000],
                }],
            },
        )?;
        let actual: String = execution
            .report
            .output
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(actual, expected);
        driver_values.push(json!({"address":address,"output":actual,"component_visits":execution.report.component_visits}));
    }
    Ok(
        json!({"components":names.len(),"tuple_words":tuple_words,"maximum_frame_words":frame_max,
        "input_bits":log(input_max),"output_bits":log(output_max),"input_max_span":input_max,
        "output_max_span":output_max,"input_axis_components":input_axis,"output_axis_components":output_axis,
        "hash_components":names.iter().enumerate().filter(|(_, name)| name.starts_with("sha256_") || name.starts_with("ripemd160_")).map(|(id, name)|json!({"id":id,"name":name})).collect::<Vec<_>>(),
        "integrated_driver_values":driver_values}),
    )
}
