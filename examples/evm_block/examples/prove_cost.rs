//! Replay verified blocks with one resident key. Trial zero warms up each
//! case. The pipeline includes fresh witness generation through verification.
//! File reads, input decoding and proof serialization are outside the timer.
//! Use --witness-workers N to set the witness pool size without limiting
//! the other proof stages. It defaults to the available parallelism.
//! Pass --image-cache-bytes N to retain at most N bytes
//! of verified WG2 output across all cases, independently of prover scratch.
//! The optional image_cache_bytes column measures storage after each call.
//! Use a saved proof or "-" to compare later trials with the warm-up.
//! Use --mainnet DIR [--max-ram-gib N] [--reverse] for the pinned Osaka inputs.
//! The RAM budget selects blocks before loading witnesses or building a key.
//! The shell launcher also enforces an address space limit for each process.
//! Timers in the output are inclusive milliseconds and can overlap.
//! Block witness includes WG1, WG2 allocation and write, seed, releases and
//! worker overhead. Sum allocation and write to get the WG2 time.
//! With transaction replay, WG1 includes the prelude, WG0, postlude and
//! the wait for outstanding replays. WG0 includes parallel signer discovery.
//! These nested intervals overlap replay and must not be added to WG1.
//! Block to proof ends before verification and includes statement setup.
//! For disjoint IOP timings, subtract Common rounds inside Keccak base
//! from the packed base and add the paired Keccak prefix. Boolean includes
//! preparation, projection, rounds and normalization. Add product rounds
//! to product preparation, which already includes the upper tree. Add
//! field rounds to field setup. Mul256 to binary is the nested BitZ IOP.
//! Set EVM_BLOCK_CAPTURE_DIR to a new directory to save stats.json and
//! proofs/<case>.json for the verified warm-ups, outside the timed region.
use evm_block::{BlockProof, Input, Key, block_gas, decode_witness};
use std::{env, error::Error, fs, io::Write, num::NonZeroUsize, path::PathBuf, time::Instant};

#[path = "support/mainnet.rs"]
mod mainnet;
#[path = "support/phases.rs"]
mod phases;

const NAMES: [&str; 36] = [
    "Block witness",
    "Block packing",
    "Block prover",
    "Block verification",
    "Tiled commitment",
    "Mul256 reduction",
    "Prove GKR",
    "Tiled paired Keccak rounds 11 through 1",
    "Tiled common quadratic layer",
    "Common component RS64 projection",
    "Tiled product preparation",
    "Common RS64 component normalization",
    "Tiled universal contraction",
    "Initial tiling",
    "Tiled PCS opening",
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
    "Block to proof",
    "Tiled scatter and linear maps",
    "Mul256 to binary",
    "Tiled upper product tree",
    "Tiled packed Keccak base with R1CS",
    "Common rounds inside Keccak base",
    "Common Boolean preparation",
    "Common Boolean rounds",
    "Common product rounds",
    "Common field setup",
    "Common field rounds",
];

