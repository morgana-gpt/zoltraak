use std::{
    env,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process,
    time::{SystemTime, UNIX_EPOCH},
};

// Program selection is compiled independently of the generated artifact.
#[path = "../../examples/wg1/src/program.rs"]
mod program;

const WG1_MANIFEST: &str = r#"[package]
name = "zoltraak-wg1-witness"
version = "0.1.0"
edition = "2024"
publish = false
license = "MIT OR Apache-2.0"

[dependencies]
zoltraak-witness-runtime = { path = "../../witness-runtime", features = ["field"] }
rcs = { path = "../..", default-features = false }
wg1 = { path = "../../examples/wg1/components" }
"#;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    match (args.next().as_deref(), args.next()) {
        (Some("codegen"), None) => codegen(),
        (Some("--help" | "-h"), None) => {
            println!("Usage: cargo xtask codegen");
            Ok(())
        }
        _ => Err("usage: cargo xtask codegen".into()),
    }
}

fn codegen() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let local = root.join(".local");
    fs::create_dir_all(&local)?;
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(local.join("witness-codegen.lock"))?;
    lock.lock()?;

    let built = program::build();
    emit_crate(
        root,
        "wg1-witness",
        WG1_MANIFEST,
        &built.emit_wg1(),
        &built.emit_matrices(),
    )
}

// Each phase gets its own Cargo package, with shared data in witness-runtime.
fn emit_crate(
    root: &Path,
    name: &str,
    cargo_toml: &str,
    lib: &str,
    matrices: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let local = root.join(".local");
    let destination = local.join(name);
    let source = destination.join("src");
    let manifest = destination.join("Cargo.toml");
    fs::create_dir_all(&source)?;

    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let directory = local.join(format!("witness-codegen-{}-{nonce}", process::id()));
    fs::create_dir(&directory)?;
    let staging = Staging(directory);
    fs::write(staging.0.join("Cargo.toml"), cargo_toml)?;
    fs::write(
        staging.0.join("lib.rs"),
        format!("{lib}\npub mod matrices;\n"),
    )?;
    fs::write(staging.0.join("matrices.rs"), matrices)?;
    install(&staging.0.join("matrices.rs"), &source.join("matrices.rs"))?;

    install(&staging.0.join("Cargo.toml"), &manifest)?;
    install(&staging.0.join("lib.rs"), &source.join("lib.rs"))?;
    // Seed offline dependency resolution for standalone cargo check.
    if !destination.join("Cargo.lock").exists() {
        fs::copy(
            root.join("xtask/Cargo.lock"),
            destination.join("Cargo.lock"),
        )?;
    }
    println!("Generated witness crate in .local/{name}");
    Ok(())
}

fn install(from: &Path, to: &Path) -> io::Result<()> {
    let generated = fs::read(from)?;
    match fs::read(to) {
        Ok(current) if current == generated => return Ok(()),
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    fs::rename(from, to)
}

struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
