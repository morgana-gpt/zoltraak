//! Time witness generation with the CPUs available to the process.
//! Trial zero warms up each case. File reads, JSON decoding and serial
//! comparisons are outside the timer. Use --check to compare every word
//! of each warm-up with a second, single-worker execution. Allow memory
//! for both witnesses. Only proof verification establishes block validity.
//!
//! WG1 includes WG0, the prelude and postlude, and the wait for replay.
//! WG0 includes signer recovery. WG2 is allocation plus writing.
use evm_block::{Input, block_gas, decode_witness, execute};
use std::{env, error::Error, fs, mem::size_of_val, num::NonZeroUsize, time::Instant};

#[path = "support/phases.rs"]
mod phases;

const NAMES: [&str; 10] = [
    "Witness seed",
    "WG1",
    "Witness state release",
    "WG2 allocation",
    "WG2 write",
    "Witness row release",
    "WG0",
    "Witness prelude",
    "Witness postlude",
    "WG0 signers",
];

fn images(w: &writer::Witness) -> [(&'static str, &[u64]); 9] {
    let v = &w.images;
    [
        ("witness", &v.witness),
        ("boolean A", &v.boolean[0]),
        ("boolean B", &v.boolean[1]),
        ("boolean C", &v.boolean[2]),
        ("field A", &v.field[0]),
        ("field B", &v.field[1]),
        ("field C", &v.field[2]),
        ("permutation left", &v.permutation[0]),
        ("permutation right", &v.permutation[1]),
    ]
}

fn check_serial(case: usize, got: &writer::Witness, input: Input) -> Result<(), Box<dyn Error>> {
    let serial = execute(input, 1)?;
    if got.components != serial.components {
        return Err(format!("case {case} differs in component counts or layout").into());
    }
    for ((name, a), (_, b)) in images(got).into_iter().zip(images(&serial)) {
        if a.len() != b.len() {
            return Err(format!("case {case} differs in {name} length").into());
        }
        if a != b {
            let i = a.iter().zip(b).position(|(x, y)| x != y).unwrap();
            return Err(format!("case {case} differs in {name} at word {i}").into());
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let usage = "expected [--check] TRIALS followed by one or more BLOCK.rlp WITNESS.json pairs";
    let mut args = env::args().skip(1).peekable();
    let check = args.next_if(|s| s == "--check").is_some();
    let trials: NonZeroUsize = args.next().ok_or(usage)?.parse()?;
    let mut cases = Vec::new();
    while let Some(block) = args.next() {
        let witness = args.next().ok_or(usage)?;
        cases.push((fs::read(block)?, fs::read(witness)?));
    }
    if cases.is_empty() {
        return Err(usage.into());
    }
    let workers = std::thread::available_parallelism()?.get();
    let timers = phases::install()?;
    println!(
        "case,trial,block_number,gas_used,transactions,workers,records,image_bytes,checked,witness_ms,{}",
        NAMES.join(",")
    );
    for trial in 0..=trials.get() {
        for (case, (block, witness)) in cases.iter().enumerate() {
            let decode = || -> Result<_, Box<dyn Error>> {
                Ok(Input::from_rlp(block, decode_witness(witness)?)?)
            };
            let input = decode()?;
            let transactions = input.transactions.len();
            let (number, gas) = block_gas(&input.header).ok_or("invalid block header")?;
            let start = Instant::now();
            let out = execute(input, workers)?;
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            let times = timers.take_ms();
            let checked = trial == 0 && check;
            if checked {
                check_serial(case, &out, decode()?)?;
                timers.take_ms();
            }
            let rows: usize = out.components.iter().map(|c| c.count).sum();
            let bytes: usize = images(&out)
                .iter()
                .map(|(_, words)| size_of_val(*words))
                .sum();
            print!(
                "{case},{trial},{number},{gas},{transactions},{workers},{rows},{bytes},{checked},{ms:.6}"
            );
            for t in times {
                print!(",{t:.6}");
            }
            println!();
        }
    }
    Ok(())
}
