//! Compile and inspect the SHA compression family, then evaluate its actual
//! matrices and complete call receipts. No host digest is part of the relation.
//! Usage: cargo run --release --no-default-features --example hash_kernels
use rcs::{
    dsl::{Execution, Program, Request},
    programs::evm::{hash_words, validate},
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let program = program()?;
    let names = ["sha256_compress", "sha256_schedule16", "sha256_rounds8"];
    let visits_per_block = [1usize, 3, 8];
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
        let mut visits = vec![0usize; names.len()];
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
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "components":costs,"static_boolean_rows":static_rows,"static_boolean_terms":static_terms,
            "per_block":{"boolean_rows":dynamic_rows,"boolean_terms":dynamic_terms,
                "witness_words":dynamic_words,"component_visits":visits_per_block.iter().sum::<usize>(),
                "port_words_including_public_callee_receipt":dynamic_port_words,
                "internal_port_words_both_directions":dynamic_port_words-18},
            "known_values":results,"malformed_receipts_rejected":["constant","schedule","result"],
            "validation":"actual local matrices and complete receipt multiset; no proof generated"
        }))?
    );
    Ok(())
}
