//! Compile Lean's explicit component circuits and run their witness kernels.
use rcs::description::Relation;
use std::{env, fs};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() < 2 {
        return Err(
            "usage: evm-components CIRCUITS.json describe | export OUT.json | run NAME WORD..."
                .into(),
        );
    }
    let json = fs::read_to_string(&args[0])?;
    let (program, names) = rcs::programs::evm::circuit::compile(&json, 0)?;
    match args[1].as_str() {
        "describe" if args.len() == 2 => {
            println!("id,name,witness_words,boolean_rows,native_rows,sends,receives");
            for (id, (name, component)) in names.iter().zip(&program.source.components).enumerate()
            {
                let (boolean, native) = match &component.relation {
                    Relation::R1cs { constraints } => (constraints.left.len(), 0),
                    Relation::MixedR1cs {
                        constraints, rows, ..
                    } => (constraints.left.len(), rows.len()),
                    Relation::FieldR1cs { rows } => (0, rows.len()),
                    Relation::Keccak => (0, 0),
                };
                println!(
                    "{id},{name},{},{boolean},{native},{},{}",
                    component.witness_words,
                    component.left.len(),
                    component.right.len()
                );
            }
        }
        "export" if args.len() == 3 => fs::write(&args[2], program.source.to_json()?)?,
        "run" if args.len() >= 3 => {
            let entry = names
                .iter()
                .position(|name| name == &args[2])
                .ok_or("unknown component")?;
            let input: Result<Vec<u64>, _> = args[3..].iter().map(|word| word.parse()).collect();
            let run = program.run(entry as u32, &input?, |_, _, _, _| {
                Err(rcs::Error::new(
                    rcs::ErrorPath::Witness,
                    rcs::ErrorType::MustNotHappen,
                    "unexpected witness advice",
                ))
            })?;
            rcs::programs::evm::validate::local_frames(&program.source, &run.frames)?;
            for word in run.outputs {
                println!("{word}");
            }
        }
        _ => return Err("invalid command or argument count".into()),
    }
    Ok(())
}
