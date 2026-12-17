//! Key setup only; no source evaluation, witness, oracle, or proof.
use rcs::{Verifier, programs::evm::{circuit, message_proof::MessageProofBridge}, verifier::Profile};
use serde_json::json;
use std::time::Instant;
#[path = "support/profile.rs"]
mod phase_profile;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 3);
    let compile = Instant::now();
    let (model, names) = circuit::compile(&std::fs::read_to_string(&args[0])?, 0)?;
    let bridge = MessageProofBridge::new(model.source)?;
    let compile_ms = compile.elapsed().as_secs_f64() * 1000.;
    let phases = phase_profile::Profile::default();
    let guard = tracing::subscriber::set_default(phases.clone());
    let setup = Instant::now();
    let key = Verifier::from_rcs(bridge.source(), Profile::default())?;
    let setup_ms = setup.elapsed().as_secs_f64() * 1000.;
    drop(guard);
    assert_eq!(format!("{:?}", key.program_id()), args[2]);
    let report = json!({"scope":"One native tool-profile key setup, no evaluation/oracle/proof; these setup spans are inclusive and not a matched benchmark.","source_components":names.len(),"components":key.program().components.len(),"program_id":args[2],"compile_ms":compile_ms,"key_setup_ms":setup_ms,"setup_phases":phases.report()});
    std::fs::write(&args[1], serde_json::to_vec_pretty(&report)?)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
