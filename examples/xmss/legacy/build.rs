//! Build the historical kernels only for the opt-in comparison binary.
#[path = "src/circuit.rs"]
mod circuit;
#[path = "src/layout.rs"]
mod layout;

use circuit::REGISTRY;
use rcs::literal_id;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let program = circuit::build()?;
    let verify = literal_id!(REGISTRY; circuit::verify);
    let keccak = literal_id!(REGISTRY; circuit::keccak_f);
    let names = REGISTRY.names::<{ REGISTRY.len() }>();
    let signature = program.rust_witness(verify as u32, &names[verify..keccak])?;
    let batch = (0..verify as u32)
        .map(|i| program.kernel(i))
        .collect::<rcs::Result<Vec<_>>>()?;
    std::fs::write(out.join("signature.rs"), signature)?;
    std::fs::write(
        out.join("batch.rs"),
        rcs::dsl::rust_recursive_witness(&batch)?,
    )?;
    Ok(())
}
