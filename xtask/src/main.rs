use std::{
    env,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process,
    time::{SystemTime, UNIX_EPOCH},
};

const KERNEL_MANIFEST: &str = r#"[package]
name = "affine-kernels"
version = "0.1.0"
edition = "2024"
publish = false

[features]
extract = ["dep:serde_json"]

[[bin]]
name = "wgc"
path = "src/main.rs"
required-features = ["extract"]

[dependencies]
serde_json = { version = "1", optional = true }
rcs = { path = "../..", default-features = false }
wg1 = { path = "../../component-libraries/wg1" }
program = { package = "wg1-program", path = "../../examples/wg1/program" }
"#;

const WGC: &str = r#"
fn main() {
    let terms=affine_kernels::extract().unwrap_or_else(|e|panic!("{e}"));
    std::fs::write(std::env::args_os().nth(1).unwrap(),terms).unwrap();
}
"#;

const WG1_MANIFEST: &str = r#"[package]
name = "zoltraak-wg1-witness"
version = "0.1.0"
edition = "2024"
publish = false
license = "MIT OR Apache-2.0"

[dependencies]
affine-kernels = { path = "../affine-kernels" }
zoltraak-witness-runtime = { path = "../../witness-runtime", features = ["field"] }
rcs = { path = "../..", default-features = false }
wg1 = { path = "../../component-libraries/wg1" }
program = { package = "wg1-program", path = "../../examples/wg1/program" }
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
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let directory = local.join(format!("witness-codegen-{}-{nonce}", process::id()));
    fs::create_dir(&directory)?;
    let staging = Staging(directory);
    // Compile the candidate kernels before publishing them. A rejected helper
    // must leave the previous kernels and matrices paired.
    let tmp = &staging.0;
    fs::create_dir(tmp.join("src"))?;
    fs::write(tmp.join("Cargo.toml"), KERNEL_MANIFEST)?;
    fs::write(tmp.join("src/lib.rs"), built.emit_kernels())?;
    fs::write(tmp.join("src/main.rs"), WGC)?;
    fs::copy(root.join("xtask/Cargo.lock"), tmp.join("Cargo.lock"))?;
    let terms = staging.0.join("terms.json");
    let status = process::Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["run", "--quiet", "--manifest-path"])
        .arg(tmp.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(
            env::var_os("CARGO_TARGET_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("target")),
        )
        .args(["--features", "extract", "--bin", "wgc", "--"])
        .arg(&terms)
        .status()?;
    if !status.success() {
        return Err("affine kernel compilation or extraction failed".into());
    }
    built.install_extraction(&fs::read(terms)?)?;
    let lib = format!("{}\npub mod matrices;\n", built.emit_wg1());
    let matrices = built.emit_matrices();
    let kernels = local.join("affine-kernels");
    let witness = local.join("wg1-witness");
    fs::create_dir_all(kernels.join("src"))?;
    fs::create_dir_all(witness.join("src"))?;
    for path in ["Cargo.toml", "Cargo.lock", "src/lib.rs", "src/main.rs"] {
        install(&tmp.join(path), &kernels.join(path))?;
    }
    for (path, contents) in [
        ("Cargo.toml", WG1_MANIFEST),
        ("src/lib.rs", &lib),
        ("src/matrices.rs", &matrices),
    ] {
        fs::write(tmp.join(path), contents)?;
        install(&tmp.join(path), &witness.join(path))?;
    }
    if !witness.join("Cargo.lock").exists() {
        fs::copy(root.join("xtask/Cargo.lock"), witness.join("Cargo.lock"))?;
    }
    println!("Generated .local/affine-kernels and .local/wg1-witness");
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