struct Case {
    parent: [u8; 32],
    child: [u8; 32],
    block: Vec<u8>,
    witness: Vec<u8>,
    expected: Option<Vec<u8>>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let usage = concat!(
        "expected TRIALS fresh|reuse [--witness-workers N] [--image-cache-bytes N] ",
        "followed by --mainnet DIR [--max-ram-gib N] [--reverse] or one or more groups of ",
        "PARENT CHILD BLOCK.rlp WITNESS.json PROOF.json|-"
    );
    let mut args = env::args().skip(1).peekable();
    let trials: NonZeroUsize = args.next().ok_or(usage)?.parse()?;
    let mut workspace = match args.next().as_deref() {
        Some("fresh") => None,
        Some("reuse") => Some(rcs::ProverWorkspace::default()),
        _ => return Err(usage.into()),
    };
    let workers = if args.next_if(|s| s == "--witness-workers").is_some() {
        args.next().ok_or(usage)?.parse::<NonZeroUsize>()?.get()
    } else {
        std::thread::available_parallelism()?.get()
    };
    let mut cache = if args.next_if(|s| s == "--image-cache-bytes").is_some() {
        Some(evm_block::ImageCache::new(
            args.next().ok_or(usage)?.parse()?,
        ))
    } else {
        None
    };
    let mut cases = Vec::new();
    if args.next_if(|s| s == "--mainnet").is_some() {
        let dir = PathBuf::from(args.next().ok_or(usage)?);
        let mut reverse = false;
        let mut budget = None;
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--reverse" if !reverse => reverse = true,
                "--max-ram-gib" if budget.is_none() => {
                    budget = Some(args.next().ok_or(usage)?.parse::<NonZeroUsize>()?.get());
                }
                _ => return Err(usage.into()),
            }
        }
        if budget.is_some() && (workspace.is_some() || cache.is_some()) {
            return Err("RAM budgets require fresh buffers without an image cache".into());
        }
        cases = mainnet::load(&dir, budget)?;
        if cases.is_empty() && budget.is_some() {
            return Ok(());
        }
        if reverse {
            cases.reverse();
        }
    }
    while let Some(parent) = args.next() {
        let child = args.next().ok_or(usage)?;
        let block = args.next().ok_or(usage)?;
        let witness = args.next().ok_or(usage)?;
        let proof = args.next().ok_or(usage)?;
        cases.push(Case {
            parent: const_hex::decode_to_array::<_, 32>(parent)?,
            child: const_hex::decode_to_array::<_, 32>(child)?,
            block: fs::read(block)?,
            witness: fs::read(witness)?,
            expected: if proof == "-" {
                None
            } else {
                let proof: BlockProof = serde_json::from_slice(&fs::read(proof)?)?;
                Some(serde_json::to_vec(&proof)?)
            },
        });
    }
    if cases.is_empty() {
        return Err(usage.into());
    }
    let capture = env::var_os("EVM_BLOCK_CAPTURE_DIR").map(PathBuf::from);
    if let Some(dir) = &capture {
        fs::create_dir(dir)?;
        fs::create_dir(dir.join("proofs"))?;
    }
    let source = if cfg!(feature = "generated-vspark") {
        "load"
    } else {
        "build"
    };
    let start = Instant::now();
    let key = Key::new()?;
    eprintln!(
        "witness_workers={workers} key_{source}_ms={:.6}",
        start.elapsed().as_secs_f64() * 1000.0
    );
    if let Some(dir) = &capture {
        let stats = serde_json::to_vec(&key.program_stats()?)?;
        fs::File::create_new(dir.join("stats.json"))?.write_all(&stats)?;
    }
    let timers = phases::install()?;
    println!(
        "case,trial,block_number,gas_used,proof_bytes,scratch_bytes,pipeline_ms,{}{}",
        NAMES.join(","),
        if cache.is_some() {
            ",image_cache_bytes"
        } else {
            ""
        }
    );
    for trial in 0..=trials.get() {
        for (case, data) in cases.iter_mut().enumerate() {
            let input = Input::from_rlp(&data.block, decode_witness(&data.witness)?)?;
            let (block, gas) = block_gas(&input.header).ok_or("invalid block header")?;
            let start = Instant::now();
            let proof = key.prove_with_buffers(
                data.parent,
                data.child,
                input,
                workers,
                workspace.as_mut(),
                cache.as_mut(),
            )?;
            let elapsed = start.elapsed().as_secs_f64() * 1000.0;
            let times = timers.take_ms();
            let encoded = serde_json::to_vec(&proof)?;
            if data
                .expected
                .as_ref()
                .is_some_and(|expected| expected != &encoded)
            {
                return Err(format!("case {case}, trial {trial} differs from reference").into());
            }
            if trial == 0 {
                if let Some(dir) = &capture {
                    let path = dir.join("proofs").join(format!("{case}.json"));
                    fs::File::create_new(path)?.write_all(&encoded)?;
                }
                data.expected = Some(encoded);
            }
            let bytes = proof.proof.len();
            let scratch = workspace.as_ref().map_or(0, |w| w.scratch_bytes());
            print!("{case},{trial},{block},{gas},{bytes},{scratch},{elapsed:.6}");
            for ms in times {
                print!(",{ms:.6}");
            }
            if let Some(cache) = &cache {
                print!(",{}", cache.retained_bytes());
            }
            println!();
        }
    }
    Ok(())
}
