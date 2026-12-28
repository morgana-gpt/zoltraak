use rcs::dsl::build::Program;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process,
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
@libraries@program = { package = "@name@-program", path = "../../examples/@name@/program" }
"#;

const WGC: &str = r#"
fn main() {
    let terms=affine_kernels::extract().unwrap_or_else(|e|panic!("{e}"));
    std::fs::write(std::env::args_os().nth(1).unwrap(),terms).unwrap();
}
"#;

const WITNESS_MANIFEST: &str = r#"[package]
name = "zoltraak-wg1-witness"
version = "0.1.0"
edition = "2024"
publish = false
license = "MIT OR Apache-2.0"

[dependencies]
affine-kernels = { path = "../affine-kernels" }
zoltraak-witness-runtime = { path = "../../witness-runtime", features = ["field"] }
rcs = { path = "../..", default-features = false }
@libraries@program = { package = "@name@-program", path = "../../examples/@name@/program" }
"#;

// Only WG1 publishes matrices. Let Cargo track the native kernels and their
// transitive dependencies as build inputs, including changes inside helpers.
const MATRIX_DEPS: &str = r#"
[build-dependencies]
affine-kernels = { path = "../affine-kernels", features = ["extract"] }
"#;

const CHECK_MATRICES: &str = r#"
fn main() {
    println!("cargo::rerun-if-changed=terms.json");
    let command = "cargo xtask codegen @name@";
    let current = affine_kernels::extract()
        .unwrap_or_else(|e| panic!("affine extraction failed, run `{command}` after correcting the helper\n{e}"));
    let expected = std::fs::read("terms.json")
        .unwrap_or_else(|e| panic!("cannot read generated affine terms, run `{command}`\n{e}"));
    assert!(current == expected, "stale generated matrices, run `{command}`");
}
"#;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let name = args.next().expect("xtask supplies the program name");
    let libraries = args.next().expect("xtask supplies component dependencies");
    let stages =
        std::array::from_fn(|_| args.next().expect("xtask supplies the staging directories"));
    codegen::<program::Target>(&name, &libraries, stages)
}

fn codegen<P: Program>(
    name: &str,
    libraries: &str,
    [candidate, wg1, wg2]: [String; 3],
) -> Result<(), Box<dyn std::error::Error>> {
    let built = P::build();
    let runner = Path::new(env!("CARGO_MANIFEST_DIR"));
    let local = runner.parent().unwrap();
    let root = local.parent().unwrap();

    let prefix = format!("{name}-");
    let specialize = |template: &str| {
        template
            .replace("@name@", name)
            .replace("@libraries@", libraries)
            .replace("../affine-kernels", &format!("../{prefix}affine-kernels"))
    };
    let witness_manifest = specialize(WITNESS_MANIFEST);
    let generator = witness_manifest.clone() + &specialize(MATRIX_DEPS);
    let kernel_path = format!("../{prefix}affine-kernels");
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    // Compile the candidate kernels before publishing them. A rejected helper
    // must leave the previous kernels and matrices paired.
    let tmp = local.join(&candidate);
    fs::create_dir(tmp.join("src"))?;
    fs::write(tmp.join("Cargo.toml"), specialize(KERNEL_MANIFEST))?;
    fs::write(tmp.join("src/lib.rs"), built.emit_kernels())?;
    fs::write(tmp.join("src/main.rs"), WGC)?;
    let terms = tmp.join("terms.json");
    let status = process::Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["run", "--locked", "--quiet", "--manifest-path"])
        .arg(tmp.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .args(["--features", "extract", "--bin", "wgc", "--"])
        .arg(&terms)
        .status()?;
    if !status.success() {
        return Err("affine kernel compilation or extraction failed".into());
    }
    built.install_extraction(&fs::read(&terms)?)?;
    let lib = format!(
        "{}\npub mod matrices;\npub mod vspark;\n",
        built.emit_wg1::<P::Config>()
    );
    let matrices = built.emit_matrices();
    let vspark = built.emit_vspark();
    // Compile concrete advice calls against this candidate's kernels. This is
    // where Rust checks the selected state's capabilities, before publication.
    let draft = local.join(wg1);
    fs::create_dir(draft.join("src"))?;
    fs::write(draft.join("src/lib.rs"), lib)?;
    fs::write(draft.join("src/matrices.rs"), matrices)?;
    fs::write(draft.join("src/vspark.rs"), vspark)?;
    fs::rename(terms, draft.join("terms.json"))?;
    fs::write(draft.join("build.rs"), specialize(CHECK_MATRICES))?;
    fs::write(
        draft.join("Cargo.toml"),
        generator.replace(&kernel_path, &format!("../{candidate}")),
    )?;
    compile(root, &draft, &target, "WG1")?;
    fs::write(draft.join("Cargo.toml"), &generator)?;

    let wg2 = local.join(wg2);
    fs::create_dir(wg2.join("src"))?;
    fs::write(wg2.join("src/lib.rs"), built.emit_wg2())?;
    // Both generators call the same program and helper crates, independently.
    let manifest = witness_manifest.replace("zoltraak-wg1-witness", "zoltraak-wg2-witness");
    fs::write(
        wg2.join("Cargo.toml"),
        manifest.replace(&kernel_path, &format!("../{candidate}")),
    )?;
    compile(root, &wg2, &target, "WG2")?;
    fs::write(wg2.join("Cargo.toml"), manifest)?;

    let kernels = local.join(format!("{prefix}affine-kernels"));
    let witness = local.join(format!("{prefix}wg1-witness"));
    fs::create_dir_all(kernels.join("src"))?;
    fs::create_dir_all(witness.join("src"))?;
    for path in ["Cargo.toml", "Cargo.lock", "src/lib.rs", "src/main.rs"] {
        install(&tmp.join(path), &kernels.join(path))?;
    }
    for path in [
        "Cargo.toml",
        "Cargo.lock",
        "build.rs",
        "terms.json",
        "src/lib.rs",
        "src/matrices.rs",
        "src/vspark.rs",
    ] {
        install(&draft.join(path), &witness.join(path))?;
    }
    let writer = local.join(format!("{prefix}wg2-witness"));
    fs::create_dir_all(writer.join("src"))?;
    for path in ["Cargo.toml", "Cargo.lock", "src/lib.rs"] {
        install(&wg2.join(path), &writer.join(path))?;
    }
    println!("Generated {name} kernels, WG1 and WG2 in .local/");
    Ok(())
}

fn compile(root: &Path, draft: &Path, target: &Path, name: &str) -> io::Result<()> {
    let status = process::Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["build", "--locked", "--quiet", "--lib", "--manifest-path"])
        .arg(draft.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!("{name} compilation failed")));
    }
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
