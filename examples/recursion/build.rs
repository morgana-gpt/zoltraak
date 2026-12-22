#[path = "src/key.rs"]
mod key;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=src/key.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(
        out.join("recursive.rs"),
        key::build()?.recursive_witness_source()?,
    )?;
    Ok(())
}
