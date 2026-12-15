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
            println!(
                "id,name,witness_words,boolean_rows,boolean_terms,native_rows,sends,receives,max_tuple_words"
            );
            for (id, (name, component)) in names.iter().zip(&program.source.components).enumerate()
            {
                let (constraints, native) = match &component.relation {
                    Relation::R1cs { constraints } => (Some(constraints), 0),
                    Relation::MixedR1cs {
                        constraints, rows, ..
                    } => (Some(constraints), rows.len()),
                    Relation::FieldR1cs { rows } => (None, rows.len()),
                    Relation::Keccak => (None, 0),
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
                println!(
                    "{id},{name},{},{boolean},{boolean_terms},{native},{},{},{tuple_words}",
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
