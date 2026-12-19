//! Thin data/pin I/O boundary for the internal generic execution stage.
use anyhow::{ensure, Result};
use std::path::Path;
use zoltraak_evm::{
    block_witness,
    execution::{execute_for_witness, ExecutionProfile},
    input,
};

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|command| command == "benchmark") {
        ensure!(args.len() == 6,
            "zoltraak-evm benchmark CIRCUITS_JSON CIRCUITS_SHA256 WG_MESSAGES_DIR FRESH_OUT THREADS");
        #[cfg(feature = "prover")]
        {
            let report = zoltraak_evm::benchmark::run(
                &args[1],
                &args[2],
                Path::new(&args[3]),
                Path::new(&args[4]),
                args[5].parse()?,
            )?;
            println!("{}", serde_json::to_string(&report)?);
            return Ok(());
        }
        #[cfg(not(feature = "prover"))]
        anyhow::bail!("benchmark requires the prover build feature");
    }
    if args.first().is_some_and(|command| command == "witness") {
        ensure!(matches!(args.len(), 7 | 9),
            "zoltraak-evm witness mainnet-osaka BLOCK_INPUT_JSON INPUT_SHA256 CIRCUITS_JSON CIRCUITS_SHA256 FRESH_OUT [HISTORY_JSON HISTORY_SHA256]");
        ensure!(
            args[1] == "mainnet-osaka",
            "explicit Osaka profile required"
        );
        let block_input: input::BlockInput =
            serde_json::from_slice(&input::pinned(&args[2], &args[3], 128 << 20)?)?;
        let block = input::block(&block_input)?;
        let extra = if args.len() == 9 {
            Some((args[7].as_str(), args[8].as_str()))
        } else {
            None
        };
        let history = input::history(&block_input, &block.header, extra)?;
        let report = block_witness::generate(
            &block_input,
            block,
            history,
            &args[3],
            &args[4],
            &args[5],
            Path::new(&args[6]),
            extra,
        )?;
        println!("{}", serde_json::to_string(&report)?);
        return Ok(());
    }
    ensure!(
        matches!(args.len(), 4 | 6),
        "zoltraak-evm mainnet-osaka BLOCK_INPUT_JSON INPUT_SHA256 FRESH_OUT [HISTORY_JSON HISTORY_SHA256]"
    );
    ensure!(
        args[0] == "mainnet-osaka",
        "explicit supported execution profile required"
    );
    let block_input: input::BlockInput =
        serde_json::from_slice(&input::pinned(&args[1], &args[2], 128 << 20)?)?;
    let block = input::block(&block_input)?;
    let extra = if args.len() == 6 {
        Some((args[4].as_str(), args[5].as_str()))
    } else {
        None
    };
    let history = input::history(&block_input, &block.header, extra)?;
    let report = execute_for_witness(
        ExecutionProfile::MainnetOsaka,
        block,
        &block_input.execution_witness,
        history,
        Path::new(&args[3]),
        &args[2],
        extra,
    )?;
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}
