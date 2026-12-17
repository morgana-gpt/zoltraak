//! Compile Lean's explicit component circuits and run their witness kernels.
mod catalogue;

use rcs::description::Relation;
use std::{env, fs};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() == 2 && args[0] == "normalize-message" {
        let normalized =
            rcs::programs::evm::admitted_message::normalize_json(&fs::read_to_string(&args[1])?)?;
        println!("{}", normalized.report_json()?);
        return Ok(());
    }
    if args.len() < 2 {
        return Err(
            "usage: evm-components normalize-message JOB.json; or evm-components CIRCUITS.json describe | describe-opcodes | describe-unused | export OUT.json | run NAME WORD... | ports NAME WORD... | copy JOB.json | scratch-declarations JOB.json | hash JOB.json | exp-job JOB.json | message-witness JOB.json | replay-message PLAN.json WITNESS.json [PLAN.json WITNESS.json ...] | modexp JOB.json | blake2 JOB.json | hash-precompile JOB.json | node-hash JOB.json | node-hash-open JOB.json | trie-node JOB.json | trie-node-open JOB.json | trie-leaf JOB.json | trie-leaf-open JOB.json | trie-shared-branch-open JOB.json | trie-branch-pair-open JOB.json | trie-storage JOB.json | trie-accounts JOB.json | root-public JOB.json | root-auxiliary JOB.json"
                .into(),
        );
    }
    let json = fs::read_to_string(&args[0])?;
    let (program, names) = rcs::programs::evm::circuit::compile(&json, 0)?;
    match args[1].as_str() {
        "describe" | "describe-opcodes" | "describe-unused" if args.len() == 2 => {
            let expand_opcodes = args[1] != "describe";
            let unused_helpers = catalogue::unused_pure_helpers(&json)?;
            println!(
                "{},witness_words,boolean_rows,boolean_terms,native_rows,sends,receives,max_tuple_words,port_words",
                if expand_opcodes {
                    "id,kind,name,opcode_mnemonic,opcode_hex,review_status"
                } else {
                    "id,name,review_status"
                }
            );
            for (id, (name, component)) in names.iter().zip(&program.source.components).enumerate()
            {
                let unused_helper = unused_helpers.contains(&id);
                if expand_opcodes && unused_helper != (args[1] == "describe-unused") {
                    continue;
                }
                let review_status = if unused_helper {
                    "unused_pure_helper"
                } else {
                    "review"
                };
                let (constraints, native) = match &component.relation {
                    Relation::R1cs { constraints } => (Some(constraints), 0),
                    Relation::MixedR1cs {
                        constraints, rows, ..
                    } => (Some(constraints), rows.len()),
                    Relation::FieldR1cs { rows } => (None, rows.len()),
                    Relation::Keccak => (None, 0),
                    Relation::Mul256 => (None, 0),
                };
                let boolean = constraints.map_or(0, |rows| rows.left.len());
                let boolean_terms: usize = constraints.map_or(0, |rows| {
                    rows.left
                        .iter()
                        .chain(&rows.right)
                        .chain(&rows.add)
                        .map(|form| form.terms.len() + usize::from(form.constant))
                        .sum()
                });
                let tuple_words = component
                    .left
                    .iter()
                    .chain(&component.right)
                    .map(Vec::len)
                    .max()
                    .unwrap_or(0);
                let port_words: usize = component
                    .left
                    .iter()
                    .chain(&component.right)
                    .map(Vec::len)
                    .sum();
                let costs = format!(
                    "{},{boolean},{boolean_terms},{native},{},{},{tuple_words},{port_words}",
                    component.witness_words,
                    component.left.len(),
                    component.right.len()
                );
                if expand_opcodes {
                    for alias in catalogue::expand(name)? {
                        println!(
                            "{id},{},{},{},{},{review_status},{costs}",
                            alias.kind, alias.name, alias.mnemonic, alias.opcode_hex
                        );
                    }
                } else {
                    println!("{id},{name},{review_status},{costs}");
                }
            }
        }
        "export" if args.len() == 3 => fs::write(&args[2], program.source.to_json()?)?,
        "replay-message" if args.len() >= 4 && args.len() % 2 == 0 => {
            for paths in args[2..].chunks_exact(2) {
                let plan = serde_json::from_reader(std::io::BufReader::new(fs::File::open(&paths[0])?))?;
                let execution = rcs::programs::evm::message_plan::execute(&program, &names, plan)?;
                let mut output = std::io::BufWriter::new(fs::File::create(&paths[1])?);
                serde_json::to_writer(&mut output, &execution.witness)?;
                output.flush()?;
                println!("{}", execution.report.report_json()?);
            }
        }
        "message-witness" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let report =
                rcs::programs::evm::message_witness::validate_json(&program, &names, &job)?;
            println!("{}", report.report_json()?);
        }
        "copy" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution = rcs::programs::evm::copy::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "scratch-declarations" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution = rcs::programs::evm::declarations::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "hash" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution = rcs::programs::evm::hash_slices::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "exp-job" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::exponentiation::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "modexp" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::modexp_engine::execute_json(&program, &names, &job)?;
            println!("{}", serde_json::to_string_pretty(&execution.report)?);
        }
        "blake2" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::blake2_driver::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "hash-precompile" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::hash_precompiles::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "node-hash" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution = rcs::programs::evm::node_hash::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "node-hash-open" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::node_hash::execute_open_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "trie-node" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution = rcs::programs::evm::trie_nodes::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "trie-node-open" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::trie_nodes::execute_open_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "trie-shared-branch-open" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::trie_shared::execute_open_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "root-public" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution = rcs::programs::evm::root_public::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "root-auxiliary" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::root_auxiliary::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "trie-accounts" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::trie_accounts::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "trie-storage" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution = rcs::programs::evm::trie_storage::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "trie-branch-pair-open" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::trie_branch_pair::execute_open_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "trie-leaf" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution = rcs::programs::evm::trie_leaf::execute_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "trie-leaf-open" if args.len() == 3 => {
            let job = fs::read_to_string(&args[2])?;
            let execution =
                rcs::programs::evm::trie_leaf::execute_open_json(&program, &names, &job)?;
            println!("{}", execution.report_json()?);
        }
        "run" | "ports" if args.len() >= 3 => {
            let entry = names
                .iter()
                .position(|name| name == &args[2])
                .ok_or("unknown component")?;
            let input: Result<Vec<u64>, _> = args[3..].iter().map(|word| word.parse()).collect();
            let run = program.run(entry as u32, &input?, |_, site, context, count| {
                rcs::programs::evm::integers::witness_advice(site, context, count)
            })?;
            rcs::programs::evm::validate::local_frames(&program.source, &run.frames)?;
            if args[1] == "ports" {
                let messages =
                    rcs::programs::evm::validate::word_messages(&program.source, &run.frames)?;
                for tuple in messages.sends {
                    println!("send {tuple:?}");
                }
                for tuple in messages.receives {
                    println!("receive {tuple:?}");
                }
            } else {
                for word in run.outputs {
                    println!("{word}");
                }
            }
        }
        _ => return Err("invalid command or argument count".into()),
    }
    Ok(())
}
