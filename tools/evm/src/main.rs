//! Thin data/pin I/O boundary for the internal generic execution stage.
use anyhow::{ensure, Result};
use std::path::Path;
use zoltraak_evm::{
    execution::{execute_for_witness, ExecutionProfile},
    input,
};

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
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
